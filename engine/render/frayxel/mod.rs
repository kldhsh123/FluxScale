//! Frayxel 0.7.4 V2. All backends use the renderer's queue and GPU textures.
mod abi;
mod dx11;
mod dx12;
mod vulkan;
use super::*;
#[derive(Clone, Copy, Default)]
pub(crate) struct Options {
    pub performance: bool,
    pub dx11: bool,
    pub ai: bool,
    pub wide: bool,
    pub pixel: bool,
}
impl Options {
    pub fn validate(self, vk: bool, factor: u32, hdr: bool) -> Result<()> {
        ensure!(
            (2..=6).contains(&factor)
                && !(self.dx11 && vk)
                && (self.dx11 || !(self.ai || self.pixel))
                && (!self.ai || (factor == 2 && !self.performance && !self.wide && !self.pixel && !hdr))
                && !(hdr && self.pixel),
            "engine.frayxelMode"
        );
        Ok(())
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
    pub ms: [f64; 2],
}
impl Frayxel {
    pub fn new(
        engine: &Engine,
        width: u32,
        height: u32,
        factor: u32,
        hdr: bool,
        options: Options,
    ) -> Result<Self> {
        let gpu = engine.gpu();
        let vk = gpu.adapter.get_info().backend == wgpu::Backend::Vulkan;
        options.validate(vk, factor, hdr)?;
        ensure!(width >= 32 && height >= 32, "Frayxel size");
        let texture = |output: bool| {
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
                format: if hdr {
                    wgpu::TextureFormat::Rgba16Float
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                },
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
        let input = texture(false);
        let outputs: Vec<_> = (1..factor).map(|_| texture(true)).collect();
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

        let backend = if vk {
            Backend::Vk(vulkan::StreamVk::new(engine, &input, &outputs, hdr, options)?)
        } else if options.dx11 {
            Backend::Dx11(dx11::Stream11::new(engine, &input, &outputs, hdr, options)?)
        } else {
            Backend::Dx12(dx12::DxStream::new(
                engine,
                &input,
                &outputs,
                factor,
                hdr,
                options,
            )?)
        };
        Ok(Self {
            backend,
            input,
            outputs,
            options,
            hdr,
            ms: [0.; 2],
        })
    }
    pub fn record(&mut self, engine: &Engine, pts: f64, reset: bool) -> Result<u32> {
        let gpu = engine.gpu();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        // Enter and leave the native list in the exact same tracked state.
        enc.transition_resources(
            std::iter::empty(),
            std::iter::once(&self.input)
                .chain(&self.outputs)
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
    pub fn stats(&self) -> serde_json::Value {
        let o = self.options;
        let (api, bytes) = match &self.backend {
            Backend::Dx11(_) => ("dx11", None),
            Backend::Dx12(d) => ("dx12", Some(d.bytes())),
            Backend::Vk(d) => ("vulkan", Some(d.bytes())),
        };
        json!({"model":if o.ai{"Frayxel AI"}else if o.performance{"Frayxel Performance"}else{"Frayxel Standard"},
            "width":self.input.width(),"height":self.input.height(),"image_bytes":bytes,"engine":"frayxel",
            "api":api,"wide":o.wide,"pixel":o.pixel,"native_hdr":self.hdr,"factor":self.outputs.len()+1})
    }
}
#[test]
fn validate_modes() {
    let ai = Options {
        ai: true,
        dx11: true,
        ..Default::default()
    };
    assert!(ai.validate(false, 2, false).is_ok());
    assert!(ai.validate(false, 2, true).is_err());
    assert!(ai.validate(false, 3, false).is_err());
    assert!(ai.validate(true, 2, false).is_err());
    assert!(Options { wide: true, ..ai }.validate(false, 2, false).is_err());
    assert!(Options { pixel: true, ..ai }.validate(false, 2, false).is_err());
    assert!(
        Options {
            performance: true,
            ..ai
        }
        .validate(false, 2, false)
        .is_err()
    );
    assert!(Options { dx11: false, ..ai }.validate(false, 2, false).is_err());
    assert!(
        Options {
            ai: false,
            wide: true,
            pixel: true,
            ..ai
        }
        .validate(false, 6, false)
        .is_ok()
    );
    assert!(
        Options {
            ai: false,
            wide: true,
            pixel: true,
            ..ai
        }
        .validate(false, 4, true)
        .is_err()
    );
    let flow = Options {
        wide: true,
        ..Default::default()
    };
    assert!(flow.validate(false, 5, true).is_ok());
    assert!(flow.validate(false, 6, true).is_ok());
    assert!(flow.validate(true, 6, true).is_ok());
    assert!(flow.validate(false, 7, false).is_err());
}

#[test]
#[ignore = "requires DX12, D3D11On12, Vulkan and the Frayxel SDKs"]
fn frayxel_phases_and_reset() -> Result<()> {
    for (backend, dx11) in [
        (wgpu::Backends::DX12, false),
        (wgpu::Backends::DX12, true),
        (wgpu::Backends::VULKAN, false),
    ] {
        let engine = Engine::new(&EngineOptions {
            backend: Some(backend),
            vulkan_unformatted_writes: backend == wgpu::Backends::VULKAN,
            autotune: false,
            ..Default::default()
        })?;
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
        for (performance, ai) in [(false, false), (true, false), (false, true)] {
            if ai && !dx11 {
                continue;
            }
            eprintln!("{backend:?} dx11={dx11} performance={performance} ai={ai}");
            let mut f = Frayxel::new(
                &engine,
                256,
                128,
                if ai { 2 } else { 6 },
                false,
                Options {
                    performance,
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
                        p[0] = 160 + (((x - left) * 17 + y * 31) % 96) as u8;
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
