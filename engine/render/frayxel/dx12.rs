use super::*;
use std::{mem::ManuallyDrop, ptr::null_mut};
use wgpu::hal::api::Dx12;
use windows::{
    Win32::Graphics::{
        Direct3D12::*,
        Dxgi::Common::{
            DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
        },
    },
    core::{Interface, s},
};

struct Slot {
    alloc: ID3D12CommandAllocator,
    cmd: ID3D12GraphicsCommandList,
    serial: u64,
}
pub(super) struct DxStream {
    api: abi::Api,
    record_phases: Option<abi::RecordPhases12>,
    stream: abi::Ptr,
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    slots: Vec<Slot>,
    serial: u64,

    resources: Vec<ID3D12Resource>,
    pub ms: [f64; 2],
    _lib: abi::Library,
}

impl DxStream {
    pub fn new(
        engine: &Engine,
        input: &mut wgpu::Texture,
        outputs: &[wgpu::Texture],
        factor: u32,
        hdr: bool,
        adaptive: bool,
        o: &mut Options,
        fallback_rgba: impl FnOnce() -> wgpu::Texture,
    ) -> Result<Self> {
        let gpu = engine.gpu();
        let (api, lib) = abi::Api::load().context("engine.frayxelLoad")?;
        let device = unsafe {
            gpu.device
                .as_hal::<Dx12>()
                .context("engine.dx")?
                .raw_device()
                .clone()
        };
        let queue = unsafe {
            gpu.queue
                .as_hal::<Dx12>()
                .context("engine.dx")?
                .as_raw()
                .clone()
        };
        let mut caps = abi::Caps {
            size: size_of::<abi::Caps>() as u32,
            ..Default::default()
        };
        unsafe {
            api.check(api.caps.unwrap()(queue.as_raw(), &mut caps))?;
        }
        ensure!(
            caps.flags & abi::CAP_FLOW != 0 && caps.max_flow >= factor,
            "Frayxel optical flow unavailable"
        );
        if hdr {
            ensure!(caps.flags & abi::CAP_SCRGB != 0, "engine.hdrUnsupported");
        }
        let record_phases: Option<abi::RecordPhases12> = if caps.flags & abi::CAP_PHASES != 0 {
            lib.symbol(s!("fxRecordPhasesD3D12"))
                .map(|addr| unsafe { std::mem::transmute(addr) })
        } else {
            None
        };
        if adaptive {
            ensure!(record_phases.is_some(), "engine.frayxelMode");
        }
        let mut config = abi::Config {
            size: size_of::<abi::Config>() as u32,
            variant: o.variant(),
            options: if o.performance { abi::OPT_HALF_FLOW } else { 0 }
                | if o.wide { abi::OPT_WIDE_MOTION } else { 0 }
                | (caps.flags & abi::CAP_TIMING)
                | if hdr { abi::OPT_SCRGB } else { 0 },
            ..Default::default()
        };
        let mut slots = Vec::new();
        let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
        for _ in 0..3 {
            unsafe {
                let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
                let cmd: ID3D12GraphicsCommandList =
                    device.CreateCommandList(0, kind, &alloc, None)?;
                cmd.Close()?;
                slots.push(Slot {
                    alloc,
                    cmd,
                    serial: 0,
                });
            }
        }
        let fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE)? };
        let resources = std::iter::once(&*input)
            .chain(outputs)
            .map(|t| unsafe {
                Ok(t.as_hal::<Dx12>()
                    .context("engine.dx")?
                    .raw_resource()
                    .clone())
            })
            .collect::<Result<Vec<_>>>()?;
        let mut stream = null_mut();
        unsafe {
            let mut rc = api.create.unwrap()(queue.as_raw(), &config, 0, &mut stream);
            if rc == abi::STATUS_UNSUPPORTED && o.balanced {
                config.variant = abi::VARIANT_STANDARD;
                o.balanced = false;
                eprintln!("Frayxel Balanced unsupported on DX12 GPU; falling back to Standard");
                rc = api.create.unwrap()(queue.as_raw(), &config, 0, &mut stream);
            }
            api.check(rc)?;
        }
        ensure!(!stream.is_null(), "Frayxel stream missing");
        let mut this = Self {
            api,
            record_phases,
            stream,
            queue,
            fence,
            slots,
            serial: 0,

            resources,
            ms: [0.; 2],
            _lib: lib,
        };
        let (in_fmt, out_fmt) = if hdr {
            (DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT)
        } else {
            (DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM)
        };
        let (mut in_flags, mut out_flags) = (0, 0);
        unsafe {
            if hdr {
                this.api.check(this.api.format.unwrap()(
                    stream,
                    in_fmt.0 as u32,
                    &mut in_flags,
                ))?;
                out_flags = in_flags;
            } else {
                if this.api.format.unwrap()(stream, in_fmt.0 as u32, &mut in_flags) != 0 {
                    in_flags = 0;
                }
                this.api.check(this.api.format.unwrap()(
                    stream,
                    out_fmt.0 as u32,
                    &mut out_flags,
                ))?;
            }
        }
        if !hdr && (in_flags & 1 == 0) && (out_flags & 3 == 3) {
            eprintln!("Frayxel DX12 BGRA8 input unsupported; falling back to RGBA8");
            *input = fallback_rgba();
            this.resources[0] = unsafe {
                input
                    .as_hal::<Dx12>()
                    .context("engine.dx")?
                    .raw_resource()
                    .clone()
            };
            in_flags = out_flags;
        }
        ensure!(
            (in_flags & 1 != 0) && (out_flags & 2 != 0),
            if hdr {
                "engine.hdrUnsupported"
            } else {
                "Frayxel RGBA8 unavailable"
            }
        );
        Ok(this)
    }

    fn barriers(&self, cmd: &ID3D12GraphicsCommandList, count: usize, restore: bool) {
        let mut list: Vec<D3D12_RESOURCE_BARRIER> = self.resources[..=count]
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut before = D3D12_RESOURCE_STATE_COPY_SOURCE;
                let mut after = if i == 0 {
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
                } else {
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS
                };
                if restore {
                    std::mem::swap(&mut before, &mut after);
                }
                D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                            pResource: ManuallyDrop::new(Some(r.clone())),
                            Subresource: 0,
                            StateBefore: before,
                            StateAfter: after,
                        }),
                    },
                    ..Default::default()
                }
            })
            .collect();
        unsafe {
            cmd.ResourceBarrier(&list);
            for b in &mut list {
                ManuallyDrop::drop(&mut (*b.Anonymous.Transition).pResource);
            }
        }
    }

    fn retire(&mut self, index: usize) -> Result<()> {
        let slot = &mut self.slots[index];
        if slot.serial == 0 {
            return Ok(());
        }
        unsafe {
            let done = self.fence.GetCompletedValue();
            ensure!(done != u64::MAX, "engine.lost");
            if done < slot.serial {
                self.fence
                    .SetEventOnCompletion(slot.serial, HANDLE::default())?;
            }
            self.api
                .check(self.api.retire.unwrap()(self.stream, index as u32))?;
            slot.serial = 0;
            if let Some(poll) = self.api.timing {
                let mut t = abi::Timing {
                    size: size_of::<abi::Timing>() as u32,
                    ..Default::default()
                };
                if poll(self.stream, &mut t) == 0 && t.mask != 0 {
                    self.ms = [t.flow, t.fusion / t.mask.count_ones() as f64];
                }
            }
        }
        Ok(())
    }

    fn submit_frame(
        &mut self,
        pts: f64,
        reset: bool,
        phases: Option<&[f32]>,
    ) -> Result<u32> {
        let index = (self.serial % 3) as usize;
        self.retire(index)?;
        let slot = &self.slots[index];
        let cmd = &slot.cmd;
        let serial = self.serial + 1;
        let count = phases.map_or(self.resources.len() - 1, |t| {
            t.len().min(self.resources.len() - 1).min(abi::MAX_OUTPUTS)
        });
        let expected_mask = if count == 0 { 0 } else { (1u32 << count) - 1 };
        let mut frame = abi::Input {
            size: size_of::<abi::Input>() as u32,
            reset: reset as u32,
            factor: if phases.is_some() { 0 } else { count as u32 + 1 },
            mask: if phases.is_some() { 0 } else { expected_mask },
            frame: serial,
            timestamp: (pts * 1e6) as u64,
            slot: index as u32,
            commands: cmd.as_raw(),
            current: self.resources[0].as_raw(),
            ..Default::default()
        };
        for (dst, r) in frame.outputs.iter_mut().zip(&self.resources[1..=count]) {
            *dst = r.as_raw();
        }
        let mut result = abi::Output {
            size: size_of::<abi::Output>() as u32,
            ..Default::default()
        };
        unsafe {
            let list: ID3D12CommandList = cmd.cast()?;
            slot.alloc.Reset()?;
            cmd.Reset(&slot.alloc, None)?;
            self.barriers(cmd, count, false);
            let status = if let Some(times) = phases {
                let p = abi::Phases::from_slice(&times[..count]);
                let f = self.record_phases.context("engine.frayxelMode")?;
                f(self.stream, &frame, &p, &mut result)
            } else {
                self.api.record.unwrap()(self.stream, &frame, &mut result)
            };
            if !(0..=2).contains(&status) {
                self.api.check(status)?;
            }
            self.barriers(cmd, count, true);
            if let Err(e) = cmd.Close() {
                (self.api.cancel.unwrap())(self.stream, index as u32);
                return Err(e.into());
            }
            self.queue.ExecuteCommandLists(&[Some(list)]);
            self.queue
                .Signal(&self.fence, serial)
                .context("engine.lost")?;
            self.serial = serial;
            self.slots[index].serial = serial;
            self.api.check(self.api.submitted.unwrap()(
                self.stream,
                index as u32,
                self.fence.as_raw(),
                serial,
            ))?;
        }
        Ok(result.mask & expected_mask)
    }

    pub fn record(&mut self, pts: f64, reset: bool) -> Result<u32> {
        self.submit_frame(pts, reset, None)
    }

    pub fn record_phases(&mut self, pts: f64, reset: bool, times: &[f32]) -> Result<u32> {
        self.submit_frame(pts, reset, Some(times))
    }
    pub fn bytes(&self) -> u64 {
        self.api
            .bytes
            .map(|get| unsafe { get(self.stream) })
            .unwrap_or(0)
    }
}
impl Drop for DxStream {
    fn drop(&mut self) {
        for i in 0..self.slots.len() {
            let _ = self.retire(i);
        }
        unsafe {
            (self.api.destroy.unwrap())(self.stream);
        }
    }
}
