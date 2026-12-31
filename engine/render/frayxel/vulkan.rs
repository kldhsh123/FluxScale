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
type RecordPhasesVk =
    unsafe extern "C" fn(Ptr, *const Input, *const abi::Phases, *mut Output) -> i32;
pub(super) struct StreamVk {
    api: Api,
    record_phases: Option<RecordPhasesVk>,
    stream: Ptr,
    device: ash::Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    slots: Vec<Slot>,
    all_outputs: Vec<vk::Image>,
    frame: Input,
    _lib: abi::Library,
}
impl StreamVk {
    pub fn new(
        engine: &Engine,
        input: &mut wgpu::Texture,
        outputs: &[wgpu::Texture],
        hdr: bool,
        adaptive: bool,
        o: &mut Options,
        fallback_rgba: impl FnOnce() -> wgpu::Texture,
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
            let record_phases: Option<RecordPhasesVk> = if caps.flags & abi::CAP_PHASES != 0 {
                lib.symbol(s!("fxRecordPhasesVulkan"))
                    .map(|addr| std::mem::transmute(addr))
            } else {
                None
            };
            if adaptive {
                ensure!(record_phases.is_some(), "engine.frayxelMode");
            }
            let mut config = Config {
                size: size_of::<Config>() as u32,
                variant: o.variant(),
                options: if o.performance { abi::OPT_HALF_FLOW } else { 0 }
                    | if o.wide { abi::OPT_WIDE_MOTION } else { 0 }
                    | (caps.flags & abi::CAP_TIMING)
                    | if hdr { abi::OPT_SCRGB } else { 0 },
                ..Default::default()
            };
            let image = |t: &wgpu::Texture| -> Result<_> {
                Ok(t.as_hal::<Vulkan>().context("engine.dx")?.raw_handle())
            };
            let all_outputs = outputs
                .iter()
                .map(image)
                .collect::<Result<Vec<_>>>()?;
            let mut frame = Input {
                size: size_of::<Input>() as u32,
                width: input.width(),
                height: input.height(),
                format: if hdr {
                    vk::Format::R16G16B16A16_SFLOAT
                } else {
                    vk::Format::B8G8R8A8_UNORM
                },
                current: image(input)?,
                factor: outputs.len() as u32 + 1,
                mask: (1 << outputs.len()) - 1,
                ..Default::default()
            };
            for (dst, &img) in frame.outputs.iter_mut().zip(&all_outputs) {
                *dst = img;
            }
            let mut stream = std::ptr::null_mut();
            let mut rc =
                api.create.unwrap()(physical, device.handle(), family, &config, 0, &mut stream);
            if rc == abi::STATUS_UNSUPPORTED && o.balanced {
                config.variant = abi::VARIANT_STANDARD;
                o.balanced = false;
                eprintln!("Frayxel Balanced unsupported on Vulkan GPU; falling back to Standard");
                rc =
                    api.create.unwrap()(physical, device.handle(), family, &config, 0, &mut stream);
            }
            abi::check(rc, api.error)?;
            ensure!(!stream.is_null(), "Frayxel Vulkan stream");
            let mut this = Self {
                api,
                record_phases,
                stream,
                device,
                queue,
                pool: vk::CommandPool::null(),
                slots: Vec::new(),
                all_outputs,
                frame,
                _lib: lib,
            };
            let out_fmt = if hdr {
                vk::Format::R16G16B16A16_SFLOAT
            } else {
                vk::Format::R8G8B8A8_UNORM
            };
            let (mut in_flags, mut out_flags) = (0, 0);
            if hdr {
                abi::check(
                    this.api.format.unwrap()(stream, this.frame.format.as_raw() as u32, &mut in_flags),
                    this.api.error,
                )?;
                out_flags = in_flags;
            } else {
                if this.api.format.unwrap()(stream, this.frame.format.as_raw() as u32, &mut in_flags)
                    != 0
                {
                    in_flags = 0;
                }
                abi::check(
                    this.api.format.unwrap()(stream, out_fmt.as_raw() as u32, &mut out_flags),
                    this.api.error,
                )?;
            }
            if !hdr && (in_flags & 1 == 0) && (out_flags & 3 == 3) {
                eprintln!("Frayxel Vulkan BGRA8 input unsupported; falling back to RGBA8");
                *input = fallback_rgba();
                this.frame.format = vk::Format::R8G8B8A8_UNORM;
                this.frame.current = image(input)?;
                in_flags = out_flags;
            }
            ensure!(
                (in_flags & 1 != 0) && (out_flags & 2 != 0),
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
    fn submit_frame(
        &mut self,
        pts: f64,
        reset: bool,
        phases: Option<&[f32]>,
        ms: &mut [f64; 2],
    ) -> Result<u32> {
        let i = (self.frame.serial % 3) as usize;
        self.retire(i, ms)?;
        let slot = &mut self.slots[i];
        let cmd = slot.cmd;
        let count = phases.map_or(self.all_outputs.len(), |t| {
            t.len().min(self.all_outputs.len()).min(abi::MAX_OUTPUTS)
        });
        let expected_mask = if count == 0 { 0 } else { (1u32 << count) - 1 };
        let f = &mut self.frame;
        f.slot = i as u32;
        f.commands = cmd;
        f.reset = reset as u32;
        f.factor = if phases.is_some() { 0 } else { count as u32 + 1 };
        f.mask = if phases.is_some() { 0 } else { expected_mask };
        f.outputs = [vk::Image::null(); abi::MAX_OUTPUTS];
        for (dst, &img) in f.outputs.iter_mut().zip(&self.all_outputs[..count]) {
            *dst = img;
        }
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
            let status = if let Some(times) = phases {
                let p = abi::Phases::from_slice(&times[..count]);
                let func = self.record_phases.context("engine.frayxelMode")?;
                func(self.stream, f, &p, &mut out)
            } else {
                self.api.record.unwrap()(self.stream, f, &mut out)
            };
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

const VK_INTEROP_EXTENSIONS: [&std::ffi::CStr; 2] = [
    ash::khr::external_memory_win32::NAME,
    ash::khr::external_semaphore_win32::NAME,
];

fn adapter_identity(adapter: &wgpu::Adapter) -> (Option<u64>, Option<[u8; 16]>) {
    let Some(hal) = (unsafe { adapter.as_hal::<Vulkan>() }) else {
        return (None, None);
    };
    let shared = hal.shared_instance();
    let device_version = hal.physical_device_capabilities().properties().api_version;
    if shared.instance_api_version() < vk::API_VERSION_1_1 || device_version < vk::API_VERSION_1_1 {
        return (None, None);
    }
    let mut id = vk::PhysicalDeviceIDProperties::default();
    let mut props = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
    unsafe {
        shared
            .raw_instance()
            .get_physical_device_properties2(hal.raw_physical_device(), &mut props);
    }
    (
        (id.device_luid_valid == vk::TRUE).then(|| u64::from_le_bytes(id.device_luid)),
        Some(id.device_uuid),
    )
}

fn hex_bytes<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != 2 * N {
        return None;
    }
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

fn preference(kind: wgpu::DeviceType, low_power: bool) -> u8 {
    match (kind, low_power) {
        (wgpu::DeviceType::IntegratedGpu, true) => 0,
        (wgpu::DeviceType::DiscreteGpu, false) => 0,
        (wgpu::DeviceType::DiscreteGpu, true) => 1,
        (wgpu::DeviceType::IntegratedGpu, false) => 1,
        (wgpu::DeviceType::VirtualGpu, _) => 2,
        (wgpu::DeviceType::Cpu, _) => 3,
        (wgpu::DeviceType::Other, _) => 4,
    }
}

unsafe fn open_compute_device(
    adapter: &wgpu::Adapter,
    opts: &EngineOptions,
) -> Result<(wgpu::Device, wgpu::Queue)> {
    let f = adapter.features();
    let alim = adapter.limits();
    let mut feats = wgpu::Features::empty();
    for flag in [
        wgpu::Features::SHADER_F16,
        wgpu::Features::TIMESTAMP_QUERY,
        wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        wgpu::Features::BGRA8UNORM_STORAGE,
        wgpu::Features::VULKAN_EXTERNAL_MEMORY_WIN32,
        wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES,
    ] {
        if f.contains(flag) {
            feats |= flag;
        }
    }
    let desc = wgpu::DeviceDescriptor {
        label: Some("frayxel-vk"),
        required_features: feats,
        required_limits: wgpu::Limits {
            max_compute_workgroup_storage_size: alim
                .max_compute_workgroup_storage_size
                .clamp(16384, 32768),
            max_texture_dimension_2d: alim.max_texture_dimension_2d,
            max_storage_buffer_binding_size: alim.max_storage_buffer_binding_size,
            max_buffer_size: alim.max_buffer_size,
            ..wgpu::Limits::default()
        },
        memory_hints: if opts.compact_memory {
            wgpu::MemoryHints::Manual {
                suballocated_device_memory_block_size: 4 << 20..4 << 20,
            }
        } else {
            wgpu::MemoryHints::Performance
        },
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        trace: wgpu::Trace::Off,
    };
    unsafe {
        let hal = adapter.as_hal::<Vulkan>().context("Expected Vulkan")?;
        ensure!(
            hal.get_physical_device_features()
                .get_core()
                .shader_storage_image_write_without_format
                != 0,
            "Vulkan shaderStorageImageWriteWithoutFormat unavailable"
        );
        let mut extensions = hal.required_device_extensions(desc.required_features);
        if VK_INTEROP_EXTENSIONS
            .iter()
            .all(|e| hal.physical_device_capabilities().supports_extension(e))
        {
            for e in VK_INTEROP_EXTENSIONS {
                if !extensions.contains(&e) {
                    extensions.push(e);
                }
            }
        }
        let names = extensions.iter().map(|e| e.as_ptr()).collect::<Vec<_>>();
        let mut features = hal.physical_device_features(&extensions, desc.required_features);
        let core = features
            .get_core()
            .shader_storage_image_write_without_format(true);
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(0)
            .queue_priorities(&[1.0])];
        let info = features
            .add_to_device_create(
                vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queues)
                    .enabled_extension_names(&names),
            )
            .enabled_features(&core);
        let raw = hal
            .shared_instance()
            .raw_instance()
            .create_device(hal.raw_physical_device(), &info, None)?;
        let open = hal.device_from_raw(
            raw,
            None,
            &extensions,
            desc.required_features,
            &desc.required_limits,
            &desc.memory_hints,
            0,
            0,
        )?;
        drop(hal);
        Ok(adapter.create_device_from_hal(open, &desc)?)
    }
}

/// Opens a Vulkan `Engine` with `shaderStorageImageWriteWithoutFormat` enabled
/// for Frayxel Vulkan compute passes without patching FlyHigh Engine.
pub(super) fn open_engine(opts: &EngineOptions) -> Result<Engine> {
    let mut inst_desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    inst_desc.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(inst_desc);
    let list = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    ensure!(!list.is_empty(), "No Vulkan adapter available");
    let sel = opts.adapter.as_deref();
    let low_power = sel == Some("low-power");
    let mut candidates: Vec<wgpu::Adapter> = match sel {
        None | Some("") | Some("high-performance") | Some("low-power") => list,
        Some(sel) => {
            let lower = sel.to_lowercase();
            let ids = sel.split_once(':').and_then(|(v, d)| {
                Some((
                    u32::from_str_radix(v, 16).ok()?,
                    u32::from_str_radix(d, 16).ok()?,
                ))
            });
            if let Some(l) = lower.strip_prefix("luid:") {
                let luid = u64::from_str_radix(l, 16)
                    .map_err(|_| anyhow::anyhow!("adapter '{sel}': invalid luid"))?;
                list.into_iter()
                    .filter(|a| adapter_identity(a).0 == Some(luid))
                    .collect()
            } else if let Some(u) = lower.strip_prefix("uuid:") {
                let uuid = hex_bytes::<16>(u)
                    .ok_or_else(|| anyhow::anyhow!("adapter '{sel}': invalid uuid"))?;
                list.into_iter()
                    .filter(|a| adapter_identity(a).1 == Some(uuid))
                    .collect()
            } else if let Some(n) = sel.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
                list.into_iter().nth(n).into_iter().collect()
            } else if let Some((v, d)) = ids {
                list.into_iter()
                    .filter(|a| {
                        let info = a.get_info();
                        info.vendor == v && info.device == d
                    })
                    .collect()
            } else {
                list.into_iter()
                    .filter(|a| a.get_info().name.to_lowercase().contains(&lower))
                    .collect()
            }
        }
    };
    ensure!(!candidates.is_empty(), "No Vulkan adapter matches selector");
    candidates.sort_by_key(|a| preference(a.get_info().device_type, low_power));
    let mut errors = Vec::new();
    for adapter in candidates {
        let name = adapter.get_info().name;
        match unsafe { open_compute_device(&adapter, opts) } {
            Ok((device, queue)) => {
                return Engine::with_device(instance, adapter, device, queue, opts);
            }
            Err(e) => errors.push(format!("{name}: {e:#}")),
        }
    }
    anyhow::bail!("No Vulkan adapter opened: {}", errors.join("; "))
}
