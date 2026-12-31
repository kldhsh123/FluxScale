//! Practical-RIFE v4.22-lite (MIT) pure-wgpu compute inference for video frame interpolation.
mod shaders;

use super::*;
use std::collections::HashMap;
use std::num::NonZeroU64;

const DEFAULT_MODEL_DIR: &str = "rife-v4.22-lite";
const DUPLICATE_MAD_THRESHOLD: f32 = 0.0006;
const SCENE_CUT_MAD_THRESHOLD: f32 = 0.28;
const MAX_UNIFORM_SLOTS: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Variant {
    V422Lite,
    V426,
}

impl Variant {
    pub fn parse(name: Option<&str>) -> Self {
        match name {
            Some("rife-v4.26") => Self::V426,
            _ => Self::V422Lite,
        }
    }
    pub fn dir_name(self) -> &'static str {
        match self {
            Self::V422Lite => DEFAULT_MODEL_DIR,
            Self::V426 => "rife-v4.26",
        }
    }
    pub fn display_name(self) -> &'static str {
        match self {
            Self::V422Lite => "RIFE v4.22-lite",
            Self::V426 => "RIFE v4.26",
        }
    }
    pub fn align(self) -> u32 {
        match self {
            Self::V422Lite => 32,
            Self::V426 => 64,
        }
    }
}

#[derive(Clone, Copy)]
struct LayerMeta {
    w_off_u32: u32,
    b_off_u32: u32,
}

struct Bundle {
    weights: Vec<u8>,
    encode_cnn: [LayerMeta; 4],
    blocks: Vec<BlockLayers>,
}

#[derive(Clone, Copy)]
struct BlockLayers {
    channels: u32,
    scale: u32,
    conv0: [LayerMeta; 2],
    res: [LayerMeta; 8],
    lastconv: LayerMeta,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PushOutcome {
    First,
    Duplicate,
    SceneCut,
    Pair,
}

#[derive(Clone, Copy, Default)]
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
}

impl Params {
    fn to_bytes(self) -> [u8; 48] {
        let mut out = [0u8; 48];
        let words = [
            self.in_w,
            self.in_h,
            self.out_w,
            self.out_h,
            self.in_g4,
            self.out_g4,
            self.w_off,
            self.b_off,
            self.flags,
            self.scale.to_bits(),
            self.timestep.to_bits(),
            self.pad0,
        ];
        for (i, w) in words.into_iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        out
    }
}

struct UniformRing {
    buf: wgpu::Buffer,
    align: u32,
    cpu: Vec<u8>,
    count: usize,
}

impl UniformRing {
    fn new(device: &wgpu::Device) -> Self {
        let align = device.limits().min_uniform_buffer_offset_alignment.max(64);
        let total = align as usize * MAX_UNIFORM_SLOTS;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("RIFE uniforms"),
            size: total as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buf,
            align,
            cpu: vec![0u8; total],
            count: 0,
        }
    }

    fn reset(&mut self) {
        self.count = 0;
    }

    fn push(&mut self, p: Params) -> u32 {
        assert!(self.count < MAX_UNIFORM_SLOTS, "RIFE uniform ring overflow");
        let offset = self.count * self.align as usize;
        self.cpu[offset..offset + 48].copy_from_slice(&p.to_bytes());
        self.count += 1;
        offset as u32
    }

    fn flush(&self, queue: &wgpu::Queue) {
        if self.count > 0 {
            let bytes = self.count * self.align as usize;
            queue.write_buffer(&self.buf, 0, &self.cpu[..bytes]);
        }
    }
}

fn load_bundle_from(dir: &std::path::Path, expected_model: &str) -> Result<Bundle> {
    let manifest_bytes = std::fs::read(dir.join("manifest.json"))
        .with_context(|| format!("read {}/manifest.json", dir.display()))?;
    let weights = std::fs::read(dir.join("weights.bin"))
        .with_context(|| format!("read {}/weights.bin", dir.display()))?;
    ensure!(weights.len() % 4 == 0 && !weights.is_empty(), "invalid RIFE weights.bin");

    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes)?;
    ensure!(
        manifest["format"].as_u64() == Some(1) && manifest["model"].as_str() == Some(expected_model),
        "unexpected RIFE manifest"
    );
    let layers_obj = manifest["layers"].as_object().context("missing layers")?;
    let mut map = HashMap::with_capacity(layers_obj.len());
    for (name, v) in layers_obj {
        let w_off = v["w_offset"].as_u64().context("w_offset")? as usize;
        let w_len = v["w_bytes"].as_u64().context("w_bytes")? as usize;
        let b_off = v["b_offset"].as_u64().context("b_offset")? as usize;
        let b_len = v["b_bytes"].as_u64().context("b_bytes")? as usize;
        ensure!(
            w_off % 4 == 0
                && b_off % 4 == 0
                && w_off + w_len <= weights.len()
                && b_off + b_len <= weights.len(),
            "RIFE layer {name} out of bounds"
        );
        map.insert(
            name.as_str(),
            LayerMeta {
                w_off_u32: (w_off / 4) as u32,
                b_off_u32: (b_off / 4) as u32,
            },
        );
    }
    let get = |k: &str| -> Result<LayerMeta> {
        map.get(k)
            .copied()
            .with_context(|| format!("missing RIFE layer {k}"))
    };
    let encode_cnn = [
        get("encode.cnn0")?,
        get("encode.cnn1")?,
        get("encode.cnn2")?,
        get("encode.cnn3")?,
    ];
    let specs: Vec<(u32, u32)> = if let Some(arr) = manifest["blocks"].as_array() {
        arr.iter()
            .map(|entry| {
                Ok((
                    entry["channels"].as_u64().context("block channels")? as u32,
                    entry["scale"].as_u64().context("block scale")? as u32,
                ))
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        vec![(192, 8), (128, 4), (64, 2), (32, 1)]
    };
    ensure!(!specs.is_empty() && specs.len() <= 5, "unsupported RIFE block count");
    let mut blocks = Vec::with_capacity(specs.len());
    for (b, &(channels, scale)) in specs.iter().enumerate() {
        ensure!(
            channels >= 16 && channels % 8 == 0 && scale.is_power_of_two(),
            "invalid RIFE block {b} spec"
        );
        blocks.push(BlockLayers {
            channels,
            scale,
            conv0: [
                get(&format!("block{b}.conv0.0"))?,
                get(&format!("block{b}.conv0.1"))?,
            ],
            res: [
                get(&format!("block{b}.res.0"))?,
                get(&format!("block{b}.res.1"))?,
                get(&format!("block{b}.res.2"))?,
                get(&format!("block{b}.res.3"))?,
                get(&format!("block{b}.res.4"))?,
                get(&format!("block{b}.res.5"))?,
                get(&format!("block{b}.res.6"))?,
                get(&format!("block{b}.res.7"))?,
            ],
            lastconv: get(&format!("block{b}.lastconv"))?,
        });
    }
    Ok(Bundle {
        weights,
        encode_cnn,
        blocks,
    })
}

pub(crate) fn resolve_internal(w: u32, h: u32, internal: u64, fast: bool, align: u32) -> (u32, u32) {
    let align_dim = |x: u32| ((x + align / 2) / align * align).max(align.max(64));
    let target_h = match internal {
        128 | 192 | 240 | 288 | 360 | 480 | 600 | 800 => (internal as u32).min(h),
        1 => {
            if w.max(h) > 1920 {
                (h as f64 * 1920. / w.max(h) as f64).round() as u32
            } else {
                h
            }
        }
        _ => {
            if fast {
                h.min(544)
            } else {
                h.min(736)
            }
        }
    };
    let scale = (target_h as f64 / h.max(1) as f64).clamp(0.05, 1.0);
    let wi = align_dim((w as f64 * scale).round() as u32);
    let hi = align_dim((h as f64 * scale).round() as u32);
    (wi, hi)
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: NonZeroU64::new(48),
        },
        count: None,
    }
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn make_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    entry: &str,
) -> wgpu::ComputePipeline {
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&pl),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

pub(super) struct Rife {
    variant: Variant,
    out_w: u32,
    out_h: u32,
    wi: u32,
    hi: u32,
    memory_mib: u32,
    encode_cnn: [LayerMeta; 4],
    blocks: Vec<BlockLayers>,

    pipe_tex: wgpu::ComputePipeline,
    pipe_diff: wgpu::ComputePipeline,
    pipe_conv_s1: wgpu::ComputePipeline,
    pipe_conv_s2: wgpu::ComputePipeline,
    pipe_deconv_s2: wgpu::ComputePipeline,
    pipe_deconv_ps2: wgpu::ComputePipeline,
    pipe_pack0: wgpu::ComputePipeline,
    pipe_packn: wgpu::ComputePipeline,
    pipe_unpack: wgpu::ComputePipeline,
    pipe_final: wgpu::ComputePipeline,

    uniforms: UniformRing,
    diff_gpu: wgpu::Buffer,
    diff_stage: wgpu::Buffer,

    // Pre-built bind groups (zero per-frame allocations)
    bg_tex: [wgpu::BindGroup; 2],
    bg_diff: [wgpu::BindGroup; 2], // [0] = (0,1), [1] = (1,0)
    bg_head_0: [wgpu::BindGroup; 2], // img_buf[slot] -> head_tmp_a
    bg_head_1: wgpu::BindGroup,      // head_tmp_a -> head_tmp_b
    bg_head_2: wgpu::BindGroup,      // head_tmp_b -> head_tmp_a
    bg_head_3: [wgpu::BindGroup; 2], // head_tmp_a -> feat_buf[slot]
    bg_pack: [wgpu::BindGroup; 2],   // [0] = (prev=0, cur=1), [1] = (prev=1, cur=0)
    bg_blk_to_a: wgpu::BindGroup,    // blk_in -> conv_a
    bg_a_to_b: wgpu::BindGroup,      // conv_a -> conv_b
    bg_b_to_a: wgpu::BindGroup,      // conv_b -> conv_a
    bg_b_to_tmp: wgpu::BindGroup,    // conv_b -> tmp_out
    bg_unpack: wgpu::BindGroup,      // tmp_out -> (flow, mask_feat)
    bg_final: [Vec<wgpu::BindGroup>; 2], // [dir][out_idx]

    pub inputs: [wgpu::Texture; 2],
    pub outputs: Vec<wgpu::Texture>,
    cur: usize,
    has_prev: bool,
    pub duplicates: usize,
    pub ms: [f64; 2],
}

impl Rife {
    pub fn new(
        engine: &Engine,
        variant: Variant,
        out_w: u32,
        out_h: u32,
        max_outputs: usize,
        internal: u64,
        fast: bool,
    ) -> Result<Self> {
        ensure!(out_w >= 64 && out_h >= 64, "RIFE size");
        let root = std::env::current_exe()?.with_file_name("models");
        let bundle = load_bundle_from(&root.join(variant.dir_name()), variant.dir_name())
            .inspect_err(|e| eprintln!("{} load: {e:#}", variant.display_name()))
            .context("engine.rifeModel")?;
        let (wi, hi) = resolve_internal(out_w, out_h, internal, fast, variant.align());
        let gpu = engine.gpu();
        let dev = &gpu.device;

        let make_tex = |storage: bool| {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some("RIFE SDR"),
                size: wgpu::Extent3d {
                    width: out_w,
                    height: out_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: if storage {
                    wgpu::TextureFormat::Rgba8Unorm
                } else {
                    wgpu::TextureFormat::Bgra8Unorm
                },
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC
                    | if storage {
                        wgpu::TextureUsages::STORAGE_BINDING
                    } else {
                        wgpu::TextureUsages::empty()
                    },
                view_formats: &[],
            })
        };
        let inputs = [make_tex(false), make_tex(false)];
        let outputs: Vec<_> = (0..max_outputs.max(1)).map(|_| make_tex(true)).collect();
        let in_views = [
            inputs[0].create_view(&Default::default()),
            inputs[1].create_view(&Default::default()),
        ];
        let out_views: Vec<_> = outputs
            .iter()
            .map(|t| t.create_view(&Default::default()))
            .collect();

        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("RIFE linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let mut total_bytes: u64 = bundle.weights.len() as u64
            + (2 + outputs.len()) as u64 * out_w as u64 * out_h as u64 * 4;
        let weights_buf = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("RIFE weights"),
            size: bundle.weights.len() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&weights_buf, 0, &bundle.weights);

        let mut make_buf = |label: &str, vec2_count: usize| -> wgpu::Buffer {
            let bytes = (vec2_count.max(1) * 8) as u64;
            total_bytes += bytes;
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        };
        let px = (wi as usize) * (hi as usize);
        let conv_cap = bundle
            .blocks
            .iter()
            .map(|blk| {
                let bw = (wi / blk.scale) as usize;
                let bh = (hi / blk.scale) as usize;
                let s1 = (bw / 2) * (bh / 2) * (blk.channels as usize / 8);
                let s2 = (bw / 4) * (bh / 4) * (blk.channels as usize / 4);
                s1.max(s2)
            })
            .max()
            .unwrap_or(px)
            .max(px);
        let img_buf = [make_buf("RIFE img0", px), make_buf("RIFE img1", px)];
        let feat_buf = [make_buf("RIFE f0", px), make_buf("RIFE f1", px)];
        let head_tmp_a = make_buf("RIFE head A", px);
        let head_tmp_b = make_buf("RIFE head B", px);
        let blk_in = make_buf("RIFE blk_in", px * 7);
        let conv_a = make_buf("RIFE conv A", conv_cap);
        let conv_b = make_buf("RIFE conv B", conv_cap);
        let tmp_out = make_buf("RIFE tmp_out", px * 4);
        let flow = make_buf("RIFE flow", px);
        let mask_feat = make_buf("RIFE mask_feat", px * 3);

        let diff_gpu = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("RIFE diff gpu"),
            size: 4,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let diff_stage = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("RIFE diff stage"),
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let uniforms = UniformRing::new(dev);

        let ub_binding = || wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &uniforms.buf,
            offset: 0,
            size: NonZeroU64::new(48),
        });

        // Layouts & pipelines
        let bgl_tex = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("RIFE tex bgl"),
            entries: &[
                uniform_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage_entry(3, false),
            ],
        });
        let bgl_diff = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("RIFE diff bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, true),
                storage_entry(3, false),
            ],
        });
        let bgl_conv = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("RIFE conv bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, true),
                storage_entry(3, false),
            ],
        });
        let bgl_pack = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("RIFE pack bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, true),
                storage_entry(3, true),
                storage_entry(4, true),
                storage_entry(5, true),
                storage_entry(6, true),
                storage_entry(7, false),
            ],
        });
        let bgl_unpack = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("RIFE unpack bgl"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, false),
                storage_entry(3, false),
            ],
        });
        let bgl_final = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("RIFE final bgl"),
            entries: &[
                uniform_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                storage_entry(4, true),
                storage_entry(5, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let sm = |label: &str, src: &str| {
            dev.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            })
        };
        let m_tex = sm("RIFE tex", shaders::TEX_SHADER);
        let m_diff = sm("RIFE diff", shaders::DIFF_SHADER);
        let m_conv = sm("RIFE conv", shaders::CONV_SHADER);
        let m_pack = sm("RIFE pack", shaders::PACK_SHADER);
        let m_unpack = sm("RIFE unpack", shaders::UNPACK_SHADER);
        let m_final = sm("RIFE final", shaders::FINAL_SHADER);

        let pipe_tex = make_pipeline(dev, "RIFE tex", &bgl_tex, &m_tex, "tex_to_tensor");
        let pipe_diff = make_pipeline(dev, "RIFE diff", &bgl_diff, &m_diff, "frame_diff");
        let pipe_conv_s1 = make_pipeline(dev, "RIFE conv_s1", &bgl_conv, &m_conv, "conv3x3_s1");
        let pipe_conv_s2 = make_pipeline(dev, "RIFE conv_s2", &bgl_conv, &m_conv, "conv3x3_s2");
        let pipe_deconv_s2 = make_pipeline(dev, "RIFE deconv_s2", &bgl_conv, &m_conv, "deconv4x4_s2");
        let pipe_deconv_ps2 = make_pipeline(dev, "RIFE deconv_ps2", &bgl_conv, &m_conv, "deconv4x4_ps2");
        let pipe_pack0 = make_pipeline(dev, "RIFE pack0", &bgl_pack, &m_pack, "pack_block0_in");
        let pipe_packn = make_pipeline(dev, "RIFE packn", &bgl_pack, &m_pack, "pack_blockn_in");
        let pipe_unpack = make_pipeline(dev, "RIFE unpack", &bgl_unpack, &m_unpack, "unpack_block_out");
        let pipe_final = make_pipeline(dev, "RIFE final", &bgl_final, &m_final, "render_final");

        let make_conv_bg = |src: &wgpu::Buffer, dst: &wgpu::Buffer| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("RIFE conv bg"),
                layout: &bgl_conv,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: weights_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: src.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: dst.as_entire_binding() },
                ],
            })
        };

        let make_tex_bg = |slot: usize| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("RIFE tex bg"),
                layout: &bgl_tex,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&in_views[slot]) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: img_buf[slot].as_entire_binding() },
                ],
            })
        };
        let make_diff_bg = |a: usize, b: usize| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("RIFE diff bg"),
                layout: &bgl_diff,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: img_buf[a].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: img_buf[b].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: diff_gpu.as_entire_binding() },
                ],
            })
        };
        let make_pack_bg = |a: usize, b: usize| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("RIFE pack bg"),
                layout: &bgl_pack,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: img_buf[a].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: img_buf[b].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 3, resource: feat_buf[a].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: feat_buf[b].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 5, resource: flow.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: mask_feat.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 7, resource: blk_in.as_entire_binding() },
                ],
            })
        };
        let make_final_bgs = |a: usize, b: usize| -> Vec<wgpu::BindGroup> {
            out_views
                .iter()
                .map(|ov| {
                    dev.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("RIFE final bg"),
                        layout: &bgl_final,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: ub_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&in_views[a]) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&in_views[b]) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&sampler) },
                            wgpu::BindGroupEntry { binding: 4, resource: flow.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 5, resource: mask_feat.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(ov) },
                        ],
                    })
                })
                .collect()
        };

        let bg_tex = [make_tex_bg(0), make_tex_bg(1)];
        let bg_diff = [make_diff_bg(0, 1), make_diff_bg(1, 0)];
        let bg_head_0 = [
            make_conv_bg(&img_buf[0], &head_tmp_a),
            make_conv_bg(&img_buf[1], &head_tmp_a),
        ];
        let bg_head_1 = make_conv_bg(&head_tmp_a, &head_tmp_b);
        let bg_head_2 = make_conv_bg(&head_tmp_b, &head_tmp_a);
        let bg_head_3 = [
            make_conv_bg(&head_tmp_a, &feat_buf[0]),
            make_conv_bg(&head_tmp_a, &feat_buf[1]),
        ];
        let bg_pack = [make_pack_bg(0, 1), make_pack_bg(1, 0)];
        let bg_blk_to_a = make_conv_bg(&blk_in, &conv_a);
        let bg_a_to_b = make_conv_bg(&conv_a, &conv_b);
        let bg_b_to_a = make_conv_bg(&conv_b, &conv_a);
        let bg_b_to_tmp = make_conv_bg(&conv_b, &tmp_out);
        let bg_unpack = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("RIFE unpack bg"),
            layout: &bgl_unpack,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: tmp_out.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: flow.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: mask_feat.as_entire_binding() },
            ],
        });
        let bg_final = [make_final_bgs(0, 1), make_final_bgs(1, 0)];

        Ok(Self {
            variant,
            out_w,
            out_h,
            wi,
            hi,
            memory_mib: ((total_bytes + (1 << 19)) >> 20) as u32,
            encode_cnn: bundle.encode_cnn,
            blocks: bundle.blocks,
            pipe_tex,
            pipe_diff,
            pipe_conv_s1,
            pipe_conv_s2,
            pipe_deconv_s2,
            pipe_deconv_ps2,
            pipe_pack0,
            pipe_packn,
            pipe_unpack,
            pipe_final,
            uniforms,
            diff_gpu,
            diff_stage,
            bg_tex,
            bg_diff,
            bg_head_0,
            bg_head_1,
            bg_head_2,
            bg_head_3,
            bg_pack,
            bg_blk_to_a,
            bg_a_to_b,
            bg_b_to_a,
            bg_b_to_tmp,
            bg_unpack,
            bg_final,
            inputs,
            outputs,
            cur: 1,
            has_prev: false,
            duplicates: 0,
            ms: [0., 0.],
        })
    }

    #[allow(dead_code)]
    pub fn next_input(&self) -> &wgpu::Texture {
        &self.inputs[1 - self.cur]
    }

    pub fn current_input(&self) -> &wgpu::Texture {
        &self.inputs[self.cur]
    }

    pub fn reset(&mut self) {
        self.has_prev = false;
    }

    fn encode_head(&mut self, enc: &mut wgpu::CommandEncoder, slot: usize) {
        let hw = self.wi / 2;
        let hh = self.hi / 2;
        let p0 = self.uniforms.push(Params {
            in_w: self.wi,
            in_h: self.hi,
            out_w: hw,
            out_h: hh,
            in_g4: 1,
            out_g4: 4,
            w_off: self.encode_cnn[0].w_off_u32,
            b_off: self.encode_cnn[0].b_off_u32,
            flags: 1,
            ..Default::default()
        });
        let p1 = self.uniforms.push(Params {
            in_w: hw,
            in_h: hh,
            out_w: hw,
            out_h: hh,
            in_g4: 4,
            out_g4: 4,
            w_off: self.encode_cnn[1].w_off_u32,
            b_off: self.encode_cnn[1].b_off_u32,
            flags: 1,
            ..Default::default()
        });
        let p2 = self.uniforms.push(Params {
            in_w: hw,
            in_h: hh,
            out_w: hw,
            out_h: hh,
            in_g4: 4,
            out_g4: 4,
            w_off: self.encode_cnn[2].w_off_u32,
            b_off: self.encode_cnn[2].b_off_u32,
            flags: 1,
            ..Default::default()
        });
        let p3 = self.uniforms.push(Params {
            in_w: hw,
            in_h: hh,
            out_w: self.wi,
            out_h: self.hi,
            in_g4: 4,
            out_g4: 1,
            w_off: self.encode_cnn[3].w_off_u32,
            b_off: self.encode_cnn[3].b_off_u32,
            flags: 0,
            ..Default::default()
        });

        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipe_conv_s2);
        pass.set_bind_group(0, &self.bg_head_0[slot], &[p0]);
        pass.dispatch_workgroups(hw.div_ceil(8), hh.div_ceil(8), 4);

        pass.set_pipeline(&self.pipe_conv_s1);
        pass.set_bind_group(0, &self.bg_head_1, &[p1]);
        pass.dispatch_workgroups(hw.div_ceil(16), hh.div_ceil(8), 4);

        pass.set_bind_group(0, &self.bg_head_2, &[p2]);
        pass.dispatch_workgroups(hw.div_ceil(16), hh.div_ceil(8), 4);

        pass.set_pipeline(&self.pipe_deconv_s2);
        pass.set_bind_group(0, &self.bg_head_3[slot], &[p3]);
        pass.dispatch_workgroups(self.wi.div_ceil(8), self.hi.div_ceil(8), 1);
    }

    /// Converts the newly written `next_input()` texture to internal tensor, checks for duplicate/cut,
    /// and runs the Head encoder on accepted frames.
    #[allow(dead_code)]
    pub fn push_frame(
        &mut self,
        engine: &Engine,
        scene_guard: bool,
        dedup: bool,
    ) -> Result<PushOutcome> {
        self.push_frame_with(engine, scene_guard, dedup, |_, _| {})
    }

    /// Encodes input copy into the next input slot, converts it to the internal tensor,
    /// checks for duplicate/cut, and runs the Head encoder on accepted frames.
    pub fn push_frame_with(
        &mut self,
        engine: &Engine,
        scene_guard: bool,
        dedup: bool,
        encode_input: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::Texture),
    ) -> Result<PushOutcome> {
        let gpu = engine.gpu();
        let prev = self.cur;
        let dst = 1 - self.cur;
        let t0 = Instant::now();

        self.uniforms.reset();
        let p_tex = self.uniforms.push(Params {
            in_w: self.out_w,
            in_h: self.out_h,
            out_w: self.wi,
            out_h: self.hi,
            ..Default::default()
        });
        let p_diff = self.has_prev.then(|| {
            self.uniforms.push(Params {
                in_w: self.wi,
                in_h: self.hi,
                ..Default::default()
            })
        });

        let mut enc = gpu.device.create_command_encoder(&Default::default());
        encode_input(&mut enc, &self.inputs[dst]);
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipe_tex);
            pass.set_bind_group(0, &self.bg_tex[dst], &[p_tex]);
            pass.dispatch_workgroups(self.wi.div_ceil(8), self.hi.div_ceil(8), 1);
            if let Some(pd) = p_diff {
                pass.set_pipeline(&self.pipe_diff);
                pass.set_bind_group(0, &self.bg_diff[prev], &[pd]);
                pass.dispatch_workgroups(1, 1, 1);
            }
        }
        if self.has_prev {
            enc.copy_buffer_to_buffer(&self.diff_gpu, 0, &self.diff_stage, 0, 4);
            self.uniforms.flush(&gpu.queue);
            gpu.queue.submit([enc.finish()]);
            let slice = self.diff_stage.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()
                .context("RIFE diff recv")?
                .map_err(|e| anyhow::anyhow!("RIFE diff map: {e:?}"))?;
            let mad = {
                let view = slice
                    .get_mapped_range()
                    .map_err(|e| anyhow::anyhow!("RIFE diff view: {e:?}"))?;
                u32::from_le_bytes([view[0], view[1], view[2], view[3]]) as f32 / 1_000_000.
            };
            self.diff_stage.unmap();

            if dedup && mad < DUPLICATE_MAD_THRESHOLD {
                self.duplicates += 1;
                return Ok(PushOutcome::Duplicate);
            }

            self.uniforms.reset();
            let mut enc2 = gpu.device.create_command_encoder(&Default::default());
            self.encode_head(&mut enc2, dst);
            self.uniforms.flush(&gpu.queue);
            gpu.queue.submit([enc2.finish()]);
            self.cur = dst;
            let elapsed = t0.elapsed().as_secs_f64() * 1000.;
            self.ms[0] = if self.ms[0] == 0. {
                elapsed
            } else {
                self.ms[0] * 0.8 + elapsed * 0.2
            };
            return Ok(if scene_guard && mad > SCENE_CUT_MAD_THRESHOLD {
                PushOutcome::SceneCut
            } else {
                PushOutcome::Pair
            });
        }

        // First frame: encode Head in the same submission.
        self.encode_head(&mut enc, dst);
        self.uniforms.flush(&gpu.queue);
        gpu.queue.submit([enc.finish()]);
        self.cur = dst;
        self.has_prev = true;
        Ok(PushOutcome::First)
    }

    /// Generates one intermediate frame at `timestep` in `(0, 1)` into `self.outputs[out_idx]`.
    pub fn generate_phase(
        &mut self,
        engine: &Engine,
        out_idx: usize,
        timestep: f32,
    ) -> Result<&wgpu::Texture> {
        let gpu = engine.gpu();
        let dir = 1 - self.cur; // prev = 1 - cur, cur = self.cur -> dir=0 means (0 -> 1), dir=1 means (1 -> 0)
        let t0 = Instant::now();
        self.uniforms.reset();
        let mut enc = gpu.device.create_command_encoder(&Default::default());

        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            for b in 0..self.blocks.len() {
                let blk = self.blocks[b];
                let scale = blk.scale;
                let c = blk.channels;
                let bw = self.wi / scale;
                let bh = self.hi / scale;
                let h1w = bw / 2;
                let h1h = bh / 2;
                let h2w = bw / 4;
                let h2h = bh / 4;
                let in_g4 = if b == 0 { 4 } else { 7 };
                let mid_g4 = c / 8;
                let c_g4 = c / 4;

                // 1. Pack block input
                let p_pack = self.uniforms.push(Params {
                    in_w: self.wi,
                    in_h: self.hi,
                    out_w: bw,
                    out_h: bh,
                    scale: scale as f32,
                    timestep,
                    ..Default::default()
                });
                pass.set_pipeline(if b == 0 { &self.pipe_pack0 } else { &self.pipe_packn });
                pass.set_bind_group(0, &self.bg_pack[dir], &[p_pack]);
                pass.dispatch_workgroups(bw.div_ceil(8), bh.div_ceil(8), 1);

                // 2. conv0.0 (stride 2) & conv0.1 (stride 2)
                let p_c0 = self.uniforms.push(Params {
                    in_w: bw,
                    in_h: bh,
                    out_w: h1w,
                    out_h: h1h,
                    in_g4,
                    out_g4: mid_g4,
                    w_off: blk.conv0[0].w_off_u32,
                    b_off: blk.conv0[0].b_off_u32,
                    flags: 1,
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipe_conv_s2);
                pass.set_bind_group(0, &self.bg_blk_to_a, &[p_c0]);
                pass.dispatch_workgroups(h1w.div_ceil(8), h1h.div_ceil(8), mid_g4);

                let p_c1 = self.uniforms.push(Params {
                    in_w: h1w,
                    in_h: h1h,
                    out_w: h2w,
                    out_h: h2h,
                    in_g4: mid_g4,
                    out_g4: c_g4,
                    w_off: blk.conv0[1].w_off_u32,
                    b_off: blk.conv0[1].b_off_u32,
                    flags: 1,
                    ..Default::default()
                });
                pass.set_bind_group(0, &self.bg_a_to_b, &[p_c1]);
                pass.dispatch_workgroups(h2w.div_ceil(8), h2h.div_ceil(8), c_g4);

                // 3. 8 ResConv blocks (beta folded into weights; residual + LeakyReLU fused)
                pass.set_pipeline(&self.pipe_conv_s1);
                for r in 0..8 {
                    let pr = self.uniforms.push(Params {
                        in_w: h2w,
                        in_h: h2h,
                        out_w: h2w,
                        out_h: h2h,
                        in_g4: c_g4,
                        out_g4: c_g4,
                        w_off: blk.res[r].w_off_u32,
                        b_off: blk.res[r].b_off_u32,
                        flags: 3,
                        ..Default::default()
                    });
                    let bg = if r % 2 == 0 { &self.bg_b_to_a } else { &self.bg_a_to_b };
                    pass.set_bind_group(0, bg, &[pr]);
                    pass.dispatch_workgroups(h2w.div_ceil(16), h2h.div_ceil(8), c_g4);
                }

                // 4. lastconv (fused ConvTranspose2d 4x4 s2 + PixelShuffle 2) -> (bw, bh, 4_g4)
                let p_last = self.uniforms.push(Params {
                    in_w: h2w,
                    in_h: h2h,
                    out_w: bw,
                    out_h: bh,
                    in_g4: c_g4,
                    out_g4: 4,
                    w_off: blk.lastconv.w_off_u32,
                    b_off: blk.lastconv.b_off_u32,
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipe_deconv_ps2);
                pass.set_bind_group(0, &self.bg_b_to_tmp, &[p_last]);
                pass.dispatch_workgroups(bw.div_ceil(8), bh.div_ceil(8), 4);

                // 5. Unpack & upsample flow/mask/feat to (wi, hi)
                let p_unp = self.uniforms.push(Params {
                    in_w: bw,
                    in_h: bh,
                    out_w: self.wi,
                    out_h: self.hi,
                    flags: if b == 0 { 0 } else { 1 },
                    scale: scale as f32,
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipe_unpack);
                pass.set_bind_group(0, &self.bg_unpack, &[p_unp]);
                pass.dispatch_workgroups(self.wi.div_ceil(8), self.hi.div_ceil(8), 1);
            }

            // 6. Final full-resolution warp + sigmoid mask blend
            let p_fin = self.uniforms.push(Params {
                in_w: self.wi,
                in_h: self.hi,
                out_w: self.out_w,
                out_h: self.out_h,
                ..Default::default()
            });
            pass.set_pipeline(&self.pipe_final);
            pass.set_bind_group(0, &self.bg_final[dir][out_idx], &[p_fin]);
            pass.dispatch_workgroups(self.out_w.div_ceil(8), self.out_h.div_ceil(8), 1);
        }

        self.uniforms.flush(&gpu.queue);
        gpu.queue.submit([enc.finish()]);
        let elapsed = t0.elapsed().as_secs_f64() * 1000.;
        self.ms[1] = if self.ms[1] == 0. {
            elapsed
        } else {
            self.ms[1] * 0.8 + elapsed * 0.2
        };
        Ok(&self.outputs[out_idx])
    }

    pub fn stats(&self) -> serde_json::Value {
        json!({
            "engine": "rife",
            "model": self.variant.display_name(),
            "width": self.wi,
            "height": self.hi,
            "memory_mib": self.memory_mib,
            "duplicates": self.duplicates,
        })
    }
}

#[test]
fn rife_bundle_loads_and_resolves_sizes() {
    let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("models");
    let lite = load_bundle_from(&models.join(Variant::V422Lite.dir_name()), Variant::V422Lite.dir_name()).unwrap();
    assert_eq!(lite.blocks.len(), 4);
    assert!(lite.weights.len() > 9_000_000);

    let full = load_bundle_from(&models.join(Variant::V426.dir_name()), Variant::V426.dir_name()).unwrap();
    assert_eq!(full.blocks.len(), 5);
    assert_eq!(full.blocks[0].scale, 16);
    assert_eq!(full.blocks[4].scale, 1);
    assert!(full.weights.len() > 11_000_000);

    assert_eq!(resolve_internal(1920, 1080, 0, true, 32), (960, 544));
    assert_eq!(resolve_internal(1920, 1080, 0, false, 32), (1312, 736));
    assert_eq!(resolve_internal(1920, 1080, 360, true, 32), (640, 352));
    assert_eq!(resolve_internal(1920, 1080, 1, false, 32), (1920, 1088));
    assert_eq!(resolve_internal(1920, 1080, 0, true, 64), (960, 576));
    for variant in [Variant::V422Lite, Variant::V426] {
        let a = variant.align();
        for (w, h) in [
            resolve_internal(1920, 1080, 0, true, a),
            resolve_internal(2560, 1440, 480, false, a),
            resolve_internal(3840, 2160, 0, true, a),
            resolve_internal(1280, 720, 1, true, a),
        ] {
            assert_eq!(w % a, 0);
            assert_eq!(h % a, 0);
            assert!(w >= a && h >= a);
        }
    }
}
