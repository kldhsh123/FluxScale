// D3D11On12 consumes the same resources and DIRECT queue as wgpu. Flush
// after release so the next wgpu submission sees COPY_SOURCE again.
use super::*;
use abi::{Caps, Config, Output, Ptr, Timing};
use wgpu::hal::api::Dx12;
use windows::{
    Win32::Graphics::{
        Direct3D11::*,
        Direct3D11on12::*,
        Direct3D12::*,
        Dxgi::Common::{
            DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
        },
    },
    core::{Interface, s},
};

#[repr(C)]
#[derive(Default)]
struct Input {
    size: u32,
    reset: u32,
    factor: u32,
    mask: u32,
    serial: u64,
    timestamp: u64,
    current: Ptr,
    outputs: [Ptr; abi::MAX_OUTPUTS],
}
#[repr(C)]
#[derive(Default)]
struct Api {
    size: u32,
    version: u32,
    caps: Option<unsafe extern "C" fn(Ptr, *mut Caps) -> i32>,
    create: Option<unsafe extern "C" fn(Ptr, *const Config, *mut Ptr) -> i32>,
    format: Option<unsafe extern "C" fn(Ptr, u32, *mut u32) -> i32>,
    submit: Option<unsafe extern "C" fn(Ptr, *const Input, *mut Output) -> i32>,
    reset: Option<unsafe extern "C" fn(Ptr)>,
    destroy: Option<unsafe extern "C" fn(Ptr)>,
    error: abi::LastError,
    timing: Option<unsafe extern "C" fn(Ptr, *mut Timing) -> i32>,
}
const _: () = assert!(size_of::<Input>() == 80 && size_of::<Api>() == 72);
type SubmitPhases11 =
    unsafe extern "C" fn(Ptr, *const Input, *const abi::Phases, *mut Output) -> i32;
pub(super) struct Stream11 {
    api: Api,
    submit_phases: Option<SubmitPhases11>,
    stream: Ptr,
    serial: u64,
    bridge: ID3D11On12Device,
    ctx: ID3D11DeviceContext,
    resources: Vec<Option<ID3D11Resource>>,
    input: ID3D11ShaderResourceView,
    outputs: Vec<ID3D11UnorderedAccessView>,
    _lib: abi::Library,
}
fn weights() -> Result<Vec<f32>> {
    #[cfg(test)]
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/frayxel/motion.json");
    #[cfg(not(test))]
    let path = std::env::current_exe()?
        .with_file_name("models")
        .join("frayxel/motion.json");
    let model: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    ensure!(
        model["schema"] == "frayxel-dis-midpoint-v1",
        "Frayxel model schema"
    );
    let w = &model["weights"];
    let rows: [[f32; 12]; 8] = serde_json::from_value(w["w"].clone())?;
    let mut data: Vec<_> = rows.into_iter().flatten().collect();
    for key in ["b", "out"] {
        data.extend(serde_json::from_value::<[f32; 12]>(w[key].clone())?);
    }
    data.extend(serde_json::from_value::<[f32; 1]>(w["bias"].clone())?);
    ensure!(
        data.len() == 121 && data.iter().all(|v| v.is_finite()),
        "Frayxel model weights"
    );
    Ok(data)
}
impl Stream11 {
    pub fn new(
        engine: &Engine,
        input: &mut wgpu::Texture,
        outputs: &[wgpu::Texture],
        hdr: bool,
        adaptive: bool,
        o: &mut Options,
        fallback_rgba: impl FnOnce() -> wgpu::Texture,
    ) -> Result<Self> {
        let (lib, addr) = abi::load("frayxel_gpu.dll", s!("fxGetRealtimeApiD3D11"))
            .context("engine.frayxelLoad")?;
        let mut api = Api {
            size: size_of::<Api>() as u32,
            ..Default::default()
        };
        unsafe {
            let get: unsafe extern "C" fn(u32, *mut Api) -> i32 = std::mem::transmute(addr);
            ensure!(
                get(abi::VERSION, &mut api) == 0
                    && api.version == abi::VERSION
                    && api.size >= size_of::<Api>() as u32
                    && api.caps.is_some()
                    && api.create.is_some()
                    && api.format.is_some()
                    && api.submit.is_some()
                    && api.destroy.is_some(),
                "Frayxel DX11 ABI mismatch"
            );
            let gpu = engine.gpu();
            let device = gpu
                .device
                .as_hal::<Dx12>()
                .context("engine.dx")?
                .raw_device()
                .clone();
            let queue = gpu
                .queue
                .as_hal::<Dx12>()
                .context("engine.dx")?
                .as_raw()
                .clone();
            let (mut dev, mut ctx) = (None, None);
            D3D11On12CreateDevice(
                &device,
                0,
                None,
                Some(&[Some(queue.cast()?)]),
                0,
                Some(&mut dev),
                Some(&mut ctx),
                None,
            )?;
            let dev = dev.context("engine.dx")?;
            let ctx = ctx.context("engine.dx")?;
            let bridge: ID3D11On12Device = dev.cast()?;
            let mut caps = Caps {
                size: size_of::<Caps>() as u32,
                ..Default::default()
            };
            abi::check(api.caps.unwrap()(dev.as_raw(), &mut caps), api.error)?;
            ensure!(
                if o.ai {
                    caps.flags & abi::CAP_MODEL_2X != 0 && caps.max_model >= 2
                } else {
                    caps.flags & abi::CAP_FLOW != 0 && caps.max_flow > outputs.len() as u32
                },
                "engine.frayxelMode"
            );
            if hdr {
                ensure!(caps.flags & abi::CAP_SCRGB != 0, "engine.hdrUnsupported");
            }
            let submit_phases: Option<SubmitPhases11> = if caps.flags & abi::CAP_PHASES != 0 {
                lib.symbol(s!("fxSubmitPhasesD3D11"))
                    .map(|addr| std::mem::transmute(addr))
            } else {
                None
            };
            if adaptive {
                ensure!(submit_phases.is_some(), "engine.frayxelMode");
            }
            let mut resources = Vec::new();
            for (i, t) in std::iter::once(&*input).chain(outputs).enumerate() {
                let flags = D3D11_RESOURCE_FLAGS {
                    BindFlags: if i == 0 {
                        D3D11_BIND_SHADER_RESOURCE.0 as u32
                    } else {
                        D3D11_BIND_UNORDERED_ACCESS.0 as u32
                    },
                    ..Default::default()
                };
                let mut wrapped: Option<ID3D11Resource> = None;
                bridge.CreateWrappedResource(
                    t.as_hal::<Dx12>().context("engine.dx")?.raw_resource(),
                    &flags,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    &mut wrapped,
                )?;
                resources.push(Some(wrapped.context("engine.dx")?));
            }
            let mut view = None;
            let (in_fmt, out_fmt) = if hdr {
                (DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT)
            } else {
                (DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM)
            };
            let srv = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: in_fmt,
                ViewDimension: windows::Win32::Graphics::Direct3D::D3D_SRV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: 1,
                    },
                },
            };
            dev.CreateShaderResourceView(
                resources[0].as_ref().unwrap(),
                Some(&srv),
                Some(&mut view),
            )?;
            let input_view = view.context("engine.dx")?;
            let mut outputs = Vec::new();
            for r in &resources[1..] {
                let mut out = None;
                let uav = D3D11_UNORDERED_ACCESS_VIEW_DESC {
                    Format: out_fmt,
                    ViewDimension: D3D11_UAV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                };
                dev.CreateUnorderedAccessView(r.as_ref().unwrap(), Some(&uav), Some(&mut out))?;
                outputs.push(out.context("engine.dx")?);
            }
            let weights = if o.ai {
                Some(weights().context("engine.frayxelModel")?)
            } else {
                None
            };
            let mut config = Config {
                size: size_of::<Config>() as u32,
                algorithm: o.ai as u32,
                variant: o.variant(),
                options: if o.performance { abi::OPT_HALF_FLOW } else { 0 }
                    | if o.wide { abi::OPT_WIDE_MOTION } else { 0 }
                    | if o.pixel { abi::OPT_PIXEL_ART } else { 0 }
                    | (caps.flags & abi::CAP_TIMING)
                    | if hdr { abi::OPT_SCRGB } else { 0 },
                weights: weights.as_ref().map_or(std::ptr::null(), |w| w.as_ptr()),
                weight_count: if o.ai { 121 } else { 0 },
                luma: 0,
            };
            let mut stream = std::ptr::null_mut();
            let mut rc = api.create.unwrap()(dev.as_raw(), &config, &mut stream);
            if rc == abi::STATUS_UNSUPPORTED && o.balanced {
                config.variant = abi::VARIANT_STANDARD;
                o.balanced = false;
                eprintln!("Frayxel Balanced unsupported on DX11 GPU; falling back to Standard");
                rc = api.create.unwrap()(dev.as_raw(), &config, &mut stream);
            }
            abi::check(rc, api.error)?;
            ensure!(!stream.is_null(), "Frayxel DX11 stream");
            let mut this = Self {
                api,
                submit_phases,
                stream,
                serial: 0,
                bridge,
                ctx,
                resources,
                input: input_view,
                outputs,
                _lib: lib,
            };
            let (mut in_flags, mut out_flags) = (0, 0);
            if hdr {
                abi::check(
                    this.api.format.unwrap()(stream, in_fmt.0 as u32, &mut in_flags),
                    this.api.error,
                )?;
                out_flags = in_flags;
            } else {
                if this.api.format.unwrap()(stream, in_fmt.0 as u32, &mut in_flags) != 0 {
                    in_flags = 0;
                }
                abi::check(
                    this.api.format.unwrap()(stream, out_fmt.0 as u32, &mut out_flags),
                    this.api.error,
                )?;
            }
            if !hdr && (in_flags & 1 == 0) && (out_flags & 3 == 3) {
                eprintln!("Frayxel DX11 BGRA8 input unsupported; falling back to RGBA8");
                *input = fallback_rgba();
                let flags = D3D11_RESOURCE_FLAGS {
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    ..Default::default()
                };
                let mut wrapped: Option<ID3D11Resource> = None;
                this.bridge.CreateWrappedResource(
                    input.as_hal::<Dx12>().context("engine.dx")?.raw_resource(),
                    &flags,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    &mut wrapped,
                )?;
                let wrapped = wrapped.context("engine.dx")?;
                let srv = D3D11_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    ViewDimension: windows::Win32::Graphics::Direct3D::D3D_SRV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_SRV {
                            MostDetailedMip: 0,
                            MipLevels: 1,
                        },
                    },
                };
                let mut view = None;
                dev.CreateShaderResourceView(&wrapped, Some(&srv), Some(&mut view))?;
                this.resources[0] = Some(wrapped);
                this.input = view.context("engine.dx")?;
                in_flags = out_flags;
            }
            ensure!(
                (in_flags & 1 != 0) && (out_flags & 2 != 0),
                if hdr {
                    "engine.hdrUnsupported"
                } else {
                    "Frayxel DX11 RGBA8"
                }
            );
            Ok(this)
        }
    }
    fn submit_frame(
        &mut self,
        pts: f64,
        reset: bool,
        phases: Option<&[f32]>,
        ms: &mut [f64; 2],
    ) -> Result<u32> {
        self.serial += 1;
        let count = phases.map_or(self.outputs.len(), |t| {
            t.len().min(self.outputs.len()).min(abi::MAX_OUTPUTS)
        });
        let expected_mask = if count == 0 { 0 } else { (1u32 << count) - 1 };
        let mut frame = Input {
            size: size_of::<Input>() as u32,
            reset: reset as u32,
            factor: if phases.is_some() { 0 } else { count as u32 + 1 },
            mask: if phases.is_some() { 0 } else { expected_mask },
            serial: self.serial,
            timestamp: (pts * 1e6) as u64,
            current: self.input.as_raw(),
            ..Default::default()
        };
        for (dst, v) in frame.outputs.iter_mut().zip(&self.outputs[..count]) {
            *dst = v.as_raw();
        }
        let mut out = Output {
            size: size_of::<Output>() as u32,
            ..Default::default()
        };
        unsafe {
            let active = &self.resources[..=count];
            self.bridge.AcquireWrappedResources(active);
            let status = if let Some(times) = phases {
                let p = abi::Phases::from_slice(&times[..count]);
                let f = self.submit_phases.context("engine.frayxelMode")?;
                f(self.stream, &frame, &p, &mut out)
            } else {
                self.api.submit.unwrap()(self.stream, &frame, &mut out)
            };
            self.bridge.ReleaseWrappedResources(active);
            self.ctx.Flush();
            if !(0..=2).contains(&status) {
                abi::check(status, self.api.error)?;
            }
            if let Some(poll) = self.api.timing {
                loop {
                    let mut timing = Timing {
                        size: size_of::<Timing>() as u32,
                        ..Default::default()
                    };
                    if poll(self.stream, &mut timing) != 0 {
                        break;
                    }
                    if timing.mask != 0 {
                        *ms = [timing.flow, timing.fusion / timing.mask.count_ones() as f64];
                    }
                }
            }
        }
        Ok(out.mask & expected_mask)
    }
    pub fn record(&mut self, pts: f64, reset: bool, ms: &mut [f64; 2]) -> Result<u32> {
        self.submit_frame(pts, reset, None, ms)
    }
    pub fn record_phases(
        &mut self,
        pts: f64,
        reset: bool,
        times: &[f32],
        ms: &mut [f64; 2],
    ) -> Result<u32> {
        self.submit_frame(pts, reset, Some(times), ms)
    }
}
impl Drop for Stream11 {
    fn drop(&mut self) {
        unsafe {
            self.api.destroy.unwrap()(self.stream);
            self.ctx.Flush();
        }
    }
}
