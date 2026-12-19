use anyhow::{Result, ensure};
use flyhigh_engine::Engine;
use std::cell::RefCell;
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::WindowsAndMessaging::*,
};

pub fn fit_scale(w: f32, h: f32, a: f32, b: f32, ratio: f32) -> f32 {
    let fit = (w / a).min(h / b);
    if ratio == -1. && fit >= 1. {
        fit.floor()
    } else if ratio > 0. {
        fit.min(ratio)
    } else {
        fit
    }
}

pub(crate) fn raw_to_input(
    raw_pos: [f32; 2],
    crop_origin: [f32; 2],
    crop_size: [f32; 2],
    input: [f32; 2],
) -> [f32; 2] {
    std::array::from_fn(|i| (raw_pos[i] - crop_origin[i]) * input[i] / crop_size[i].max(1.))
}

pub(crate) fn map_position(
    p: [f32; 2],
    input: [f32; 2],
    output: [f32; 2],
    ratio: f32,
    guard: bool,
) -> [f32; 2] {
    let k = fit_scale(output[0], output[1], input[0], input[1], ratio);
    let zoom = if guard { 0.97 } else { 1. };
    std::array::from_fn(|i| output[i] * 0.5 + (p[i] - input[i] * 0.5) * k / zoom)
}

pub(crate) const SIDE: u32 = 128;
pub struct Pointer {
    source: HWND,
    input: [f32; 2],
    crop_origin: [f32; 2],
    crop_size: [f32; 2],
    ratio: f32,
    guard: bool,
    scale: f32,
    icon: HCURSOR,
    hotspot: [f32; 2],
    texture: wgpu::Texture,
    transform: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    pub draws: usize,
}
impl Pointer {
    pub fn new(
        e: &Engine,
        format: wgpu::TextureFormat,
        source: HWND,
        input: [f32; 2],
        crop_origin: [f32; 2],
        crop_size: [f32; 2],
        ratio: f32,
        guard: bool,
        scale: f32,
    ) -> RefCell<Self> {
        let device = &e.gpu().device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Cursor"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let transform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Cursor placement"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("scale.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Late cursor"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("pointer_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("overlay"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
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
                    resource: wgpu::BindingResource::Sampler(&device.create_sampler(
                        &wgpu::SamplerDescriptor {
                            mag_filter: wgpu::FilterMode::Linear,
                            min_filter: wgpu::FilterMode::Linear,
                            ..Default::default()
                        },
                    )),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: transform.as_entire_binding(),
                },
            ],
        });
        RefCell::new(Self {
            source,
            input,
            crop_origin,
            crop_size,
            ratio,
            guard,
            scale,
            texture,
            transform,
            pipeline,
            bind,
            icon: HCURSOR::default(),
            hotspot: [0.; 2],
            draws: 0,
        })
    }
    pub fn draw(&mut self, e: &Engine, pass: &mut wgpu::RenderPass<'_>, w: f32, h: f32) {
        let mut c = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        let mut rect = RECT::default();
        unsafe {
            if GetCursorInfo(&mut c).is_err() || c.flags != CURSOR_SHOWING || c.hCursor.is_invalid()
            {
                return;
            }
            if DwmGetWindowAttribute(
                self.source,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
                && GetWindowRect(self.source, &mut rect).is_err()
            {
                return;
            }
            let hit = WindowFromPoint(c.ptScreenPos);
            if hit != self.source && !IsChild(self.source, hit).as_bool() {
                return;
            }
        }
        let raw_pos = [
            (c.ptScreenPos.x - rect.left) as f32 + 0.5,
            (c.ptScreenPos.y - rect.top) as f32 + 0.5,
        ];
        let pos = raw_to_input(raw_pos, self.crop_origin, self.crop_size, self.input);
        if pos[0] < 0. || pos[1] < 0. || pos[0] >= self.input[0] || pos[1] >= self.input[1] {
            return;
        }
        if self.icon != c.hCursor {
            let Ok((bytes, hotspot)) = raster(c.hCursor) else {
                return;
            };
            e.gpu().queue.write_texture(
                self.texture.as_image_copy(),
                &bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIDE * 4),
                    rows_per_image: None,
                },
                self.texture.size(),
            );
            self.icon = c.hCursor;
            self.hotspot = hotspot;
        }
        let [x, y] = map_position(pos, self.input, [w, h], self.ratio, self.guard);
        let side = SIDE as f32 * self.scale;
        let placement = [
            (x - self.hotspot[0] * self.scale) / w,
            (y - self.hotspot[1] * self.scale) / h,
            side / w,
            side / h,
        ];
        let bytes = placement.map(f32::to_ne_bytes);
        e.gpu()
            .queue
            .write_buffer(&self.transform, 0, bytes.as_flattened());
        pass.set_viewport(0., 0., w, h, 0., 1.);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.draw(0..6, 0..1);
        self.draws += 1;
    }
}

// Rendering on two backgrounds also recovers alpha for legacy AND/XOR cursors.
pub(crate) fn raster(cursor: HCURSOR) -> Result<(Vec<u8>, [f32; 2])> {
    unsafe {
        let mut icon = ICONINFO::default();
        GetIconInfo(HICON(cursor.0), &mut icon)?;
        let mut bitmap = BITMAP::default();
        let mono = icon.hbmColor.is_invalid();
        let handle = if mono { icon.hbmMask } else { icon.hbmColor };
        let size = GetObjectW(
            handle.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut bitmap as *mut BITMAP).cast()),
        );
        let _ = DeleteObject(icon.hbmMask.into());
        if !mono {
            let _ = DeleteObject(icon.hbmColor.into());
        }
        ensure!(size > 0, "cursor size");
        let width = bitmap.bmWidth;
        let height = bitmap.bmHeight / if mono { 2 } else { 1 };
        ensure!(width > 0 && height > 0, "cursor size");
        let k = (SIDE as f32 / width.max(height) as f32).min(1.);
        let dc = CreateCompatibleDC(None);
        ensure!(!dc.is_invalid(), "cursor DC");
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIDE as i32,
            biHeight: -(SIDE as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = match CreateDIBSection(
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
            Ok(d) => d,
            Err(err) => {
                let _ = DeleteDC(dc);
                return Err(err.into());
            }
        };
        let old = SelectObject(dc, dib.into());
        let render = |background: u8| -> Result<Vec<u8>> {
            let len = (SIDE * SIDE * 4) as usize;
            std::ptr::write_bytes(bits.cast::<u8>(), background, len);
            DrawIconEx(
                dc,
                0,
                0,
                HICON(cursor.0),
                (width as f32 * k).round() as i32,
                (height as f32 * k).round() as i32,
                0,
                None,
                DI_NORMAL,
            )?;
            let _ = GdiFlush();
            Ok(std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec())
        };
        let black = render(0);
        let white = render(255);
        SelectObject(dc, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        let mut rgba = black?;
        for (p, q) in rgba.chunks_exact_mut(4).zip(white?.chunks_exact(4)) {
            p[3] = 255 - q[0].saturating_sub(p[0]);
        }
        Ok((
            rgba,
            [
                (icon.xHotspot as f32 + 0.5) * k,
                (icon.yHotspot as f32 + 0.5) * k,
            ],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_in_letterboxed_view() {
        let source = [800., 600.];
        let output = [1920., 1080.];
        assert_eq!(
            map_position([0., 0.], source, output, 0., false),
            [240., 0.]
        );
        assert_eq!(
            map_position([400., 300.], source, output, 0., true),
            [960., 540.]
        );
        assert_eq!(
            map_position([0., 0.], source, output, -1., false),
            [560., 240.]
        );
        assert_eq!(
            map_position([600., 300.], source, output, 1.5, false),
            [1260., 540.]
        );
        assert!((map_position([788., 300.], source, output, 0., true)[0] - 1680.).abs() < 0.01);
    }
    #[test]
    fn pointer_with_crop_offset_and_transfer_scale() {
        assert_eq!(
            raw_to_input([100., 132.], [100., 32.], [1600., 900.], [1600., 900.]),
            [0., 100.]
        );
        assert_eq!(
            raw_to_input([900., 482.], [100., 32.], [1600., 900.], [800., 450.]),
            [400., 225.]
        );
    }
}
