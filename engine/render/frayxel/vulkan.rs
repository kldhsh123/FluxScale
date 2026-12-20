use super::*;
use abi::{Caps, Config, Output, Ptr, Timing};
use ash::vk;
use wgpu::hal::api::Vulkan;
use windows::core::s;

#[repr(C)]
#[derive(Default)]
struct Input {
    size: u32,
    reset: u32,
    factor: u32,
    mask: u32,
    serial: u64,
    timestamp: u64,
    slot: u32,
    width: u32,
    height: u32,
    format: vk::Format,
    commands: vk::CommandBuffer,
    current: vk::Image,
    outputs: [vk::Image; abi::MAX_OUTPUTS],
}
#[repr(C)]
#[derive(Default)]
struct Api {
    size: u32,
    version: u32,
    caps: Option<unsafe extern "C" fn(vk::PhysicalDevice, vk::Device, u32, *mut Caps) -> i32>,
    create: Option<
        unsafe extern "C" fn(
            vk::PhysicalDevice,
            vk::Device,
            u32,
            *const Config,
            u64,
            *mut Ptr,
        ) -> i32,
    >,
    format: Option<unsafe extern "C" fn(Ptr, u32, *mut u32) -> i32>,
    record: Option<unsafe extern "C" fn(Ptr, *const Input, *mut Output) -> i32>,
    submitted: Option<unsafe extern "C" fn(Ptr, u32, vk::Fence) -> i32>,
    cancel: Option<unsafe extern "C" fn(Ptr, u32) -> i32>,
    retire: Option<unsafe extern "C" fn(Ptr, u32) -> i32>,
    reset: Option<unsafe extern "C" fn(Ptr) -> i32>,
    destroy: Option<unsafe extern "C" fn(Ptr)>,
    error: abi::LastError,
    timing: Option<unsafe extern "C" fn(Ptr, *mut Timing) -> i32>,
    bytes: Option<unsafe extern "C" fn(Ptr) -> u64>,
}
const _: () = assert!(size_of::<Input>() == 104 && size_of::<Api>() == 104);
struct Slot {
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    busy: bool,
}
pub(super) struct StreamVk {
    api: Api,
    stream: Ptr,
    device: ash::Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    slots: Vec<Slot>,
    frame: Input,
    _lib: abi::Library,
}
impl StreamVk {
    pub fn new(
        engine: &Engine,
        input: &wgpu::Texture,
        outputs: &[wgpu::Texture],
        hdr: bool,
        o: Options,
    ) -> Result<Self> {
        let (lib, addr) = abi::load("frayxel_vk.dll", s!("fxGetRealtimeApiVulkan"))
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
                    && api.record.is_some()
                    && api.submitted.is_some()
                    && api.cancel.is_some()
                    && api.retire.is_some()
                    && api.destroy.is_some(),
                "Frayxel Vulkan ABI mismatch"
            );
            let hal = engine
                .gpu()
                .device
                .as_hal::<Vulkan>()
                .context("engine.dx")?;
            let device = hal.raw_device().clone();
            let physical = hal.raw_physical_device();
            let family = hal.queue_family_index();
            let queue = hal.raw_queue();
            drop(hal);
            let mut caps = Caps {
                size: size_of::<Caps>() as u32,
                ..Default::default()
            };
            abi::check(
                api.caps.unwrap()(physical, device.handle(), family, &mut caps),
                api.error,
            )?;
            ensure!(
                caps.flags & abi::CAP_FLOW != 0 && caps.max_flow > outputs.len() as u32,
                "engine.frayxelMode"
            );
            if hdr {
                ensure!(caps.flags & abi::CAP_SCRGB != 0, "engine.hdrUnsupported");
            }
            let config = Config {
                size: size_of::<Config>() as u32,
                variant: o.performance as u32,
                options: if o.performance { abi::OPT_HALF_FLOW } else { 0 }
                    | if o.wide { abi::OPT_WIDE_MOTION } else { 0 }
                    | (caps.flags & abi::CAP_TIMING)
                    | if hdr { abi::OPT_SCRGB } else { 0 },
                ..Default::default()
            };
            let image = |t: &wgpu::Texture| -> Result<_> {
                Ok(t.as_hal::<Vulkan>().context("engine.dx")?.raw_handle())
            };
            let mut frame = Input {
                size: size_of::<Input>() as u32,
                width: input.width(),
                height: input.height(),
                format: if hdr {
                    vk::Format::R16G16B16A16_SFLOAT
                } else {
                    vk::Format::R8G8B8A8_UNORM
                },
                current: image(input)?,
                factor: outputs.len() as u32 + 1,
                mask: (1 << outputs.len()) - 1,
                ..Default::default()
            };
            for (dst, t) in frame.outputs.iter_mut().zip(outputs) {
                *dst = image(t)?;
            }
            let mut stream = std::ptr::null_mut();
            abi::check(
                api.create.unwrap()(physical, device.handle(), family, &config, 0, &mut stream),
                api.error,
            )?;
            ensure!(!stream.is_null(), "Frayxel Vulkan stream");
            let mut this = Self {
                api,
                stream,
                device,
                queue,
                pool: vk::CommandPool::null(),
                slots: Vec::new(),
                frame,
                _lib: lib,
            };
            let mut flags = 0;
            abi::check(
                this.api.format.unwrap()(stream, this.frame.format.as_raw() as u32, &mut flags),
                this.api.error,
            )?;
            ensure!(
                flags & 3 == 3,
                if hdr {
                    "engine.hdrUnsupported"
                } else {
                    "Frayxel Vulkan RGBA8"
                }
            );
            this.pool = this.device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            for cmd in this.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(this.pool)
                    .command_buffer_count(3),
            )? {
                let fence = this.device.create_fence(&Default::default(), None)?;
                this.slots.push(Slot {
                    cmd,
                    fence,
                    busy: false,
                });
            }
            Ok(this)
        }
    }
    fn retire(&mut self, i: usize, ms: &mut [f64; 2]) -> Result<()> {
        let slot = &mut self.slots[i];
        if !slot.busy {
            return Ok(());
        }
        unsafe {
            self.device.wait_for_fences(&[slot.fence], true, u64::MAX)?;
            abi::check(
                self.api.retire.unwrap()(self.stream, i as u32),
                self.api.error,
            )?;
            slot.busy = false;
            self.device.reset_fences(&[slot.fence])?;
            if let Some(poll) = self.api.timing {
                let mut t = Timing {
                    size: size_of::<Timing>() as u32,
                    ..Default::default()
                };
                if poll(self.stream, &mut t) == 0 && t.mask != 0 {
                    *ms = [t.flow, t.fusion / t.mask.count_ones() as f64];
                }
            }
        }
        Ok(())
    }
    pub fn record(&mut self, pts: f64, reset: bool, ms: &mut [f64; 2]) -> Result<u32> {
        let i = (self.frame.serial % 3) as usize;
        self.retire(i, ms)?;
        let slot = &mut self.slots[i];
        let cmd = slot.cmd;
        let f = &mut self.frame;
        f.slot = i as u32;
        f.commands = cmd;
        f.reset = reset as u32;
        f.timestamp = (pts * 1e6) as u64;
        f.serial += 1;
        let mut out = Output {
            size: size_of::<Output>() as u32,
            ..Default::default()
        };
        unsafe {
            self.device
                .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
            self.device.begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            // wgpu transitions the images to sampled/storage before this list.
            // Cover SDK history copies and compute writes across queue submissions.
            let barrier = || {
                let access = vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE;
                let stages = vk::PipelineStageFlags::ALL_COMMANDS;
                self.device.cmd_pipeline_barrier(
                    cmd,
                    stages,
                    stages,
                    vk::DependencyFlags::empty(),
                    &[vk::MemoryBarrier::default()
                        .src_access_mask(access)
                        .dst_access_mask(access)],
                    &[],
                    &[],
                );
            };
            barrier();
            let status = self.api.record.unwrap()(self.stream, f, &mut out);
            if !(0..=2).contains(&status) {
                abi::check(status, self.api.error)?;
            }
            barrier();
            if let Err(e) = self.device.end_command_buffer(cmd).and_then(|_| {
                self.device.queue_submit(
                    self.queue,
                    &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                    slot.fence,
                )
            }) {
                self.api.cancel.unwrap()(self.stream, i as u32);
                return Err(e.into());
            }
            slot.busy = true;
            abi::check(
                self.api.submitted.unwrap()(self.stream, i as u32, slot.fence),
                self.api.error,
            )?;
        }
        Ok(out.mask & f.mask)
    }
    pub fn bytes(&self) -> u64 {
        self.api.bytes.map_or(0, |get| unsafe { get(self.stream) })
    }
}
impl Drop for StreamVk {
    fn drop(&mut self) {
        for i in 0..self.slots.len() {
            let _ = self.retire(i, &mut [0.; 2]);
        }
        unsafe {
            self.api.destroy.unwrap()(self.stream);
            for slot in &self.slots {
                self.device.destroy_fence(slot.fence, None);
            }
            self.device.destroy_command_pool(self.pool, None);
        }
    }
}
