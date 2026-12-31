//! Frayxel 0.9.1 V2. All backends use the renderer's queue and GPU textures.
mod abi;
mod dx11;
mod dx12;
mod vulkan;
use super::*;

pub(super) fn open_vulkan_engine(opts: &EngineOptions) -> Result<Engine> {
    vulkan::open_engine(opts)
}
#[derive(Clone, Copy, Default)]
pub(crate) struct Options {
    pub performance: bool,
    pub balanced: bool,
    pub dx11: bool,
    pub ai: bool,
    pub wide: bool,
    pub pixel: bool,
}
impl Options {
    pub fn variant(self) -> u32 {
        if self.performance {
            abi::VARIANT_PERFORMANCE
        } else if self.balanced {
            abi::VARIANT_BALANCED
        } else {
            abi::VARIANT_STANDARD
        }
    }
    pub fn validate(self, vk: bool, factor: u32, hdr: bool, adaptive: bool) -> Result<()> {
        ensure!(
            (2..=6).contains(&factor)
                && !(self.dx11 && vk)
                && (self.dx11 || !(self.ai || self.pixel))
                && !(self.balanced && (self.performance || self.ai || self.pixel))
                && (!self.ai
                    || (factor == 2
                        && !self.performance
                        && !self.balanced
                        && !self.wide
                        && !self.pixel
                        && !hdr
                        && !adaptive))
                && !(hdr && self.pixel)
                && !(adaptive && self.pixel),
            "engine.frayxelMode"
        );
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PhasePlan {
    pub times: Vec<f32>,
    pub present_real: bool,
}

#[derive(Default)]
pub(super) struct PhaseScheduler {
    next_ms: f64,
}
impl PhaseScheduler {
    pub fn reset(&mut self) {
        self.next_ms = 0.;
    }
    pub fn plan(&mut self, dt_ms: f64, target_fps: f64, max_outputs: usize) -> PhasePlan {
        let cap = max_outputs.min(abi::MAX_OUTPUTS);
        if cap == 0 || !(1.0..=150.).contains(&dt_ms) || !target_fps.is_finite() || target_fps <= 0.
        {
            self.reset();
            return PhasePlan {
                times: Vec::new(),
                present_real: true,
            };
        }
        let period = 1000. / target_fps;
        if dt_ms <= period * 1.02 {
            self.next_ms = period;
            return PhasePlan {
                times: Vec::new(),
                present_real: true,
            };
        }
        if self.next_ms <= 0. || self.next_ms > period * 1.5 {
            self.next_ms = period;
        }
        let edge = (dt_ms * 0.02).min(period * 0.15);
        while self.next_ms <= edge {
            self.next_ms += period;
        }
        let mut times = Vec::with_capacity(cap);
        let mut prev_t = 0.0_f32;
        let mut present_real = false;
        while self.next_ms < dt_ms - edge {
            if times.len() >= cap {
                // Demand exceeds 6x ceiling: deliver evenly spaced capped phases + real frame.
                times.clear();
                for i in 0..cap {
                    times.push((i + 1) as f32 / (cap + 1) as f32);
                }
                self.next_ms = period;
                return PhasePlan {
                    times,
                    present_real: true,
                };
            }
            let t = (self.next_ms / dt_ms) as f32;
            if t > prev_t + 1e-4 && t < 1.0 - 1e-4 {
                times.push(t);
                prev_t = t;
            }
            self.next_ms += period;
        }
        if self.next_ms <= dt_ms + edge {
            present_real = true;
            self.next_ms += period;
        }
        self.next_ms = (self.next_ms - dt_ms).max(0.);
        if times.is_empty() {
            present_real = true;
        }
        PhasePlan {
            times,
            present_real,
        }
    }
}
enum Backend {
    Dx12(dx12::DxStream),
    Dx11(dx11::Stream11),
    Vk(vulkan::StreamVk),
}
pub(super) struct Frayxel {
    backend: Backend,
    pub input: wgpu::Texture,
    pub outputs: Vec<wgpu::Texture>,
    options: Options,
    hdr: bool,
    adaptive: bool,
    pub ms: [f64; 2],
}
impl Frayxel {
    pub fn new(
        engine: &Engine,
        width: u32,
        height: u32,
        factor: u32,
        hdr: bool,
        adaptive: bool,
        options: Options,
    ) -> Result<Self> {
        let gpu = engine.gpu();
        let vk = gpu.adapter.get_info().backend == wgpu::Backend::Vulkan;
        let alloc_factor = if adaptive {
            abi::MAX_OUTPUTS as u32 + 1
        } else {
            factor
        };
        options.validate(vk, alloc_factor, hdr, adaptive)?;
        ensure!(width >= 32 && height >= 32, "Frayxel size");
        let make_tex = |output: bool, format: wgpu::TextureFormat| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(if hdr { "Frayxel scRGB" } else { "Frayxel SDR" }),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | if output {
                        wgpu::TextureUsages::STORAGE_BINDING
                    } else {
                        wgpu::TextureUsages::empty()
                    },
                view_formats: &[],
            })
        };
        let (in_fmt, out_fmt) = if hdr {
            (
                wgpu::TextureFormat::Rgba16Float,
                wgpu::TextureFormat::Rgba16Float,
            )
        } else {
            (
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureFormat::Rgba8Unorm,
            )
        };
        let mut input = make_tex(false, in_fmt);
        let outputs: Vec<_> = (1..alloc_factor).map(|_| make_tex(true, out_fmt)).collect();
        let fallback_rgba = || make_tex(false, wgpu::TextureFormat::Rgba8Unorm);
        // Make wgpu aware that the output textures are initialized before any
        // native writes. Otherwise its first sample may insert a security clear.
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        for t in &outputs {
            let view = t.create_view(&Default::default());
            let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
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
        }
        gpu.queue.submit([enc.finish()]);

        let mut options = options;
        let backend = if vk {
            Backend::Vk(vulkan::StreamVk::new(
                engine,
                &mut input,
                &outputs,
                hdr,
                adaptive,
                &mut options,
                fallback_rgba,
            )?)
        } else if options.dx11 {
            Backend::Dx11(dx11::Stream11::new(
                engine,
                &mut input,
                &outputs,
                hdr,
                adaptive,
                &mut options,
                fallback_rgba,
            )?)
        } else {
            Backend::Dx12(dx12::DxStream::new(
                engine,
                &mut input,
                &outputs,
                alloc_factor,
                hdr,
                adaptive,
                &mut options,
                fallback_rgba,
            )?)
        };
        Ok(Self {
            backend,
            input,
            outputs,
            options,
            hdr,
            adaptive,
            ms: [0.; 2],
        })
    }
    fn prepare_transitions(
        &self,
        engine: &Engine,
        output_count: usize,
        encode_input: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Texture),
    ) {
        let gpu = engine.gpu();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        encode_input(&mut enc, &self.input);
        // Enter and leave the native list in the exact same tracked state.
        // Only transition outputs actively used by this submission.
        let count = output_count.min(self.outputs.len());
        enc.transition_resources(
            std::iter::empty(),
            std::iter::once(&self.input)
                .chain(&self.outputs[..count])
                .enumerate()
                .map(|(i, texture)| wgpu::TextureTransition {
                    texture,
                    selector: None,
                    state: if !matches!(self.backend, Backend::Vk(_)) {
                        wgpu::TextureUses::COPY_SRC
                    } else if i == 0 {
                        wgpu::TextureUses::RESOURCE
                    } else {
                        wgpu::TextureUses::STORAGE_WRITE_ONLY
                    },
                }),
        );
        gpu.queue.submit([enc.finish()]);
    }
    #[allow(dead_code)]
    pub fn record(&mut self, engine: &Engine, pts: f64, reset: bool) -> Result<u32> {
        self.record_with(engine, pts, reset, |_, _| {})
    }
    pub fn record_with(
        &mut self,
        engine: &Engine,
        pts: f64,
        reset: bool,
        encode_input: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Texture),
    ) -> Result<u32> {
        self.prepare_transitions(engine, self.outputs.len(), encode_input);
        match &mut self.backend {
            Backend::Dx12(d) => {
                let mask = d.record(pts, reset)?;
                self.ms = d.ms;
                Ok(mask)
            }
            Backend::Dx11(d) => d.record(pts, reset, &mut self.ms),
            Backend::Vk(d) => d.record(pts, reset, &mut self.ms),
        }
    }
    pub fn record_phases_with(
        &mut self,
        engine: &Engine,
        pts: f64,
        reset: bool,
        times: &[f32],
        encode_input: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Texture),
    ) -> Result<u32> {
        let count = times.len().min(self.outputs.len()).min(abi::MAX_OUTPUTS);
        self.prepare_transitions(engine, count, encode_input);
        match &mut self.backend {
            Backend::Dx12(d) => {
                let mask = d.record_phases(pts, reset, times)?;
                self.ms = d.ms;
                Ok(mask)
            }
            Backend::Dx11(d) => d.record_phases(pts, reset, times, &mut self.ms),
            Backend::Vk(d) => d.record_phases(pts, reset, times, &mut self.ms),
        }
    }
    pub fn stats(&self) -> serde_json::Value {
        let o = self.options;
        let (api, bytes) = match &self.backend {
            Backend::Dx11(_) => ("dx11", None),
            Backend::Dx12(d) => ("dx12", Some(d.bytes())),
            Backend::Vk(d) => ("vulkan", Some(d.bytes())),
        };
        let model = if o.ai {
            "Frayxel AI"
        } else if o.performance {
            "Frayxel Performance"
        } else if o.balanced {
            "Frayxel Balanced"
        } else {
            "Frayxel Standard"
        };
        json!({"model":model,
            "width":self.input.width(),"height":self.input.height(),"image_bytes":bytes,"engine":"frayxel",
            "api":api,"wide":o.wide,"pixel":o.pixel,"native_hdr":self.hdr,"adaptive":self.adaptive,"factor":self.outputs.len()+1})
    }
}
#[test]
fn validate_modes() {
    let ai = Options {
        ai: true,
        dx11: true,
        ..Default::default()
    };
    assert!(ai.validate(false, 2, false, false).is_ok());
    assert!(ai.validate(false, 2, true, false).is_err());
    assert!(ai.validate(false, 2, false, true).is_err());
    assert!(ai.validate(false, 3, false, false).is_err());
    assert!(ai.validate(true, 2, false, false).is_err());
    assert!(Options { wide: true, ..ai }.validate(false, 2, false, false).is_err());
    assert!(Options { pixel: true, ..ai }.validate(false, 2, false, false).is_err());
    assert!(
        Options {
            performance: true,
            ..ai
        }
        .validate(false, 2, false, false)
        .is_err()
    );
    assert!(Options { dx11: false, ..ai }.validate(false, 2, false, false).is_err());
    assert!(
        Options {
            ai: false,
            wide: true,
            pixel: true,
            ..ai
        }
        .validate(false, 6, false, false)
        .is_ok()
    );
    assert!(
        Options {
            ai: false,
            wide: true,
            pixel: true,
            ..ai
        }
        .validate(false, 4, true, false)
        .is_err()
    );
    assert!(
        Options {
            ai: false,
            wide: true,
            pixel: true,
            ..ai
        }
        .validate(false, 6, false, true)
        .is_err()
    );
    let flow = Options {
        wide: true,
        ..Default::default()
    };
    assert!(flow.validate(false, 5, true, false).is_ok());
    assert!(flow.validate(false, 6, true, true).is_ok());
    assert!(flow.validate(true, 6, true, true).is_ok());
    assert!(flow.validate(false, 7, false, false).is_err());

    let balanced = Options {
        balanced: true,
        wide: true,
        ..Default::default()
    };
    assert_eq!(balanced.variant(), abi::VARIANT_BALANCED);
    assert!(balanced.validate(false, 2, false, false).is_ok());
    assert!(balanced.validate(false, 6, true, true).is_ok());
    assert!(balanced.validate(true, 6, false, true).is_ok());
    assert!(Options { dx11: true, ..balanced }.validate(false, 6, true, true).is_ok());
    assert!(Options { performance: true, ..balanced }.validate(false, 2, false, false).is_err());
    assert!(Options { dx11: true, pixel: true, ..balanced }.validate(false, 2, false, false).is_err());
    assert!(Options { dx11: true, ai: true, ..balanced }.validate(false, 2, false, false).is_err());
}

#[test]
fn adaptive_phase_scheduler_tracks_non_integer_targets() {
    // 40 FPS (25ms) -> 100 FPS (10ms period): exact 10ms cadence across pairs.
    let mut s = PhaseScheduler::default();
    let p1 = s.plan(25., 100., 5);
    assert_eq!(p1.times.len(), 2);
    assert!((p1.times[0] - 0.4).abs() < 1e-4);
    assert!((p1.times[1] - 0.8).abs() < 1e-4);
    assert!(!p1.present_real);
    let p2 = s.plan(25., 100., 5);
    assert_eq!(p2.times.len(), 2);
    assert!((p2.times[0] - 0.2).abs() < 1e-4);
    assert!((p2.times[1] - 0.6).abs() < 1e-4);
    assert!(p2.present_real);

    // 24 FPS (41.667ms) -> 60 FPS (16.667ms period): 2 gen + (2 gen + 1 real) = 5 frames / 83.33ms.
    let mut v = PhaseScheduler::default();
    let a = v.plan(1000. / 24., 60., 5);
    let b = v.plan(1000. / 24., 60., 5);
    assert_eq!((a.times.len(), a.present_real), (2, false));
    assert_eq!((b.times.len(), b.present_real), (2, true));
    let submitted = a.times.len()
        + usize::from(a.present_real)
        + b.times.len()
        + usize::from(b.present_real);
    assert_eq!(submitted, 5);

    // Source already >= target: history-only (0 generated) + real passthrough.
    let mut hi = PhaseScheduler::default();
    let pass = hi.plan(8., 120., 5);
    assert!(pass.times.is_empty() && pass.present_real);

    // Demand exceeding 6x ceiling caps cleanly at 5 evenly spaced phases + real.
    let mut cap = PhaseScheduler::default();
    let capped = cap.plan(100., 240., 5);
    assert_eq!(capped.times.len(), 5);
    assert!(capped.present_real);
    assert!(capped.times.windows(2).all(|w| w[0] < w[1]));
}

#[test]
#[ignore = "requires DX12, D3D11On12, Vulkan and the Frayxel SDKs"]
fn frayxel_phases_and_reset() -> Result<()> {
    for (backend, dx11) in [
        (wgpu::Backends::DX12, false),
        (wgpu::Backends::DX12, true),
        (wgpu::Backends::VULKAN, false),
    ] {
        let engine_opts = EngineOptions {
            backend: Some(backend),
            autotune: false,
            ..Default::default()
        };
        let engine = if backend == wgpu::Backends::VULKAN {
            open_vulkan_engine(&engine_opts)?
        } else {
            Engine::new(&engine_opts)?
        };
        let gpu = engine.gpu();
        let size = wgpu::Extent3d {
            width: 256,
            height: 128,
            depth_or_array_layers: 1,
        };
        let layout = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(1024),
            rows_per_image: None,
        };
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 1024 * 128,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for (performance, balanced, ai) in [
            (false, false, false),
            (false, true, false),
            (true, false, false),
            (false, false, true),
        ] {
            if ai && !dx11 {
                continue;
            }
            eprintln!("{backend:?} dx11={dx11} performance={performance} balanced={balanced} ai={ai}");
            let mut f = Frayxel::new(
                &engine,
                256,
                128,
                if ai { 2 } else { 6 },
                false,
                false,
                Options {
                    performance,
                    balanced,
                    dx11,
                    ai,
                    ..Default::default()
                },
            )?;
            for i in 0..6 {
                // Move a textured rectangle across a dark background.
                let mut data = vec![0u8; 1024 * 128];
                for (n, p) in data.chunks_exact_mut(4).enumerate() {
                    let x = n % 256;
                    let y = n / 256;
                    let left = 48 + i * 8;
                    if (left..left + 64).contains(&x) && (32..96).contains(&y) {
                        let v = 160 + (((x - left) * 17 + y * 31) % 96) as u8;
                        if f.input.format() == wgpu::TextureFormat::Bgra8Unorm {
                            p[2] = v;
                        } else {
                            p[0] = v;
                        }
                    }
                    p[3] = 255;
                }
                gpu.queue
                    .write_texture(f.input.as_image_copy(), &data, layout, size);
                let mask = f.record(&engine, 10. + i as f64 * 32., i == 4)?;
                if i == 0 || i == 4 {
                    assert_eq!(mask, 0);
                    continue;
                }
                assert_eq!(mask, if ai { 1 } else { 31 });
                let mut prev = 0.;
                for output in &f.outputs {
                    let mut enc = gpu.device.create_command_encoder(&Default::default());
                    enc.copy_texture_to_buffer(
                        output.as_image_copy(),
                        wgpu::TexelCopyBufferInfo {
                            buffer: &buf,
                            layout,
                        },
                        size,
                    );
                    gpu.queue.submit([enc.finish()]);
                    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
                    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
                    let (mut sum, mut moment) = (0., 0.);
                    for (n, p) in buf
                        .slice(..)
                        .get_mapped_range()?
                        .chunks_exact(4)
                        .enumerate()
                    {
                        sum += p[0] as f64;
                        moment += (n % 256) as f64 * p[0] as f64;
                    }
                    buf.unmap();
                    let center = moment / sum;
                    assert!(
                        sum > 400000. && center > prev,
                        "performance={performance} frame={i} center={center} previous={prev}"
                    );
                    if ai {
                        let mid = 48. + (i as f64 - 0.5) * 8. + 31.5;
                        assert!(
                            (center - mid).abs() < 3.5,
                            "AI expected midpoint {mid}, got {center}"
                        );
                    }
                    prev = center;
                }
            }
        }
    }
    Ok(())
}
