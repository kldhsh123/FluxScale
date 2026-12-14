use anyhow::{Result, ensure};
use flyhigh_engine::Engine;
use serde_json::Value;
use std::{cell::RefCell, collections::VecDeque, time::Instant};
use windows::{
    Win32::{Foundation::COLORREF, Graphics::Gdi::*},
    core::w,
};

pub struct Overlay {
    texture: wgpu::Texture,
    bind: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
    position: u64,
    opacity: u8,
    color: [u8; 3],
    font: i32,
    last: Instant,
    samples: VecDeque<f32>,
    ready: bool,
}
impl Overlay {
    pub fn new(engine: &Engine, format: wgpu::TextureFormat, opt: &Value) -> Option<RefCell<Self>> {
        let mode = opt["osd"].as_u64().unwrap_or(0);
        if mode == 0 {
            return None;
        }
        let device = &engine.gpu().device;
        let font = opt["font"].as_i64().unwrap_or(18).clamp(12, 36) as i32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Performance overlay"),
            size: wgpu::Extent3d {
                width: font as u32 * 18,
                height: font as u32 * if mode == 1 { 2 } else { 7 },
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("scale.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("overlay"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(
                        &device.create_sampler(&Default::default()),
                    ),
                },
            ],
        });
        Some(RefCell::new(Self {
            texture,
            pipeline,
            bind,
            font,
            position: opt["corner"].as_u64().unwrap_or(0),
            opacity: opt["opacity"]
                .as_u64()
                .unwrap_or(75)
                .min(100)
                .saturating_mul(255)
                .div_euclid(100) as u8,
            color: match opt["color"].as_u64() {
                Some(1) => [90, 255, 186],
                Some(2) => [255, 202, 72],
                _ => [255; 3],
            },
            last: Instant::now(),
            samples: VecDeque::new(),
            ready: false,
        }))
    }
    pub fn draw(&mut self, pass: &mut wgpu::RenderPass<'_>, w: f32, h: f32) {
        let dt = self.last.elapsed().as_secs_f32() * 1000.;
        self.last = Instant::now();
        if dt < 500. {
            self.samples.push_back(dt);
        }
        if self.samples.len() > 240 {
            self.samples.pop_front();
        }
        if !self.ready {
            return;
        }
        let width = (self.texture.width() as f32).min(w);
        let height = (self.texture.height() as f32).min(h);
        pass.set_viewport(
            if self.position % 2 == 0 {
                0.
            } else {
                w - width
            },
            if self.position < 2 { 0. } else { h - height },
            width,
            height,
            0.,
            1.,
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.draw(0..3, 0..1);
    }
    pub fn update(&mut self, engine: &Engine, lines: &[String]) -> Result<()> {
        let (w, h) = (self.texture.width(), self.texture.height());
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        // Rasterize just the small text panel once per metrics interval.
        unsafe {
            let dc = CreateCompatibleDC(None);
            ensure!(!dc.is_invalid(), "CreateCompatibleDC");
            let header = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(
                Some(dc),
                &BITMAPINFO {
                    bmiHeader: header,
                    ..Default::default()
                },
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            ) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e.into());
                }
            };
            let old = SelectObject(dc, bitmap.into());
            let font = CreateFontW(
                -self.font,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let prev = SelectObject(dc, font.into());
            SetTextColor(dc, COLORREF(0xffffff));
            SetBkMode(dc, TRANSPARENT);
            std::ptr::write_bytes(bits.cast::<u8>(), 0, pixels.len());
            for (i, line) in lines
                .iter()
                .take(if self.texture.height() == 2 * self.font as u32 {
                    1
                } else {
                    4
                })
                .enumerate()
            {
                let _ = TextOutW(
                    dc,
                    self.font / 2,
                    self.font / 3 + i as i32 * self.font * 4 / 3,
                    &line.encode_utf16().collect::<Vec<_>>(),
                );
            }
            let _ = GdiFlush();
            std::ptr::copy_nonoverlapping(bits.cast::<u8>(), pixels.as_mut_ptr(), pixels.len());
            SelectObject(dc, prev);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
        }
        for pixel in pixels.chunks_exact_mut(4) {
            let light = pixel[0] as u16;
            for (channel, color) in pixel.iter_mut().zip(self.color) {
                *channel = (light * color as u16 / 255) as u8;
            }
            pixel[3] = self.opacity.max(light as u8);
        }
        if h > self.font as u32 * 2 {
            for (i, ms) in self.samples.iter().rev().enumerate() {
                let x = w as usize - 1 - i * w as usize / 240;
                let y = h as usize - 2 - (ms.min(60.) / 60. * self.font as f32) as usize;
                let offset = (y * w as usize + x) * 4;
                pixels[offset..offset + 3].copy_from_slice(&self.color);
                pixels[offset + 3] = 255;
            }
        }
        engine.gpu().queue.write_texture(
            self.texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            self.texture.size(),
        );
        self.ready = true;
        Ok(())
    }
}
