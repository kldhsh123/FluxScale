use crate::{State, capture::Capture};
use anyhow::{Context, Result, ensure};
use flyhigh_engine::{
    Engine, EngineOptions, Model, SessionOptions,
    stream::{Generated, Shown, Stream, StreamOptions},
};
use raw_window_handle::{Win32WindowHandle, WindowsDisplayHandle};
use serde_json::json;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Performance::*, WinRT::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

unsafe extern "system" fn output_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}
struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

struct Blit {
    coeff: Option<wgpu::Buffer>,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    bindings: std::cell::RefCell<std::collections::HashMap<wgpu::Texture, wgpu::BindGroup>>,
}
impl Blit {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sharp: bool,
        nearest: bool,
        guard: bool,
        filter: i64,
        strength: f64,
    ) -> Self {
        let code = match filter {
            4 | 6 => concat!(include_str!("scale.wgsl"), "\n", include_str!("fsr.wgsl")),
            5 => concat!(include_str!("scale.wgsl"), "\n", include_str!("nis.wgsl")),
            _ => include_str!("scale.wgsl"),
        };
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("FluxScale spatial filter"),
            source: wgpu::ShaderSource::Wgsl(code.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(if guard { "guarded" } else { "vs" }),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(if filter == 7 {
                    "pack_hdr"
                } else if filter == 8 {
                    "unpack_hdr"
                } else if filter == 4 {
                    "easu"
                } else if filter == 5 {
                    "nis"
                } else if filter == 6 {
                    "rcas"
                } else if filter == 3 {
                    "lanczos"
                } else if sharp {
                    "enhance"
                } else {
                    "copy"
                }),
                targets: &[Some(format.into())],
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("strength", strength)],
                    ..Default::default()
                },
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: if nearest {
                wgpu::FilterMode::Nearest
            } else {
                wgpu::FilterMode::Linear
            },
            min_filter: if nearest {
                wgpu::FilterMode::Nearest
            } else {
                wgpu::FilterMode::Linear
            },
            ..Default::default()
        });
        let coeff = (filter == 5).then(|| {
            use wgpu::util::DeviceExt;
            let bytes: Vec<_> = crate::nis_coeff::COEFF
                .iter()
                .flatten()
                .flat_map(|x| x.to_le_bytes())
                .collect();
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("NIS coefficients"),
                contents: &bytes,
                usage: wgpu::BufferUsages::UNIFORM,
            })
        });
        Self {
            coeff,
            pipeline,
            sampler,
            bindings: Default::default(),
        }
    }
    fn draw(
        &self,
        engine: &Engine,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
        ratio: f32,
        pointer: Option<&std::cell::RefCell<crate::cursor::Pointer>>,
        overlay: Option<&std::cell::RefCell<crate::osd::Overlay>>,
    ) {
        let gpu = engine.gpu();
        // Only fixed capture and Stream slots are sampled, never swapchain images.
        let mut bindings = self.bindings.borrow_mut();
        let bind = bindings.entry(src.clone()).or_insert_with(|| {
            let view = src.create_view(&Default::default());
            let mut entries = vec![
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ];
            if let Some(coeff) = &self.coeff {
                entries.push(wgpu::BindGroupEntry {
                    binding: 2,
                    resource: coeff.as_entire_binding(),
                });
            }
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let view = dst.create_view(&Default::default());
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let (w, h) = (dst.width() as f32, dst.height() as f32);
            let (a, b) = (src.width() as f32, src.height() as f32);
            let k = crate::cursor::fit_scale(w, h, a, b, ratio);
            pass.set_viewport(
                ((w - a * k) / 2.).max(0.),
                ((h - b * k) / 2.).max(0.),
                (a * k).min(w),
                (b * k).min(h),
                0.,
                1.,
            );
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &*bind, &[]);
            pass.draw(0..3, 0..1);
            if let Some(c) = pointer {
                c.borrow_mut().draw(engine, &mut pass, w, h);
            }
            if let Some(o) = overlay {
                o.borrow_mut().draw(&mut pass, w, h);
            }
        }
        gpu.queue.submit([enc.finish()]);
    }
}

pub fn run(
    handle: usize,
    opt: &serde_json::Value,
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
    let full = opt["full"] == true;
    let fg = opt["fg"] == true;
    let sharp = opt["sharp"] == true;
    let target = opt["target"].as_f64().unwrap_or(120.).clamp(24., 360.);
    let responsive = opt["responsive"] == true;
    let factor = opt["factor"].as_u64().unwrap_or(2).clamp(2, 4);
    let paced = fg && opt["pacer"] == true;
    let adaptive = opt["adaptive"] == true;
    let depth = opt["queue"].as_u64().unwrap_or(3).clamp(1, 3) as usize;
    let source = HWND(handle as _);
    let engine = Engine::new(&EngineOptions {
        backend: Some(wgpu::Backends::DX12),
        adapter: opt["gpu"].as_str().map(String::from),
        autotune: false,
        ..Default::default()
    })?;
    let gpu = engine.gpu();
    eprintln!("DX12 GPU: {:?}", gpu.adapter.get_info());
    let dxgi = opt["dxgi"] == true;
    let api = if dxgi { "DXGI" } else { "WGC" };
    let hdr = opt["hdr"] == true;
    ensure!(!(dxgi && hdr), "engine.hdrWgc");
    let independent = !dxgi && opt["independent"] == true;
    let mut cap = Capture::new(
        &engine,
        source,
        depth,
        !independent && opt["cursor"] == true,
        dxgi,
        hdr,
    )?;
    let (w, h) = (cap.texture().width(), cap.texture().height());
    let mut stream = if fg {
        let dir = std::env::current_exe()?.with_file_name("models");
        let model = Model::from_dir(&dir).context("engine.model")?;
        let mut session = SessionOptions::new(w, h);
        if opt["fast"] == true {
            session.fast_render = true;
            session.linear_t = true;
            session.k = 1;
            session.repair = 0;
            if w.max(h) > 960 {
                let scale = 640. / w.max(h) as f64;
                let dim = |x: u32| ((x as f64 * scale / 8.).round() as u32 * 8).max(64).min(x);
                session.internal = flyhigh_engine::Internal::Size(dim(w), dim(h));
            }
        }
        Some(Stream::open(
            &engine,
            &model,
            &session,
            &StreamOptions {
                inputs: if paced {
                    crate::pacing::INPUTS as u32
                } else {
                    3
                },
                held_frames: paced.then(Default::default),
                // Keep generation in slot 0. A distinct destination avoids FlyHigh's
                // scratch-texture copy when compensating a generated frame.
                outputs: if paced {
                    crate::pacing::OUTPUTS as u32
                } else if opt["warp"] == true {
                    2
                } else {
                    1
                },
                ..Default::default()
            },
        )?)
    } else {
        None
    };
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    };
    let mut hz = 60.;
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let handle = if let Some((x, y)) = opt["screen"].as_str().and_then(|s| s.split_once(',')) {
            MonitorFromPoint(
                POINT {
                    x: x.parse()?,
                    y: y.parse()?,
                },
                MONITOR_DEFAULTTONEAREST,
            )
        } else {
            MonitorFromWindow(source, MONITOR_DEFAULTTONEAREST)
        };
        GetMonitorInfoW(handle, &mut monitor).ok()?;
        if paced {
            use windows::Win32::Graphics::Gdi::*;
            let mut ext = MONITORINFOEXW::default();
            ext.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(handle, &mut ext.monitorInfo).ok()?;
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(
                windows::core::PCWSTR(ext.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
                && mode.dmDisplayFrequency > 1
            {
                hz = mode.dmDisplayFrequency as f64;
            }
        }
    }
    let bounds = monitor.rcMonitor;
    let (sw, sh) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    let (ow, oh, style, ex) = if full {
        (
            sw,
            sh,
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        )
    } else {
        (
            sw.min(1024),
            sh.min(640),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | if dxgi {
                    WS_EX_NOACTIVATE
                } else {
                    WINDOW_EX_STYLE(0)
                },
        )
    };
    let instance = HINSTANCE(unsafe { GetModuleHandleW(None)? }.0);
    let class = WNDCLASSW {
        hInstance: instance,
        lpszClassName: w!("FluxScaleOutput"),
        lpfnWndProc: Some(output_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        ..Default::default()
    };
    unsafe {
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread().into());
        }
    }
    let window = Window(unsafe {
        CreateWindowExW(
            ex,
            class.lpszClassName,
            w!("FluxScale"),
            style,
            if full { bounds.left } else { bounds.left + 48 },
            if full { bounds.top } else { bounds.top + 48 },
            ow,
            oh,
            None,
            None,
            Some(instance),
            None,
        )?
    });
    let mut rect = RECT::default();
    unsafe {
        if dxgi {
            SetWindowDisplayAffinity(window.0, WDA_EXCLUDEFROMCAPTURE)?;
        }
        if full {
            SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA)?;
        }
        if full || dxgi {
            if GetForegroundWindow() != source {
                let _ = SetForegroundWindow(source);
            }
        }
        GetClientRect(window.0, &mut rect)?;
    }
    // The surface is dropped before the owning window on this thread.
    let surface = unsafe {
        gpu.instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(WindowsDisplayHandle::new().into()),
                raw_window_handle: Win32WindowHandle::new((window.0.0 as isize).try_into()?).into(),
            })?
    };
    let mut config = surface
        .get_default_config(&gpu.adapter, rect.right as _, rect.bottom as _)
        .context("engine.dx")?;
    config.format = wgpu::TextureFormat::Bgra8Unorm;
    if hdr {
        config.format = wgpu::TextureFormat::Rgba16Float;
        config.color_space = wgpu::SurfaceColorSpace::ExtendedSrgbLinear;
    }
    config.desired_maximum_frame_latency = opt["latency"].as_u64().unwrap_or(2).clamp(1, 3) as u32;
    if responsive {
        config.desired_maximum_frame_latency = 1;
    }
    config.present_mode = if opt["vrr"] == true {
        anyhow::ensure!(
            surface
                .get_capabilities(&gpu.adapter)
                .present_modes
                .contains(&wgpu::PresentMode::Immediate),
            "engine.noTearing"
        );
        wgpu::PresentMode::Immediate
    } else if opt["nosync"] == true {
        wgpu::PresentMode::AutoNoVsync
    } else {
        wgpu::PresentMode::AutoVsync
    };
    surface.configure(&gpu.device, &config);
    let convert = Blit::new(
        &gpu.device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
        false,
        false,
        if hdr { 7 } else { 0 },
        0.,
    );
    let filter = opt["filter"].as_i64().unwrap_or(0).clamp(0, 5);
    let strength = opt["strength"].as_f64().unwrap_or(0.85).clamp(0., 1.5);
    let ratio = opt["ratio"].as_f64().unwrap_or(0.) as f32;
    let scale = Blit::new(
        &gpu.device,
        config.format,
        sharp,
        opt["nearest"] == true,
        fg && opt["warp"] == true,
        filter,
        strength,
    );
    let output_scale = crate::cursor::fit_scale(config.width as f32, config.height as f32, w as f32, h as f32, ratio);
    let fsr = if filter == 4 {
        let tmp = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FSR EASU output"),
            size: wgpu::Extent3d {
                width: ((w as f32 * output_scale).round() as u32).max(1),
                height: ((h as f32 * output_scale).round() as u32).max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Some((
            tmp,
            Blit::new(&gpu.device, config.format, false, false, false, 6, strength),
        ))
    } else {
        None
    };
    let intermediate = |width, height| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HDR encoded working image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    };
    let hdr_output = hdr.then(|| {
        (
            intermediate(config.width, config.height),
            Blit::new(&gpu.device, config.format, false, false, false, 8, 0.),
        )
    });
    let hdr_input = (hdr && !fg).then(|| {
        (
            intermediate(w, h),
            Blit::new(&gpu.device, config.format, false, false, false, 7, 0.),
        )
    });
    let pointer = independent.then(|| {
        crate::cursor::Pointer::new(
            &engine,
            config.format,
            source,
            [w as f32, h as f32],
            ratio,
            fg && opt["warp"] == true,
            opt["cursor_scale"].as_f64().unwrap_or(1.).clamp(0.5, 3.) as f32,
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
    let mut motion = if let Some(s) = stream.as_mut().filter(|_| opt["warp"] == true) {
        let mut opts = *s.warp_options();
        opts.hfov_deg = opt["fov"].as_f64().unwrap_or(106.);
        // Perspective magnifies the centre displacement near the corners.
        let radius =
            (opts.hfov_deg.to_radians() * 0.5).tan() * (1.0 + (h as f64 / w as f64).powi(2)).sqrt();
        let margin = 0.015 * w.min(h) as f64;
        opts.calib.max_shift_px = (margin - 3.).max(0.)
            * 0.90
            * opt["warp_strength"].as_f64().unwrap_or(1.).clamp(0., 1.)
            / (1. + radius * radius);
        opts.calib.off_r = 0.82;
        s.set_warp_options(gpu, opts)?;
        Some(crate::motion::Motion::new(window.0, source, frequency)?)
    } else {
        None
    };
    let present = |src: &wgpu::Texture,
                   stream_frame: Option<(&mut Stream, Shown)>,
                   motion: &mut Option<crate::motion::Motion>|
     -> Result<()> {
        let acquire = Instant::now();
        let out = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            e => anyhow::bail!("engine.surface {e:?}"),
        };
        let wait = acquire.elapsed();
        waits.borrow_mut().push(wait);
        frame_max_surface.set(frame_max_surface.get().max(wait.as_secs_f64() * 1000.));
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
        let pointer_layer = pointer.as_ref().filter(|_| !hdr);
        let osd = overlay.as_ref().filter(|_| !hide.load(Ordering::Relaxed));
        let source = if let Some((tmp, pack)) = &hdr_input {
            pack.draw(&engine, source, tmp, 1., None, None);
            tmp
        } else {
            source
        };
        let (dst, layer) = if let Some((tmp, _)) = &hdr_output {
            (tmp, None)
        } else {
            (&out.texture, osd)
        };
        if let Some((tmp, rcas)) = &fsr {
            scale.draw(&engine, source, tmp, 0., None, None);
            rcas.draw(&engine, tmp, dst, 1., pointer_layer, layer);
        } else {
            scale.draw(&engine, source, dst, ratio, pointer_layer, layer);
        }
        if let Some((tmp, unpack)) = &hdr_output {
            unpack.draw(&engine, tmp, &out.texture, 1., pointer.as_ref(), osd);
        }
        gpu.queue.present(out);
        Ok(())
    };
    let mut scheduler = if paced {
        Some(crate::pacing::Scheduler::new(hz, target, responsive)?)
    } else {
        None
    };
    let mut prev_submitted = 0;
    let mut prev_drop = 0;
    cap.start()?;
    let mut last = 0.;
    let mut frames = 0usize;
    let mut copy_ms = 0.;
    let mut capture_ms = 0.;
    let mut pacing_ms = 0.;
    let mut bypassed = 0usize;
    let mut max_dt_ms = 0.0_f64;
    let mut max_capture_ms = 0.0_f64;
    let mut max_work_ms = 0.0_f64;
    let mut resets = 0usize;
    let mut stutters = 0usize;
    let mut suppressed_stutters = 0usize;
    let mut last_stutter_log = Instant::now() - Duration::from_secs(1);
    let mut delay: f64 = 0.;
    let mut generated = 0usize;
    let mut start = Instant::now();
    let mut previous = 0;
    let mut previous_generated = 0;
    let mut drag = None;
    let mut clipped = ClipGuard(None);
    let mut last_accepted = None;
    let mut cooldown = 0usize;
    let mut credit_frames = 0.0_f64;
    let mut budget_factor = 4usize;
    let mut stable = 0usize;
    let mut skipped = 0;
    let mut paused = false;
    let mut show_next = true;
    let mut resume_after = 0.;
    let mut last_frame = start;
    while !stop.load(Ordering::Acquire) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_INPUT && !paused {
                    if let (Some(m), Some(s)) = (motion.as_ref(), stream.as_mut()) {
                        m.input(&msg, &engine, s)?;
                    }
                }
                if msg.message == WM_CLOSE {
                    return Ok(());
                }
                // Avoid entering the modal system move loop on the render thread.
                if !full && msg.hwnd == window.0 {
                    match msg.message {
                        WM_LBUTTONDOWN | WM_NCLBUTTONDOWN
                            if msg.message == WM_LBUTTONDOWN
                                || msg.wParam.0 == HTCAPTION as usize =>
                        {
                            let mut bounds = RECT::default();
                            GetWindowRect(window.0, &mut bounds)?;
                            drag = Some((msg.pt.x - bounds.left, msg.pt.y - bounds.top));
                            let _ = SetCapture(window.0);
                            continue;
                        }
                        WM_MOUSEMOVE if GetCapture() == window.0 => {
                            if let Some((x, y)) = drag {
                                SetWindowPos(
                                    window.0,
                                    None,
                                    msg.pt.x - x,
                                    msg.pt.y - y,
                                    0,
                                    0,
                                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                                )?;
                                continue;
                            }
                        }
                        WM_LBUTTONUP if drag.take().is_some() => {
                            if GetCapture() == window.0 {
                                ReleaseCapture()?;
                            }
                            continue;
                        }
                        _ => {}
                    }
                }
                DispatchMessageW(&msg);
            }
            if !IsWindow(Some(source)).as_bool() || !IsWindow(Some(window.0)).as_bool() {
                break;
            }
            let held = manual.load(Ordering::Acquire);
            if held
                || IsIconic(source).as_bool()
                || ((full || dxgi) && GetForegroundWindow() != source)
            {
                if !paused {
                    let _ = ShowWindow(window.0, SW_HIDE);
                    clipped = ClipGuard(None);
                    paused = true;
                    if let Some(s) = stream.as_mut() {
                        s.set_mouse_captured(false);
                    }
                }
                *state.lock().unwrap() = json!({"state":"paused","manual":held,"frames":frames});
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            if paused {
                // Discard pre-switch timestamps, including any outstanding D3D11 copy.
                let mut ticks = 0;
                QueryPerformanceCounter(&mut ticks)?;
                resume_after = ticks as f64 * 1000. / frequency as f64;
                if let Some(s) = stream.as_mut() {
                    s.reset();
                }
                last = 0.;
                last_accepted = None;
                cooldown = 0;
                credit_frames = 0.;
                budget_factor = 4;
                stable = 0;
                if let Some(p) = &mut scheduler {
                    p.reset();
                    prev_submitted = p.submitted;
                    p.delay = 0.;
                    p.originals = 0;
                }
                previous = frames;
                previous_generated = generated;
                delay = 0.;
                capture_ms = 0.;
                copy_ms = 0.;
                pacing_ms = 0.;
                bypassed = 0;
                max_dt_ms = 0.;
                max_capture_ms = 0.;
                max_work_ms = 0.;
                resets = 0;
                stutters = 0;
                suppressed_stutters = 0;
                frame_max_surface.set(0.);
                waits.borrow_mut().clear();
                warp_cpu.take();
                start = Instant::now();
                last_frame = start;
                paused = false;
                show_next = true;
                *state.lock().unwrap() = json!({"state":"resuming"});
            }
        }
        ensure!(
            dxgi || last_frame.elapsed() < Duration::from_secs(10),
            "engine.noFrames"
        );
        gpu.device.poll(wgpu::PollType::Poll)?;
        if let (Some(p), Some(s)) = (&mut scheduler, &mut stream) {
            if let Some((shown, pts)) = p.tick(&engine, s)? {
                let tex = match shown {
                    Shown::Input(i) => s.input_texture(i),
                    Shown::Output(i) => s.output_texture(i),
                }
                .clone();
                frame_max_surface.set(0.);
                present(&tex, Some((s, shown)), &mut motion)?;
                let surf_ms = frame_max_surface.take();
                if surf_ms > 20. {
                    stutters += 1;
                    if last_stutter_log.elapsed() >= Duration::from_millis(250) {
                        eprintln!(
                            "[stutter] reason=surface frame={frames} surface={surf_ms:.1}ms paced=true suppressed={suppressed_stutters}"
                        );
                        suppressed_stutters = 0;
                        last_stutter_log = Instant::now();
                    } else {
                        suppressed_stutters += 1;
                    }
                }
                p.submitted += 1;
                if let Some(pts) = pts {
                    let mut ticks = 0;
                    unsafe {
                        QueryPerformanceCounter(&mut ticks)?;
                    }
                    p.delay += (ticks as f64 * 1000. / frequency as f64 - pts).max(0.);
                    p.originals += 1;
                } else {
                    generated += 1;
                }
            }
        }
        let elapsed = start.elapsed().as_secs_f64();
        if !show_next && elapsed >= 1. {
            let count = frames - previous;
            let fps = (count as f64 / elapsed).round();
            let outputs = scheduler
                .as_ref()
                .map_or(count + generated - previous_generated, |p| {
                    p.submitted - prev_submitted
                });
            let output = (outputs as f64 / elapsed).round();
            if let Some(p) = &mut scheduler {
                prev_submitted = p.submitted;
                delay = p.delay * count.max(1) as f64 / p.originals.max(1) as f64;
                p.delay = 0.;
                p.originals = 0;
            }
            if !full {
                let labels = labels.lock().unwrap();
                let [name, input, out] = &*labels;
                let title = if opt["show"] == false {
                    name.clone()
                } else {
                    format!("{name}   |   {input} {fps} FPS   ·   {out} {output} FPS")
                };
                unsafe {
                    SetWindowTextW(window.0, &HSTRING::from(title))?;
                }
            }
            let mean = |ms: f64| (ms * 10. / count.max(1) as f64).round() / 10.;
            let mut samples = waits.borrow_mut();
            samples.sort_unstable();
            let surface_ms = samples.iter().sum::<Duration>().as_secs_f64() * 1000.;
            let p95 = samples
                .get((samples.len() * 95).div_ceil(100).saturating_sub(1))
                .map_or(0., |d| (d.as_secs_f64() * 10000.).round() / 10.);
            let max_surface = samples
                .last()
                .map_or(0., |d| (d.as_secs_f64() * 10000.).round() / 10.);
            samples.clear();

            let round1 = |ms: f64| (ms * 10.).round() / 10.;
            let per_output = |ms: f64| (ms * 10. / outputs.max(1) as f64).round() / 10.;
            *state.lock().unwrap() = json!({"output_scale":output_scale,"cursor_draws":pointer.as_ref().map(|p|p.borrow().draws),"hdr":hdr,"filter":filter,"pacer":scheduler.as_ref().map(|p|p.stats()),"desktop_merged":cap.desktop_merged,"cross_gpu":cap.cross_gpu(),"capture_api":api,"depth":config.desired_maximum_frame_latency,"surface_p95_ms":p95,"surface_per_output_ms":per_output(surface_ms),"warp_cpu_ms":per_output(warp_cpu.take().as_secs_f64()*1000.),"warped":motion.as_ref().map(|m|m.applied),"surface_ms":mean(surface_ms),"copy_ms":mean(copy_ms),"queue_ms":mean((capture_ms-copy_ms).max(0.)),"capture_ms":mean(capture_ms),"pacing_ms":mean(pacing_ms),"work_ms":mean((delay-capture_ms-pacing_ms).max(0.)),"bypassed":bypassed,"max_dt_ms":round1(max_dt_ms),"max_capture_ms":round1(max_capture_ms),"max_work_ms":round1(max_work_ms),"max_surface_ms":max_surface,"resets":resets,"stutters":stutters,"state":"running","width":w,"height":h,"frames":frames,"generated":generated,"fps":fps,"output_fps":output,"delay_ms":(delay*10./count.max(1) as f64).round()/10.,"skipped":skipped+cap.dropped,"gpu":gpu.adapter.get_info().name});
            if let Some(o) = &overlay {
                let labels = labels.lock().unwrap();
                let lines = [
                    format!("{} {fps}  /  {} {output} FPS", labels[1], labels[2]),
                    format!("{api}  {:.1} ms   P95  {p95:.1} ms", mean(capture_ms)),
                    format!("{api} → Present   {:.1} ms", mean(delay)),
                    format!(
                        "DX12   {:.1} ms    ×{}",
                        per_output(surface_ms),
                        scheduler.as_ref().map_or(factor, |p| p.factor())
                    ),
                ];
                o.borrow_mut().update(&engine, &lines)?;
            }
            delay = 0.;
            copy_ms = 0.;
            capture_ms = 0.;
            pacing_ms = 0.;
            bypassed = 0;
            max_dt_ms = 0.;
            max_capture_ms = 0.;
            max_work_ms = 0.;
            resets = 0;
            stutters = 0;
            previous = frames;
            previous_generated = generated;
            start = Instant::now();
        }
        let Some(pts) = cap.next(paced, show_next && start.elapsed() < Duration::from_secs(2))?
        else {
            continue;
        };
        let now = Instant::now();
        last_frame = now;
        if pts < resume_after {
            cap.submitted(&gpu.queue);
            continue;
        }
        if show_next {
            unsafe {
                if (full || dxgi) && GetForegroundWindow() != source {
                    cap.submitted(&gpu.queue);
                    continue;
                }
                if full && opt["clip"] == true {
                    clipped.apply(source)?;
                }
                let _ = ShowWindow(window.0, SW_SHOWNOACTIVATE);
            }
            show_next = false;
            start = now;
        }
        if adaptive && last_accepted.is_some_and(|t: f64| pts - t < 950. / target) {
            cap.submitted(&gpu.queue);
            skipped += 1;
            continue;
        }
        let mut ready = 0;
        unsafe {
            QueryPerformanceCounter(&mut ready)?;
        }
        let age = (ready as f64 * 1000. / frequency as f64 - pts).max(0.);
        let copy = cap.copy_time.as_secs_f64() * 1000.;
        copy_ms += copy;
        capture_ms += age;
        max_capture_ms = max_capture_ms.max(age);
        let before = generated;
        let mut slept = Duration::ZERO;
        last_accepted = Some(pts);
        let has_prev = last > 0.;
        let dt = pts - last;
        last = pts;
        if has_prev {
            max_dt_ms = max_dt_ms.max(dt.max(0.));
        }
        frame_max_surface.set(0.);
        let mut did_reset = false;
        let dropped_delta = cap.dropped.saturating_sub(prev_drop);
        prev_drop = cap.dropped;
        let mut log_stutter = |work_cost: f64, surf_ms: f64, is_reset: bool| {
            let mut reasons: [&str; 6] = [""; 6];
            let mut n = 0;
            if is_reset {
                reasons[n] = "reset";
                n += 1;
            } else if has_prev && dt > 50. {
                reasons[n] = "gap";
                n += 1;
            }
            if age > 25. {
                reasons[n] = "capture";
                n += 1;
            }
            if work_cost > 35. {
                reasons[n] = "work";
                n += 1;
            }
            if surf_ms > 20. {
                reasons[n] = "surface";
                n += 1;
            }
            if dropped_delta > 0 {
                reasons[n] = "drop";
                n += 1;
            }
            if n == 0 {
                return;
            }
            stutters += 1;
            if is_reset || last_stutter_log.elapsed() >= Duration::from_millis(250) {
                let reason = reasons[..n].join("+");
                let dt_val = if has_prev { dt } else { 0. };
                eprintln!(
                    "[stutter] reason={reason} frame={frames} dt={dt_val:.1}ms capture={age:.1}ms(queue={:.1}ms,copy={copy:.1}ms) work={work_cost:.1}ms surface={surf_ms:.1}ms dropped={dropped_delta} paced={paced} suppressed={suppressed_stutters}",
                    (age - copy).max(0.)
                );
                suppressed_stutters = 0;
                last_stutter_log = Instant::now();
            } else {
                suppressed_stutters += 1;
            }
        };
        if let Some(s) = stream.as_mut() {
            let slot = frames % s.inputs();
            convert.draw(
                &engine,
                cap.texture(),
                s.input_texture(slot),
                1.,
                None,
                None,
            );
            cap.submitted(&gpu.queue);
            if !(1.0..=150.).contains(&dt) {
                if has_prev {
                    resets += 1;
                    did_reset = true;
                }
                s.reset();
                if let Some(p) = &mut scheduler {
                    p.reset();
                }
            }
            if let Some(p) = &mut scheduler {
                if !p.source(&engine, s, slot, pts, dropped_delta as u32)? {
                    bypassed += 1;
                }
                let work_cost = now.elapsed().as_secs_f64() * 1000.;
                max_work_ms = max_work_ms.max(work_cost);
                log_stutter(work_cost, frame_max_surface.take(), did_reset);
                frames += 1;
                continue;
            }
            // Carry fractional frame demand across intervals without building a backlog.
            let n = if adaptive {
                if !(1.0..=150.).contains(&dt) || cooldown > 0 {
                    credit_frames = 0.;
                    1
                } else {
                    credit_frames += (target * dt / 1000. - 1.).clamp(0., 3.);
                    let extra = credit_frames.floor() as usize;
                    credit_frames -= extra as f64;
                    (1 + extra).min(budget_factor)
                }
            } else {
                factor as usize
            };
            let bypass = n == 1;
            cooldown = cooldown.saturating_sub(1);
            if bypass {
                bypassed += 1;
                s.push_idle(gpu, slot, pts)?;
            } else if s.push(gpu, slot, pts)?.interval.is_some() {
                let fraction = if responsive { 0.55 } else { 1.0 };
                let interval = Duration::from_secs_f64(dt.clamp(0., 40.) / 1000.);
                for i in 1..n {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let phase = i as f32 / n as f32;
                    let due = interval.mul_f64(fraction * i as f64 / n as f64);
                    if i > 1 && now.elapsed() > due {
                        continue;
                    }
                    if matches!(s.generate(gpu, phase, 0)?, Generated::Written) {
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
                        let wait = due.saturating_sub(credit + now.elapsed());
                        if !wait.is_zero() {
                            let t = Instant::now();
                            std::thread::sleep(wait);
                            slept += t.elapsed();
                        }
                    }
                }
            }
            present(
                &s.input_texture(slot).clone(),
                Some((s, Shown::Input(slot))),
                &mut motion,
            )?;
        } else {
            present(cap.texture(), None, &mut motion)?;
            cap.submitted(&gpu.queue);
        }
        pacing_ms += slept.as_secs_f64() * 1000.;
        // Only charge actual generated work. A bypass must never extend its own cooldown.
        let cost = now.elapsed().saturating_sub(slept).as_secs_f64() * 1000.;
        max_work_ms = max_work_ms.max(cost);
        log_stutter(cost, frame_max_surface.take(), did_reset);
        if adaptive && generated > before {
            if cost > dt.clamp(8., 50.) {
                budget_factor = ((generated - before) as usize).max(2);
                cooldown = 1;
                stable = 0;
            } else {
                stable += 1;
                if stable >= 15 {
                    budget_factor = (budget_factor + 1).min(4);
                    stable = 0;
                }
            }
        }
        // WGC SystemRelativeTime and QPC share a monotonic time base.
        let mut ticks = 0;
        unsafe {
            QueryPerformanceCounter(&mut ticks)?;
        }
        delay += (ticks as f64 * 1000. / frequency as f64 - pts).max(0.);
        frames += 1;
    }
    Ok(())
}

struct ClipGuard(Option<(RECT, RECT)>);
impl ClipGuard {
    unsafe fn apply(&mut self, source: HWND) -> Result<()> {
        unsafe {
            let mut old = RECT::default();
            GetClipCursor(&mut old)?;
            let mut bounds = RECT::default();
            GetClientRect(source, &mut bounds)?;
            let mut origin = POINT::default();
            windows::Win32::Graphics::Gdi::ClientToScreen(source, &mut origin).ok()?;
            bounds.left = origin.x;
            bounds.top = origin.y;
            bounds.right += origin.x;
            bounds.bottom += origin.y;
            // Respect any narrower restriction already set by the game.
            bounds.left = bounds.left.max(old.left);
            bounds.top = bounds.top.max(old.top);
            bounds.right = bounds.right.min(old.right);
            bounds.bottom = bounds.bottom.min(old.bottom);
            if bounds.left < bounds.right && bounds.top < bounds.bottom && bounds != old {
                ClipCursor(Some(&bounds))?;
                self.0 = Some((old, bounds));
            }
            Ok(())
        }
    }
}
impl Drop for ClipGuard {
    fn drop(&mut self) {
        if let Some((old, applied)) = self.0.take() {
            unsafe {
                let mut current = RECT::default();
                if GetClipCursor(&mut current).is_ok() && current == applied {
                    let _ = ClipCursor(Some(&old));
                }
            }
        }
    }
}
