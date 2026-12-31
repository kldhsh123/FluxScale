use super::*;
pub(super) struct Blit {
    is_copy: bool,
    coeff: Option<wgpu::Buffer>,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    bindings: std::cell::RefCell<std::collections::HashMap<wgpu::Texture, wgpu::BindGroup>>,
}
impl Blit {
    pub(super) fn forget_sources(&self) {
        self.bindings.borrow_mut().clear();
    }

    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sharp: bool,
        nearest: bool,
        guard: bool,
        filter: i64,
        strength: f64,
    ) -> Self {
        let code = match filter {
            4 | 6 => concat!(
                include_str!("../scale.wgsl"),
                "\n",
                include_str!("../fsr.wgsl")
            ),
            5 => concat!(
                include_str!("../scale.wgsl"),
                "\n",
                include_str!("../nis.wgsl")
            ),
            _ => include_str!("../scale.wgsl"),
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
                entry_point: Some(if filter == 9 {
                    "bicubic"
                } else if filter == 7 {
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
        let is_copy = !sharp && !guard && !matches!(filter, 3..=9);
        Self {
            is_copy,
            coeff,
            pipeline,
            sampler,
            bindings: Default::default(),
        }
    }
    pub(super) fn encode(
        &self,
        enc: &mut wgpu::CommandEncoder,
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
        let (w, h) = (dst.width() as f32, dst.height() as f32);
        let (a, b) = (src.width() as f32, src.height() as f32);
        let k = crate::cursor::fit_scale(w, h, a, b, ratio);
        let vw = (a * k).min(w);
        let vh = (b * k).min(h);
        let vx = ((w - a * k) * 0.5).max(0.);
        let vy = ((h - b * k) * 0.5).max(0.);
        let load = if vx == 0. && vy == 0. && vw >= w && vh >= h {
            wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() })
        } else {
            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
        };
        let view = dst.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_viewport(vx, vy, vw, vh, 0., 1.);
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
    pub(super) fn copy_or_encode(
        &self,
        enc: &mut wgpu::CommandEncoder,
        engine: &Engine,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
    ) {
        if self.is_copy
            && src.format() == dst.format()
            && src.size() == dst.size()
            && src.usage().contains(wgpu::TextureUsages::COPY_SRC)
            && dst.usage().contains(wgpu::TextureUsages::COPY_DST)
        {
            enc.copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), src.size());
        } else {
            self.encode(enc, engine, src, dst, 1., None, None);
        }
    }
    pub(super) fn copy_or_draw(
        &self,
        engine: &Engine,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
    ) {
        let gpu = engine.gpu();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        self.copy_or_encode(&mut enc, engine, src, dst);
        gpu.queue.submit([enc.finish()]);
    }
}
