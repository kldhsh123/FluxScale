use super::*;
type Pass = (wgpu::Texture, Blit);
pub(super) struct Scaling {
    pub convert: Blit,
    pub output_scale: f32,
    scale: Blit,
    ratio: f32,
    fsr: Option<Pass>,
    hdr_input: Option<Pass>,
    hdr_output: Option<Pass>,
}
impl Scaling {
    pub(super) fn release_stream(&self) {
        self.scale.forget_sources();
        if let Some((_, blit)) = &self.hdr_input {
            blit.forget_sources();
        }
    }
    pub(super) fn new(
        engine: &Engine,
        config: &wgpu::SurfaceConfiguration,
        w: u32,
        h: u32,
        opt: &Config,
    ) -> Self {
        let gpu = engine.gpu();
        let (fg, hdr, sharp) = (opt.fg, opt.hdr, opt.sharp);
        let native = opt.native_hdr();
        let convert = Blit::new(
            &gpu.device,
            if native {
                wgpu::TextureFormat::Rgba16Float
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            false,
            false,
            false,
            if hdr && !native { 7 } else { 0 },
            0.,
        );
        let filter = if opt.filter == 6 { 9 } else { opt.filter };
        let strength = opt.strength;
        let ratio = opt.ratio;
        let scale = Blit::new(
            &gpu.device,
            config.format,
            sharp,
            opt.nearest,
            fg && opt.warp,
            filter,
            strength,
        );
        let output_scale = crate::cursor::fit_scale(
            config.width as f32,
            config.height as f32,
            w as f32,
            h as f32,
            ratio,
        );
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
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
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
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let (need_hdr_in, need_hdr_out) = hdr_passes(hdr, fg, native, filter, sharp);
        let hdr_output = need_hdr_out.then(|| {
            (
                intermediate(config.width, config.height),
                Blit::new(&gpu.device, config.format, false, false, false, 8, 0.),
            )
        });
        // Nonlinear spatial filters operate on bounded colors, so pack/unpack linear FP16
        // around them. Pure linear/nearest copy can sample and write linear FP16 in one pass.
        let hdr_input = need_hdr_in.then(|| {
            (
                intermediate(w, h),
                Blit::new(&gpu.device, config.format, false, false, false, 7, 0.),
            )
        });
        Self {
            convert,
            output_scale,
            scale,
            ratio,
            fsr,
            hdr_input,
            hdr_output,
        }
    }
    pub(super) fn draw(
        &self,
        engine: &Engine,
        source: &wgpu::Texture,
        dst_out: &wgpu::Texture,
        pointer: &Option<std::cell::RefCell<crate::cursor::Pointer>>,
        osd: Option<&std::cell::RefCell<crate::osd::Overlay>>,
    ) {
        let Self {
            scale,
            fsr,
            hdr_input,
            hdr_output,
            ratio,
            ..
        } = self;
        let gpu = engine.gpu();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        let pointer_layer = pointer.as_ref().filter(|_| hdr_output.is_none());
        let source = if let Some((tmp, pack)) = hdr_input {
            pack.encode(&mut enc, engine, source, tmp, 1., None, None);
            tmp
        } else {
            source
        };
        let (dst, layer) = if let Some((tmp, _)) = hdr_output {
            (tmp, None)
        } else {
            (dst_out, osd)
        };
        if let Some((tmp, rcas)) = fsr {
            scale.encode(&mut enc, engine, source, tmp, 0., None, None);
            rcas.encode(&mut enc, engine, tmp, dst, 1., pointer_layer, layer);
        } else {
            scale.encode(&mut enc, engine, source, dst, *ratio, pointer_layer, layer);
        }
        if let Some((tmp, unpack)) = hdr_output {
            unpack.encode(&mut enc, engine, tmp, dst_out, 1., pointer.as_ref(), osd);
        }
        gpu.queue.submit([enc.finish()]);
    }
}

fn hdr_passes(hdr: bool, fg: bool, native: bool, filter: i64, sharp: bool) -> (bool, bool) {
    if !hdr {
        return (false, false);
    }
    let linear_source = !fg || native;
    if !linear_source {
        return (false, true);
    }
    let nonlinear_filter = matches!(filter, 3 | 4 | 5 | 6 | 9) || sharp;
    (nonlinear_filter, nonlinear_filter)
}

#[test]
fn hdr_single_pass_for_linear_and_nearest_copy() {
    // SDR never uses HDR pack/unpack.
    assert_eq!(hdr_passes(false, true, false, 4, true), (false, false));
    // 8-bit HDR interpolation packs in convert(), so Scaling only needs unpack_hdr.
    assert_eq!(hdr_passes(true, true, false, 0, false), (false, true));
    assert_eq!(hdr_passes(true, true, false, 4, false), (false, true));
    // Native HDR or upscale-only with linear/nearest copy runs in a single linear FP16 pass.
    assert_eq!(hdr_passes(true, false, false, 0, false), (false, false));
    assert_eq!(hdr_passes(true, true, true, 1, false), (false, false));
    assert_eq!(hdr_passes(true, true, true, 2, false), (false, false));
    // Nonlinear filters and edge-adaptive sharpening still compand around the filter pass.
    assert_eq!(hdr_passes(true, true, true, 0, true), (true, true));
    for filter in [3, 4, 5, 6, 9] {
        assert_eq!(hdr_passes(true, true, true, filter, false), (true, true));
    }
}
