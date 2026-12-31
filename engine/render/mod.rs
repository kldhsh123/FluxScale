mod adaptive;
mod diagnostics;
pub(crate) mod frayxel;
pub(crate) mod guard;
mod meter;
pub(crate) mod model;
mod pipeline;
mod pointer;
pub(crate) mod rife;
mod scaling;
mod session;
mod sleep;
mod surface;
mod usage;
mod window;
use crate::config::Config;
use crate::{State, capture::Capture};
use anyhow::{Context, Result, ensure};
use flyhigh_engine::{
    Engine, EngineOptions, Model, SessionOptions,
    stream::{Generated, Shown, Stream, StreamOptions},
};
use pipeline::Blit;
use raw_window_handle::{Win32WindowHandle, WindowsDisplayHandle};
use serde_json::json;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use window::{ClipGuard, Window};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Performance::*, WinRT::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

pub fn run(
    handle: usize,
    opt: &mut Config,
    stop: &AtomicBool,
    manual: &AtomicBool,
    state: &State,
    labels: &std::sync::Mutex<[String; 3]>,
    hide: &AtomicBool,
) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _apt = Apartment;
    let full = opt.full;
    let fg = opt.fg;
    let fx = fg && opt.frayxel.is_some();
    let use_rife = fg && opt.rife.is_some();
    let custom = fx || use_rife;
    if fx {
        ensure!(!opt.pacer, "engine.frayxelMode");
        opt.frayxel.unwrap().validate(
            opt.backend == Some(wgpu::Backends::VULKAN),
            opt.factor as u32,
            opt.hdr,
            opt.adaptive,
        )?;
        opt.warp = false;
        opt.autotune = false;
        opt.generation.smart = false;
    }
    if use_rife {
        opt.hdr = false;
        opt.pacer = false;
        opt.warp = false;
        opt.autotune = false;
        opt.generation.smart = false;
    }

    let mut guard = guard::Guard::default();
    let mut passthrough = guard::PassThrough::default();
    let mut detector = guard::Detector::default();
    let mut copy_samples = Vec::new();
    let mut gov = meter::Governor::default();
    gov.low_res = opt.generation.model.is_fsfg();
    let meter = std::cell::RefCell::new(meter::Meter::default());
    let mut cuts = 0usize;
    let mut complexity = 0.0_f32;
    let mut scene_samples = 0u32;
    let mut received = 0usize;
    let mut prev_received = 0;
    let mut prev_throttled = 0;
    let mut prev_replaced = 0;
    let mut reconfigs = 0usize;
    let responsive = opt.responsive;
    let factor = opt.factor;
    let paced = fg && opt.pacer;
    let adaptive = opt.adaptive;
    let depth = opt.queue;
    let source = HWND(handle as _);
    let engine_opts = EngineOptions {
        backend: opt.backend,
        adapter: opt.gpu.as_deref().map(crate::capture::adapter::resolve_selector),
        autotune: opt.autotune,
        tune_cache: opt.autotune.then(|| opt.tune_cache.clone()).flatten(),
        ..Default::default()
    };
    let engine = if fx && opt.backend == Some(wgpu::Backends::VULKAN) {
        frayxel::open_vulkan_engine(&engine_opts)
    } else {
        Engine::new(&engine_opts)
    }
    .context("engine.gpuInit")?;
    let gpu = engine.gpu();
    let info = gpu.adapter.get_info();
    let backend_name = match info.backend {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "DX12",
        _ => "GPU",
    };
    eprintln!(
        "{backend_name} GPU: {:?} (f16={}, coop={}, autotune={})",
        info, !gpu.f32_mode, gpu.coop, gpu.autotune
    );
    let dxgi = opt.dxgi;
    let api = if dxgi { "DXGI" } else { "WGC" };
    let hdr = opt.hdr;
    ensure!(!(dxgi && hdr), "engine.hdrWgc");
    ensure!(
        !(hdr && info.backend != wgpu::Backend::Dx12),
        "engine.hdrDx12"
    );
    let independent = (full || !dxgi) && opt.independent;
    let zero_copy = fg && !custom && !hdr && !paced;
    let cap_slots = if zero_copy { depth.max(2) + 2 } else { depth };
    let mut cap = Capture::new(
        &engine,
        source,
        cap_slots,
        !independent && opt.cursor,
        dxgi,
        hdr,
        opt,
    )
    .context("engine.captureInit")?;
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(source, Some(&mut pid));
    }
    let monitor = usage::Monitor::start(cap.counter_identity(), pid);
    use crate::capture::adapter;
    let hw_adapters = adapter::hardware();
    let cards = hw_adapters
        .iter()
        .map(|a| {
            let id = adapter::identity(a);
            let counters = (id != cap.counter_identity()).then(|| usage::Monitor::start(id, pid));
            (adapter::label(a, &hw_adapters), counters)
        })
        .collect::<Vec<_>>();
    let (w, h) = (cap.texture().width(), cap.texture().height());
    if opt.generation.smart {
        opt.generation.internal = if opt.fast && opt.generation.model.is_fsfg() {
            240
        } else if h >= 480 { 480 } else { 360 };
    }
    let mut models = Vec::new();
    if fg && !custom {
        models.push(opt.generation.model.load()?);
        if opt.generation.use_ladder() {
            models.push(model::Checkpoint::Light.load()?);
        }
    }
    let (window, rect, hz) = window::create(source, opt)?;
    let target = if opt.follow_refresh {
        hz.map(|rate| if opt.vrr { (rate - 3.).max(24.) } else { rate })
            .unwrap_or(opt.target)
    } else {
        opt.target
    };
    let external_inputs = zero_copy.then(|| cap.textures());
    if fg && !custom && opt.generation.needs_warmup() {
        *state.lock().unwrap() = json!({"state":"starting","warming":true});
    }
    let mut frayxel = if fx {
        Some(frayxel::Frayxel::new(
            &engine,
            w,
            h,
            factor as u32,
            hdr,
            adaptive,
            opt.frayxel.unwrap(),
        )?)
    } else {
        None
    };
    let mut fx_phases = frayxel::PhaseScheduler::default();
    let mut rife_engine = if let Some(variant) = opt.rife.filter(|_| use_rife) {
        Some(rife::Rife::new(
            &engine,
            variant,
            w,
            h,
            if adaptive { 3 } else { (factor as usize).saturating_sub(1) },
            opt.generation.internal,
            opt.fast,
        )?)
    } else {
        None
    };
    let mut stream = if custom {
        None
    } else {
        session::open(
            &engine,
            (w, h),
            target,
            opt,
            &models,
            stop,
            external_inputs.as_deref(),
        )
        .context("engine.streamInit")?
    };
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let (surface, config) = surface::configure(&window, rect, gpu, opt)?;
    let surface = std::sync::Arc::new(surface);
    let capture_only = opt.capture_only;
    let ahead = if responsive && !dxgi && !paced && !capture_only {
        Some(surface::Ahead::new(surface.clone())?)
    } else {
        None
    };
    let scaling = scaling::Scaling::new(&engine, &config, w, h, opt);
    let filter = opt.filter;
    let ratio = opt.ratio;
    let output_scale = scaling.output_scale;
    let geometry = pointer::Geometry {
        source,
        dxgi,
        raw: cap.raw,
        crop: cap.crop_origin,
        size: cap.crop_size,
        guard: fg && opt.warp,
    };
    let mut mapped = (full && independent && !capture_only)
        .then(|| pointer::PointerWindow::new(window.0, [w as f32, h as f32], opt))
        .transpose()?;
    let pointer = (independent && !full).then(|| {
        crate::cursor::Pointer::new(
            &engine,
            config.format,
            source,
            [w as f32, h as f32],
            [cap.crop_origin[0] as f32, cap.crop_origin[1] as f32],
            [cap.crop_size[0] as f32, cap.crop_size[1] as f32],
            ratio,
            fg && opt.warp,
            opt.cursor_scale,
        )
    });
    let overlay = crate::osd::Overlay::new(&engine, config.format, opt);
    let waits = std::cell::RefCell::new(Vec::<Duration>::with_capacity(240));
    let frame_max_surface = std::cell::Cell::new(0.0_f64);
    let warp_cpu = std::cell::Cell::new(Duration::ZERO);
    let mut frequency = 0;
    unsafe {
        QueryPerformanceFrequency(&mut frequency)?;
    }
    let mut motion = session::motion(&mut stream, gpu, &window, source, frequency, (w, h), opt)?;
    let reserved = std::cell::RefCell::new(None);
    let presented = std::cell::Cell::new(0usize);
    let acquire_buffer = || -> Result<wgpu::SurfaceTexture> {
        let acquire = Instant::now();
        let buffer = match &ahead {
            Some(a) => a.take(&gpu.device)?,
            None => surface.get_current_texture(),
        };
        let out = match buffer {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            e => anyhow::bail!("engine.surface {e:?}"),
        };
        let wait = acquire.elapsed();
        waits.borrow_mut().push(wait);
        frame_max_surface.set(frame_max_surface.get().max(wait.as_secs_f64() * 1000.));
        Ok(out)
    };
    let present = |src: &wgpu::Texture,
                   stream_frame: Option<(&mut Stream, Shown)>,
                   motion: &mut Option<crate::motion::Motion>|
     -> Result<()> {
        let out = match reserved.borrow_mut().take() {
            Some(t) => t,
            None => acquire_buffer()?,
        };
        let mut corrected = None;
        if let (Some(m), Some((s, shown))) = (motion.as_mut(), stream_frame) {
            let t = Instant::now();
            if m.late_input(&engine, s)? {
                let mut ticks = 0;
                unsafe {
                    QueryPerformanceCounter(&mut ticks)?;
                }
                if s.warp(gpu, shown, 1, ticks as f64 * 1000. / frequency as f64)? {
                    corrected = Some(s.output_texture(1));
                    m.applied += 1;
                }
            }
            warp_cpu.set(warp_cpu.get() + t.elapsed());
        }
        let source = corrected.unwrap_or(src);
        let osd = overlay.as_ref().filter(|_| !hide.load(Ordering::Relaxed));
        scaling.draw(&engine, source, &out.texture, &pointer, osd);
        gpu.queue.present(out);
        presented.set(presented.get() + 1);
        if let Some(a) = &ahead {
            a.request()?;
        }
        meter.borrow_mut().submit();
        Ok(())
    };
    let mut scheduler = if paced {
        Some(crate::pacing::Scheduler::new(
            hz,
            target,
            responsive,
            &opt.generation,
        )?)
    } else {
        None
    };
    let mut prev_drop = 0;
    cap.start()?;
    let mut last = 0.;
    let mut rife_last_pts = 0.;
    let mut frames = 0usize;
    let mut timing = diagnostics::TimingWindow::default();
    let mut reasons = diagnostics::Reasons::default();
    let mut max_dt_ms = 0.0_f64;
    let mut resets = 0usize;
    let mut stutters = diagnostics::Stutters::default();
    let mut generated = 0usize;
    let mut pair_samples = 0usize;
    let mut start = Instant::now();
    let mut previous = 0;
    let mut previous_generated = 0;
    let mut previous_presented = 0;
    let mut drag = None;
    let mut clipped = ClipGuard(None);
    let mut next_cursor_update = Instant::now();
    let mut last_accepted = None;
    let mut budget = adaptive::Budget::default();
    let mut skipped = 0;
    let mut paused = false;
    let mut show_next = true;
    let mut pinned: Option<usize> = None;
    let mut focus_since = None;
    let mut unfocus_since = None;
    let mut next_zorder_check = start;
    let mut resume_after = 0.;
    let mut last_frame = start;
    while !stop.load(Ordering::Acquire) {
        unsafe {
            if !window.pump(
                &geometry,
                [w as f32 * output_scale, h as f32 * output_scale],
                full,
                paused,
                &engine,
                motion.as_ref(),
                &mut stream,
                &mut drag,
            )? {
                return Ok(());
            }
            if !IsWindow(Some(source)).as_bool() || !IsWindow(Some(window.0)).as_bool() {
                break;
            }
            let held = manual.load(Ordering::Acquire);
            let fg_away = (full || dxgi) && GetForegroundWindow() != source;
            let unfocus_ready = if fg_away {
                unfocus_since
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    >= Duration::from_millis(50)
            } else {
                unfocus_since = None;
                false
            };
            if held || IsIconic(source).as_bool() || (fg_away && (paused || unfocus_ready)) {
                focus_since = None;
                if !paused {
                    if let Some(p) = &mut mapped {
                        p.suspend();
                    }
                    let _ = ShowWindow(window.0, SW_HIDE);
                    clipped = ClipGuard(None);
                    cap.pause_copy(true);
                    paused = true;
                    if let Some(s) = stream.as_mut() {
                        s.set_mouse_captured(false);
                    }
                    if let Some(old) = pinned.take() {
                        cap.release_slot(old, &gpu.queue);
                    }
                }
                *state.lock().unwrap() = json!({"state":"paused",
                "manual":held,
                "frames":frames});
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            if paused {
                // Ignore transient focus during Alt+Tab animations.
                if (full || dxgi)
                    && focus_since.get_or_insert_with(Instant::now).elapsed()
                        < Duration::from_millis(60)
                {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                // WGC isolates post-resume frames via capture epoch; only DXGI relies on QPC.
                if dxgi {
                    let mut ticks = 0;
                    QueryPerformanceCounter(&mut ticks)?;
                    resume_after = ticks as f64 * 1000. / frequency as f64;
                } else {
                    resume_after = 0.;
                }
                if let Some(s) = stream.as_mut() {
                    s.reset();
                }
                if let Some(r) = rife_engine.as_mut() {
                    r.reset();
                }
                fx_phases.reset();
                rife_last_pts = 0.;
                guard = Default::default();
                passthrough = Default::default();
                copy_samples.clear();
                last = 0.;
                last_accepted = None;
                budget = adaptive::Budget::default();
                if let Some(p) = &mut scheduler {
                    p.reset();
                }
                previous = frames;
                previous_generated = generated;
                previous_presented = presented.get();
                timing = Default::default();
                reasons = Default::default();
                max_dt_ms = 0.;
                resets = 0;
                stutters.count = 0;
                stutters.suppressed = 0;
                frame_max_surface.set(0.);
                waits.borrow_mut().clear();
                warp_cpu.take();
                start = Instant::now();
                last_frame = start;
                *meter.borrow_mut() = Default::default();
                gov = Default::default();
                gov.low_res = opt.generation.model.is_fsfg();
                cap.sync_counters();
                prev_received = received;
                prev_throttled = cap.throttled;
                prev_replaced = cap.dropped;
                cap.earliest = resume_after;
                prev_drop = cap.dropped + cap.desktop_merged;
                cap.pause_copy(false);
                paused = false;
                show_next = true;
                unfocus_since = None;
                next_zorder_check = start;
                *state.lock().unwrap() = json!({"state":"resuming"});
            }
        }
        ensure!(
            dxgi || last_frame.elapsed() < Duration::from_secs(10),
            "engine.noFrames"
        );
        // The capture queue can spin between frames. Bound desktop queries
        // independently of the source frame rate.
        if !show_next && full && !capture_only && Instant::now() >= next_zorder_check {
            next_zorder_check = Instant::now() + Duration::from_millis(100);
            if unsafe { window.ensure_above(source) } {
                if let Some(p) = &mut mapped {
                    p.reassert_topmost();
                }
                next_cursor_update = Instant::now();
            }
        }
        if !show_next
            && full
            && !capture_only
            && (opt.clip || mapped.is_some())
            && Instant::now() >= next_cursor_update
        {
            next_cursor_update = Instant::now() + Duration::from_millis(2);
            if opt.clip {
                unsafe {
                    clipped.apply(source, geometry.clip()?)?;
                }
            }
            if let Some(p) = &mut mapped {
                p.update(&geometry)?;
            }
        }
        if let Some(reason) = engine.lost() {
            anyhow::bail!("engine.lost {reason}");
        }
        if let (Some(p), Some(s)) = (&mut scheduler, &mut stream) {
            p.shed = gov.shed;
            let tick_start = Instant::now();
            if let Some((shown, pts)) = p.tick(&engine, s)? {
                let tex = match shown {
                    Shown::Input(i) => s.input_texture(i),
                    Shown::Output(i) => s.output_texture(i),
                }
                .clone();
                frame_max_surface.set(0.);
                present(&tex, Some((s, shown)), &mut motion)?;
                let surf_ms = frame_max_surface.take();
                stutters.surface(frames, surf_ms);
                timing.record_work(tick_start.elapsed().as_secs_f64() * 1000.);
                p.submitted += 1;
                if let Some(pts) = pts {
                    let mut ticks = 0;
                    unsafe {
                        QueryPerformanceCounter(&mut ticks)?;
                    }
                    timing.record_delay(ticks as f64 * 1000. / frequency as f64 - pts);
                } else {
                    generated += 1;
                }
            }
            p.after_present(&engine, s)?;
        }
        let elapsed = start.elapsed().as_secs_f64();
        if !show_next && elapsed >= 1. {
            let count = frames - previous;
            let fps = (count as f64 / elapsed).round();
            let outputs = if capture_only {
                0
            } else {
                presented.get().saturating_sub(previous_presented)
            };
            let output = (outputs as f64 / elapsed).round();
            if !full {
                let labels = labels.lock().unwrap();
                let [name, input, out] = &*labels;
                let title = if !opt.show {
                    name.clone()
                } else {
                    format!("{name}   |   {input} {fps} FPS   ·   {out} {output} FPS")
                };
                unsafe {
                    SetWindowTextW(window.0, &HSTRING::from(title))?;
                }
            }
            let mean = |ms: f64| (ms * 10. / count.max(1) as f64).round() / 10.;
            let (surface_ms, p95, max_surface) =
                diagnostics::surface_stats(&mut waits.borrow_mut());

            let round1 = |ms: f64| (ms * 10.).round() / 10.;
            let per_output = |ms: f64| (ms * 10. / outputs.max(1) as f64).round() / 10.;
            let intake = received.saturating_sub(prev_received)
                + cap.throttled.saturating_sub(prev_throttled)
                + cap.dropped.saturating_sub(prev_replaced);
            prev_received = received;
            prev_throttled = cap.throttled;
            prev_replaced = cap.dropped;
            let (interval, low) = meter.borrow().summary();
            let [pair, mid] = meter.borrow().ms;
            let (pair, mid, src) = scheduler.as_ref().map_or((pair, mid, fps), |p| p.load());
            let load = if pair > 0.
                && mid > 0.
                && count > 0
                && (generated > previous_generated || gov.shed)
            {
                (pair + meter.borrow().phase_cost(mid, (generated - previous_generated) as f64 / count as f64))
                    * src
                    / 1000.
            } else {
                0.
            };
            let memory = cap.memory();
            let usage = monitor.read();
            let (busy, full_memory) = usage.pressure();
            let output_gpu = adapter::display(window.0)
                .as_ref()
                .map(|a| adapter::label(a, &hw_adapters));
            let mut game = None;
            let mut peak = 0.;
            let adapters = cards
                .iter()
                .map(|(name, c)| {
                    let v = c.as_ref().map_or(usage, |m| m.read());
                    if let Some(load) = v.game.filter(|v| *v > peak) {
                        game = Some(name);
                        peak = load
                    }
                    json!({"name":name,"busy":v.busy,"used":v.dedicated,"capacity":v.capacity})
                })
                .collect::<Vec<_>>();
            let gpu_copy = (!copy_samples.is_empty())
                .then(|| copy_samples.iter().sum::<f64>() / copy_samples.len() as f64);
            copy_samples.clear();
            let detection = scheduler
                .as_mut()
                .map_or(&mut detector, |p| &mut p.detector);
            let scene_ms = mean(std::mem::take(&mut detection.wait).as_secs_f64() * 1000.);
            let misses = std::mem::take(&mut detection.missed);
            debug_assert!(!fg || paced || reasons.total() + reasons.success == count);
            let overload = std::mem::take(&mut guard.bypassed);
            let capture_avg = timing.capture_avg();
            let queue_avg = timing.queue_avg();
            let delay_avg = timing.delay_avg();
            *state.lock().unwrap() = json!({
                "adapter_busy":usage.busy,"dedicated_mib":usage.dedicated,"capacity_mib":usage.capacity,"gpu_pressure":busy,"memory_pressure":full_memory,
"gpu_copy_ms":gpu_copy,"scene_wait_ms":scene_ms,"scene_missed":misses,"overload":overload,
                "received_fps":(intake as f64/elapsed).round(),"generated_fps":((generated-previous_generated) as f64/elapsed).round(),
                "interval_ms":interval,"low_fps":low,"gpu_pair_ms":(pair>0.).then_some(pair),"gpu_mid_ms":(mid>0.).then_some(mid),
                "gpu_extra_ms":(mid>0.).then(|| meter.borrow().phase_cost(mid, 2.) - mid),
                "memory_mib":memory.map(|m|m[0]),"budget_mib":memory.map(|m|m[1]),"monitor_hz":hz,"target_fps":target,
                "cuts":scheduler.as_ref().map_or(cuts,|p|p.cuts),"adjustments":reconfigs,"shed":gov.shed,"regions":if custom {0}else{opt.generation.regions.len()},
                "generation":stream.as_ref().map(model::stats).or_else(||frayxel.as_ref().map(frayxel::Frayxel::stats)).or_else(||rife_engine.as_ref().map(rife::Rife::stats)),
                "output_scale":output_scale,
                "cursor_draws":mapped.as_ref().map(|p|p.draws).or_else(||pointer.as_ref().map(|p|p.borrow().draws)),
                "cursor_mapped":mapped.as_ref().is_some_and(|p|p.active()),
                "hdr":hdr,
                "backend":backend_name,
                "coop":!custom && gpu.coop,
                "zero_copy":zero_copy,
                "filter":filter,
                "pacer":scheduler.as_ref().map(|p|p.stats()),
                "desktop_merged":cap.desktop_merged,
                "cross_gpu":cap.cross_gpu(),"game_gpu":game,"display_gpu":output_gpu,"capture_gpu":cap.capture_name,
                "transfer_path":cap.path,"raw_size":cap.raw,"adapters":adapters,"gpu_fallback":opt.recovered,
                "input_gbps":w as f64*h as f64*(if hdr{8.}else{4.})*intake as f64/elapsed/1e9,
                "capture_api":api,
                "depth":config.desired_maximum_frame_latency,"surface_p95_ms":p95,
                "surface_per_output_ms":per_output(surface_ms),
                "warp_cpu_ms":per_output(warp_cpu.take().as_secs_f64()*1000.),
                "warped":motion.as_ref().map(|m|m.applied),
                "surface_ms":mean(surface_ms),
                "copy_ms":mean(timing.copy_ms),
                "queue_ms":queue_avg,
                "capture_ms":capture_avg,
                "pacing_ms":mean(timing.pacing_ms),
                "work_ms":mean(timing.work_ms),
                "invalid_capture_samples":timing.invalid_capture,
                "invalid_delay_samples":timing.invalid_delay,
                "bypassed":reasons.total(),
                "bypass_reasons":reasons.report(),
                "interpolated_inputs":reasons.success,
                "generation_rate":if fg && !paced && count>0 {Some(round1(100.*reasons.success as f64/count as f64))}else{None},
                "max_dt_ms":round1(max_dt_ms),
                "max_capture_ms":timing.max_capture(),
                "max_work_ms":round1(timing.max_work_ms),
                "max_surface_ms":max_surface,
                "resets":resets,
                "stutters":stutters.count,
                "state":"running",
                "width":w,
                "height":h,
                "frames":frames,
                "generated":generated,
                "fps":fps,
                "output_fps":output,
                "delay_ms":delay_avg,
                "skipped":skipped+cap.dropped+cap.throttled+cap.desktop_merged,
                "gpu":if cap.render_name.is_empty() { gpu.adapter.get_info().name } else { cap.render_name.clone() }});
            if let Some(o) = &overlay {
                let labels = labels.lock().unwrap();
                let lines = [
                    format!("{} {fps}  /  {} {output} FPS", labels[1], labels[2]),
                    format!(
                        "{api}  {} ms   P95  {p95:.1} ms",
                        capture_avg.map_or("--".into(), |v| format!("{v:.1}"))
                    ),
                    format!(
                        "1% {}  GPU {pair:.1}+{mid:.1} ms",
                        low.map_or("-".into(), |n| format!("{n:.0}"))
                    ),
                    format!(
                        "{backend_name}   {:.1} ms    ×{}",
                        per_output(surface_ms),
                        scheduler.as_ref().map_or(factor, |p| p.factor())
                    ),
                    format!(
                        "GPU {}%",
                        usage.busy.map_or("--".into(), |v| format!("{v:.0}"))
                    ),
                    format!(
                        "VRAM {} MiB",
                        usage.dedicated.map_or("--".into(), |v| format!("{v:.0}"))
                    ),
                    format!(
                        "Latency {} ms",
                        delay_avg.map_or("--".into(), |v| format!("{v:.1}"))
                    ),
                    format!(
                        "FG {} FPS",
                        ((generated - previous_generated) as f64 / elapsed).round()
                    ),
                ];
                let order = if opt.osd_rows.is_empty() {
                    &[0, 1, 2, 3][..]
                } else {
                    opt.osd_rows.as_slice()
                };
                let selected: Vec<_> = order.iter().map(|&i| lines[i].clone()).collect();
                o.borrow_mut().update(&engine, &selected)?;
            }
            timing = Default::default();
            reasons = Default::default();
            max_dt_ms = 0.;
            resets = 0;
            stutters.count = 0;
            previous = frames;
            previous_generated = generated;
            previous_presented = presented.get();
            let quiet = scene_samples >= 4 && complexity / (scene_samples as f32) < 0.006;
            scene_samples = 0;
            complexity = 0.;
            if fg && opt.generation.smart {
                let pressure = if gov.low_res && count >= 10 && overload >= count / 2 && load > 0.82 {
                    load.max(1.5)
                } else {
                    load
                };
                if let Some(size) = gov.step(
                    h,
                    opt.generation.internal,
                    usage.adjust(
                        if quiet && pressure > 0. {
                            pressure.max(0.4)
                        } else {
                            pressure
                        },
                        overload > 0 || intake > count * 2,
                    ),
                ) {
                    // Keep the capture, swapchain and device alive. Slots from the previous stream expire here.
                    let old = opt.generation.internal;
                    opt.generation.internal = size;
                    scaling.release_stream();
                    if let Some(old_slot) = pinned.take() {
                        cap.release_slot(old_slot, &gpu.queue);
                    }
                    drop(motion.take());
                    drop(stream.take());
                    stream = session::open(
                        &engine,
                        (w, h),
                        target,
                        opt,
                        &models,
                        stop,
                        external_inputs.as_deref(),
                    )
                    .or_else(|err| {
                        eprintln!("Cannot switch to {size}p: {err:#}. Restoring {old}p");
                        opt.generation.internal = old;
                        opt.generation.smart = false;
                        gov.shed = false;
                        session::open(
                            &engine,
                            (w, h),
                            target,
                            opt,
                            &models,
                            stop,
                            external_inputs.as_deref(),
                        )
                    })?;
                    if stop.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    motion =
                        session::motion(&mut stream, gpu, &window, source, frequency, (w, h), opt)?;
                    if let Some(p) = &mut scheduler {
                        p.reset();
                    }
                    meter.borrow_mut().reset_gpu();
                    guard = Default::default();
                    passthrough = Default::default();
                    copy_samples.clear();
                    last = 0.;
                    last_accepted = None;
                    budget = Default::default();
                    if opt.generation.internal == size {
                        reconfigs += 1;
                        eprintln!("Motion resolution changed to {size}p");
                    }
                    last_frame = Instant::now();
                }
            }
            start = Instant::now();
        }
        cap.earliest = if adaptive {
            last_accepted.map_or(resume_after, |p| p + 950. / target)
        } else {
            resume_after
        };
        frame_max_surface.set(0.);
        let Some(pts) = cap.next(paced, || {
            // Reuse an unpresented reservation on an input-only skip. Discarding
            // it would consume the DXGI latency signal without a Present.
            if ahead.is_some() && !show_next && reserved.borrow().is_none() {
                *reserved.borrow_mut() = Some(acquire_buffer()?);
            }
            Ok(())
        })?
        else {
            continue;
        };
        let now = Instant::now();
        last_frame = now;
        if pts < resume_after
            || (show_next && (full || dxgi) && unsafe { GetForegroundWindow() } != source)
        {
            cap.release_unused();
            continue;
        }
        if show_next {
            unsafe {
                if !capture_only {
                    window.show_overlay(full);
                }
            }
            show_next = false;
            start = now;
            next_zorder_check = now + Duration::from_millis(80);
            prev_received = received;
            prev_throttled = cap.throttled;
            prev_replaced = cap.dropped;
            prev_drop = cap.dropped + cap.desktop_merged;
        }
        received += 1;
        if adaptive && last_accepted.is_some_and(|t: f64| pts - t < 950. / target) {
            cap.release_unused();
            skipped += 1;
            continue;
        }
        let mut ready = 0;
        unsafe {
            QueryPerformanceCounter(&mut ready)?;
        }
        let raw_age = ready as f64 * 1000. / frequency as f64 - pts;
        let copy = cap.copy_time.as_secs_f64() * 1000.;
        if let Some(ms) = cap.copy_gpu_ms {
            copy_samples.push(ms);
        }
        let age = timing.record_capture(raw_age, copy);
        let before = generated;
        let mut slept = Duration::ZERO;
        last_accepted = Some(pts);
        let has_prev = last > 0.;
        let dt = pts - last;
        last = pts;
        if has_prev {
            max_dt_ms = max_dt_ms.max(dt.max(0.));
        }
        let mut did_reset = false;
        let dropped_total = cap.dropped + cap.desktop_merged;
        let dropped_delta = dropped_total.saturating_sub(prev_drop);
        prev_drop = dropped_total;
        let sample = diagnostics::FrameCost {
            frames,
            dt,
            has_prev,
            age,
            copy,
            dropped_delta,
            paced,
        };
        if capture_only {
            cap.release_unused();
            timing.record_delay(raw_age);
            frames += 1;
            continue;
        }
        // SDR without camera warp can present the capture texture directly.
        // Skip even the conversion pass while a stalled swapchain drains.
        let direct = fg
            && !custom
            && responsive
            && !paced
            && !hdr
            && !opt.warp
            && passthrough.direct(frame_max_surface.get(), age, dt, dropped_delta);
        if direct {
            if !passthrough.in_bypass {
                if let Some(s) = stream.as_mut() {
                    s.reset();
                }
                if let Some(r) = rife_engine.as_mut() {
                    r.reset();
                }
                fx_phases.reset();
                rife_last_pts = 0.;
                if let Some(old) = pinned.take() {
                    cap.release_slot(old, &gpu.queue);
                }
                passthrough.in_bypass = true;
                budget = Default::default();
            }
            guard.bypassed += 1;
            reasons.drain += 1;
            present(cap.texture(), None, &mut motion)?;
            cap.submitted(&gpu.queue);
        } else if let Some(f) = frayxel.as_mut() {
            did_reset = !has_prev || !(1.0..=150.).contains(&dt);
            if has_prev && did_reset {
                resets += 1;
            }
            let fraction = if responsive { 0.55 } else { 1.0 };
            if adaptive {
                if did_reset {
                    fx_phases.reset();
                }
                let plan = if did_reset {
                    frayxel::PhasePlan {
                        times: Vec::new(),
                        present_real: true,
                    }
                } else {
                    fx_phases.plan(dt, target, f.outputs.len())
                };
                let mask = f.record_phases_with(&engine, pts, did_reset, &plan.times, |enc, dst| {
                    scaling
                        .convert
                        .copy_or_encode(enc, &engine, cap.texture(), dst);
                })?;
                cap.submitted(&gpu.queue);
                meter.borrow_mut().ms = f.ms;
                let span_ms = dt.clamp(0., 60.) * fraction;
                for (i, &t) in plan.times.iter().enumerate() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let due = Duration::from_secs_f64(span_ms * t as f64 / 1000.);
                    if mask & (1 << i) == 0 || (i > 0 && now.elapsed() > due) {
                        continue;
                    }
                    present(&f.outputs[i], None, &mut motion)?;
                    generated += 1;
                    if responsive && cap.has_newer_frame() {
                        break;
                    }
                    if plan.present_real || i + 1 < plan.times.len() {
                        let credit = if responsive { age.max(0.) } else { 0. };
                        let wait = due
                            .saturating_sub(now.elapsed() + Duration::from_secs_f64(credit / 1000.));
                        if !wait.is_zero() {
                            let wt = Instant::now();
                            sleep::precise_sleep(wait);
                            slept += wt.elapsed();
                        }
                    }
                }
                if generated > before {
                    reasons.success += 1;
                } else if plan.times.is_empty() && !did_reset {
                    reasons.target += 1;
                } else {
                    reasons.no_pair += 1;
                }
                if plan.present_real || generated == before {
                    present(&f.input, None, &mut motion)?;
                }
            } else {
                let mask = f.record_with(&engine, pts, did_reset, |enc, dst| {
                    scaling
                        .convert
                        .copy_or_encode(enc, &engine, cap.texture(), dst);
                })?;
                cap.submitted(&gpu.queue);
                meter.borrow_mut().ms = f.ms;
                let interval = dt.clamp(0., 40.) * fraction / factor as f64;
                for (i, texture) in f.outputs.iter().enumerate() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let due = Duration::from_secs_f64(interval * (i + 1) as f64 / 1000.);
                    if mask & (1 << i) == 0 || (i > 0 && now.elapsed() > due) {
                        continue;
                    }
                    present(texture, None, &mut motion)?;
                    generated += 1;
                    if responsive && cap.has_newer_frame() {
                        break;
                    }
                    let credit = if responsive { age.max(0.) } else { 0. };
                    let wait = due
                        .saturating_sub(now.elapsed() + Duration::from_secs_f64(credit / 1000.));
                    if !wait.is_zero() {
                        let t = Instant::now();
                        sleep::precise_sleep(wait);
                        slept += t.elapsed();
                    }
                }
                if generated > before {
                    reasons.success += 1;
                } else {
                    reasons.no_pair += 1;
                }
                present(&f.input, None, &mut motion)?;
            }
        } else if let Some(r) = rife_engine.as_mut() {
            let video_gap = rife_last_pts > 0. && !(1.0..=250.).contains(&(pts - rife_last_pts));
            if video_gap {
                did_reset = true;
                resets += 1;
                r.reset();
                rife_last_pts = 0.;
            }
            let outcome = r.push_frame_with(&engine, opt.generation.scene, true, |enc, dst| {
                scaling
                    .convert
                    .copy_or_encode(enc, &engine, cap.texture(), dst);
            })?;
            cap.submitted(&gpu.queue);
            match outcome {
                rife::PushOutcome::Duplicate => {
                    skipped += 1;
                    continue;
                }
                rife::PushOutcome::First => {
                    rife_last_pts = pts;
                    reasons.no_pair += 1;
                    present(r.current_input(), None, &mut motion)?;
                }
                rife::PushOutcome::SceneCut => {
                    rife_last_pts = pts;
                    cuts += 1;
                    reasons.cut += 1;
                    present(r.current_input(), None, &mut motion)?;
                }
                rife::PushOutcome::Pair => {
                    let video_dt = if rife_last_pts > 0. {
                        (pts - rife_last_pts).clamp(4., 120.)
                    } else {
                        41.67
                    };
                    rife_last_pts = pts;
                    let n = if adaptive {
                        budget.choose(video_dt, target)
                    } else {
                        factor as usize
                    }
                    .clamp(1, r.outputs.len() + 1);
                    let period = guard.period(video_dt, dropped_delta) * if responsive { 1.0 } else { 1.4 };
                    if n <= 1 {
                        reasons.target += 1;
                    } else if guard.skip(age) {
                        reasons.cooldown += 1;
                    } else if age > period * 0.95 {
                        reasons.late += 1;
                    } else {
                        let interval = video_dt / n as f64;
                        for i in 0..(n - 1) {
                            if stop.load(Ordering::Acquire) {
                                break;
                            }
                            let due = Duration::from_secs_f64(interval * (i + 1) as f64 / 1000.);
                            if i > 0 && now.elapsed() > due {
                                break;
                            }
                            let t = (i + 1) as f32 / n as f32;
                            let tex = r.generate_phase(&engine, i, t)?;
                            present(tex, None, &mut motion)?;
                            generated += 1;
                            if responsive && cap.has_newer_frame() {
                                break;
                            }
                            let wait = due.saturating_sub(now.elapsed());
                            if !wait.is_zero() {
                                let wt = Instant::now();
                                sleep::precise_sleep(wait);
                                slept += wt.elapsed();
                            }
                        }
                        if generated > before {
                            reasons.success += 1;
                        } else {
                            reasons.deadline += 1;
                        }
                    }
                    meter.borrow_mut().ms = r.ms;
                    present(r.current_input(), None, &mut motion)?;
                }
            }
        } else if let Some(s) = stream.as_mut() {
            let (resuming, retry) = passthrough.resume();
            let slot = if zero_copy {
                cap.slot()
            } else {
                let s_slot = frames % s.inputs();
                scaling.convert.copy_or_draw(
                    &engine,
                    cap.texture(),
                    s.input_texture(s_slot),
                );
                cap.submitted(&gpu.queue);
                s_slot
            };
            if resuming || !(1.0..=150.).contains(&dt) {
                if has_prev && !resuming {
                    resets += 1;
                }
                did_reset = true;
                s.reset();
                if let Some(old) = pinned.take() {
                    cap.release_slot(old, &gpu.queue);
                }
                if let Some(p) = &mut scheduler {
                    p.reset();
                }
            }
            if let Some(p) = &mut scheduler {
                if !p.source(&engine, s, slot, pts, dropped_delta as u32)? {
                    reasons.pacer += 1;
                }
                let work_cost = now.elapsed().as_secs_f64() * 1000.;
                timing.record_work(work_cost);
                stutters.record(&sample, work_cost, frame_max_surface.take(), did_reset);
                frames += 1;
                continue;
            }
            let n = if adaptive {
                budget.choose(dt, target)
            } else {
                let requested = factor as usize;
                if gov.low_res && responsive && !hdr && !opt.warp {
                    passthrough.recovery_limit(requested)
                } else {
                    requested
                }
            };
            meter.borrow_mut().poll();
            if did_reset {
                guard.reset_timing();
            }
            let period = guard.period(dt, dropped_delta) * if responsive { 1.0 } else { 1.4 };
            // A bounded probe only attempts a midpoint. Keep the ordinary
            // deadline for very stale captures and preserve scene-cut protection.
            let probe = retry && !did_reset && age < 90. && n > 1;
            let n = if probe {
                2
            } else if adaptive {
                let meter = meter.borrow();
                let [pair, mid] = meter.ms;
                adaptive::fit(n, period, pair, mid, meter.phase_cost(mid, 2.) - mid)
            } else {
                n
            };
            let protect = n > 1 && has_prev && !did_reset && !probe;
            // The pre-acquire wait precedes WGC selection. A fresh replacement
            // can arrive during that wait, so use its actual age here.
            let cooling = guard.cooling();
            if n == 1 {
                reasons.target += 1;
            }
            let n = if protect && guard.skip(age) {
                if cooling {
                    reasons.cooldown += 1;
                } else {
                    reasons.late += 1;
                }
                1
            } else {
                n
            };
            if n > 1 && gov.shed && frames % 2 == 0 {
                reasons.shed += 1;
            }
            let n = if gov.shed {
                if frames % 2 == 0 { 1 } else { n.min(2) }
            } else {
                n
            };
            detector.recycle()?;
            let prev_slot = if zero_copy {
                pinned
            } else {
                Some((slot + s.inputs() - 1) % s.inputs())
            };
            let cut = if opt.generation.scene && has_prev && !did_reset && n > 1 {
                if let Some(prev) = prev_slot
                    && let Some(read) = s.classify(gpu, prev, slot)
                {
                    detector
                        .resolve(
                            gpu,
                            read,
                            Duration::from_secs_f64(
                                ((period * 1.1 - age - now.elapsed().as_secs_f64() * 1000.) * 0.15)
                                    .clamp(0., 1.5)
                                    / 1000.,
                            ),
                        )?
                        .is_some_and(|c| {
                            let cut = c.kind == flyhigh_engine::stream::IntervalKind::Cut;
                            if !cut {
                                complexity += c.mean;
                                scene_samples += 1;
                            }
                            // A large disocclusion leaves little reliable motion to interpolate.
                            cut || (c.lost > 0.65 && c.astray > 0.4 && c.mean > 0.08)
                        })
                } else {
                    false
                }
            } else {
                false
            };
            if cut {
                cuts += 1;
            }
            let bypass = n == 1 || cut;
            // Sampling by capture index can miss every pair during repeated drains.
            let sample_gpu = !bypass && pair_samples % 5 == 0 && meter.borrow().sample();
            if !bypass {
                pair_samples = pair_samples.wrapping_add(1);
            }
            let prior = reasons.deadline;
            if bypass {
                if cut {
                    reasons.cut += 1;
                }
                s.push_idle(gpu, slot, pts)?;
            } else if {
                let push = if sample_gpu {
                    let (push, run) = s.push_timed(gpu, slot, pts)?;
                    meter.borrow_mut().add(0, run);
                    push
                } else {
                    s.push(gpu, slot, pts)?
                };
                if push.stats_pending {
                    s.resolve_stats(gpu)?;
                }
                push.interval.is_some()
            } {
                let fraction = if responsive { 0.55 } else { 1.0 };
                // Dropped sources should not stretch the next display cadence.
                let paced_dt = if dropped_delta > 0 {
                    dt.min(period)
                } else {
                    dt
                };
                let interval = Duration::from_secs_f64(paced_dt.clamp(0., 40.) / 1000.);
                for i in 1..n {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let phase = i as f32 / n as f32;
                    let due = interval.mul_f64(fraction * i as f64 / n as f64);
                    // Low-latency pacing shortens sleep, not the phase's useful lifetime.
                    let deadline = interval.mul_f64(i as f64 / n as f64);
                    if i > 1 && now.elapsed() > deadline {
                        continue;
                    }
                    if (protect || probe)
                        && now.elapsed().as_secs_f64() * 1000. + age
                            > if probe { 90. } else { period * 1.1 }
                    {
                        if generated == before {
                            guard.bypassed += 1;
                            reasons.deadline += 1;
                        }
                        break;
                    }
                    let result = if sample_gpu && (i == 1 || (i == 2 && s.tex_options().linear_t)) {
                        let (g, run) = s.generate_timed(gpu, phase, 0)?;
                        meter.borrow_mut().add(i, run);
                        g
                    } else {
                        s.generate(gpu, phase, 0)?
                    };
                    if matches!(result, Generated::Written) {
                        present(
                            &s.output_texture(0).clone(),
                            Some((s, Shown::Output(0))),
                            &mut motion,
                        )?;
                        generated += 1;
                        // Late captures already consumed part of the pacing budget.
                        let credit = if responsive {
                            Duration::from_secs_f64(age / 1000.)
                        } else {
                            Duration::ZERO
                        };
                        // Prefer the newest original when a WGC replacement is already ready.
                        let wait = if responsive && cap.has_newer_frame() {
                            Duration::ZERO
                        } else {
                            due.saturating_sub(credit + now.elapsed())
                        };
                        if !wait.is_zero() {
                            let t = Instant::now();
                            sleep::precise_sleep(wait);
                            slept += t.elapsed();
                        }
                    }
                }
            }
            if generated > before {
                reasons.success += 1;
            } else if !bypass && prior == reasons.deadline {
                reasons.no_pair += 1;
            }
            present(
                &s.input_texture(slot).clone(),
                Some((s, Shown::Input(slot))),
                &mut motion,
            )?;
            if zero_copy {
                if let Some(old) = pinned.replace(slot) {
                    cap.release_slot(old, &gpu.queue);
                }
            }
        } else {
            present(cap.texture(), None, &mut motion)?;
            cap.submitted(&gpu.queue);
        }
        timing.pacing_ms += slept.as_secs_f64() * 1000.;
        // Only charge actual generated work. A bypass must never extend its own cooldown.
        let cost = now.elapsed().saturating_sub(slept).as_secs_f64() * 1000.;
        timing.record_work(cost);
        if generated > before {
            let stalled = cost > 55. || frame_max_surface.get() > 45.;
            if gov.low_res && responsive && !paced && !hdr && !opt.warp {
                passthrough.generated(stalled);
            } else if stalled {
                passthrough.stall();
            }
            let tolerance = if responsive { 1.0 } else { 1.4 };
            let [pair, mid] = meter.borrow().ms;
            guard.account(
                cost / tolerance,
                age / tolerance,
                frame_max_surface.get() / tolerance,
                if pair > 0. && mid > 0. {
                    pair + meter.borrow().phase_cost(mid, (generated - before) as f64)
                } else {
                    0.
                },
            );
        }
        stutters.record(&sample, cost, frame_max_surface.take(), did_reset);
        if adaptive {
            budget.account(cost, dt, generated - before);
        }
        // WGC SystemRelativeTime and QPC share a monotonic time base, but ignore negative offsets.
        let mut ticks = 0;
        unsafe {
            QueryPerformanceCounter(&mut ticks)?;
        }
        timing.record_delay(ticks as f64 * 1000. / frequency as f64 - pts);
        frames += 1;
    }
    Ok(())
}
