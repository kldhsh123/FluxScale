use super::*;
pub(super) fn open(
    engine: &Engine,
    size: (u32, u32),
    target: f64,
    opt: &Config,
    models: &[Model],
    stop: &AtomicBool,
    external_inputs: Option<&[wgpu::Texture]>,
) -> Result<Option<Stream>> {
    let (w, h) = size;
    let (fg, paced) = (opt.fg, opt.fg && opt.pacer);
    let stream = if fg {
        ensure!(!models.is_empty(), "engine.model");
        let mut session = opt.generation.session(w, h, opt.fast);
        if opt.static_hud {
            let mut protection = session.static_protection.unwrap_or_default();
            protection.frames = 4;
            protection.cell = 1;
            protection.anchor = opt.generation.anchor;
            session.static_protection = Some(protection);
        }
        if opt.native_hdr() {
            session.frames = flyhigh_engine::Frames {
                format: flyhigh_engine::FrameFormat::Rgba16Float,
                encoding: flyhigh_engine::Encoding::Linear,
                ..Default::default()
            };
            session.repair = session.repair.min(1);
        }
        if opt.generation.needs_warmup() {
            session.factor = opt.factor as u32;
            if opt.adaptive || paced {
                session.source_fps = target / opt.factor as f64;
            }
        }
        let mut stream = Stream::open_ladder(
            engine,
            models,
            &session,
            &StreamOptions {
                inputs: if external_inputs.is_some() {
                    0
                } else if paced {
                    crate::pacing::INPUTS as u32
                } else {
                    2
                },
                scene_cut: opt.generation.scene.then(Default::default),
                // FlyHigh's animation cadence treats the first move after a hold as a cut.
                // Desktop capture needs a longer still run; the host gates it in Scheduler.
                held_frames: None,
                // Keep generation in slot 0. A distinct destination avoids FlyHigh's
                // scratch-texture copy when compensating a generated frame.
                outputs: if paced {
                    crate::pacing::OUTPUTS as u32
                } else if opt.warp {
                    2
                } else {
                    1
                },
                ..Default::default()
            },
        )?;
        // Warm up on owned slots before importing the capture ring. Shared textures
        // cannot be sampled until capture hands their slot to the renderer.
        if opt.generation.needs_warmup() {
            use flyhigh_engine::stream::Progress;
            let gpu = engine.gpu();
            stream.warm_up_begin(gpu)?;
            loop {
                if stop.load(Ordering::Acquire) {
                    return Ok(None);
                }
                if let Some(reason) = engine.lost() {
                    anyhow::bail!("engine.lost {reason}");
                }
                match stream.warm_up_step(gpu)? {
                    Progress::Done => break,
                    Progress::Waiting => std::thread::sleep(Duration::from_millis(1)),
                    Progress::Working => std::thread::yield_now(),
                }
            }
            if external_inputs.is_some() {
                for slot in 0..stream.inputs() {
                    stream.remove_input(gpu, slot)?;
                }
            }
        }
        if let Some(inputs) = external_inputs {
            for (slot, tex) in inputs.iter().enumerate() {
                ensure!(
                    stream.add_input_texture(tex.clone())? == slot,
                    "engine.streamInit"
                );
            }
        }
        if session.protection_mask {
            stream.write_mask(engine.gpu(), &opt.generation.mask(w, h))?;
        }
        Some(stream)
    } else {
        None
    };
    Ok(stream)
}
pub(super) fn motion(
    stream: &mut Option<Stream>,
    gpu: &flyhigh_engine::Gpu,
    window: &Window,
    source: HWND,
    frequency: i64,
    size: (u32, u32),
    opt: &Config,
) -> Result<Option<crate::motion::Motion>> {
    let (w, h) = size;
    let motion = if let Some(s) = stream.as_mut().filter(|_| opt.warp) {
        let mut opts = *s.warp_options();
        opts.hfov_deg = opt.fov;
        opts.middles = opt.generation.render.unwrap_or(opt.fast) && opt.generation.middles;
        // Perspective magnifies the centre displacement near the corners.
        let radius =
            (opts.hfov_deg.to_radians() * 0.5).tan() * (1.0 + (h as f64 / w as f64).powi(2)).sqrt();
        let margin = 0.015 * w.min(h) as f64;
        opts.calib.max_shift_px =
            (margin - 3.).max(0.) * 0.85 * opt.warp_strength / (1. + radius * radius);
        opts.calib.off_r = 0.82;
        s.set_warp_options(gpu, opts)?;
        Some(crate::motion::Motion::new(window.0, source, frequency)?)
    } else {
        None
    };
    Ok(motion)
}
