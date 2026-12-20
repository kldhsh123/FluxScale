pub mod adapter;
mod bridge;
mod dxgi;
mod relay;
mod shared;
pub mod snapshot;
mod wgc;
use anyhow::{Context, Result, ensure};
use flyhigh_engine::{Engine, interop};
use shared::import_scrgb;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{CloseHandle, HMODULE, HWND},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        System::WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop},
    },
    core::{Interface, PCWSTR, factory},
};

struct Slot {
    imported: wgpu::Texture,
    shared: ID3D11Texture2D,
    free: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Default)]
struct Latest {
    frame: Option<Direct3D11CaptureFrame>,
    replaced: usize,
}

struct Wgc {
    latest: Arc<Mutex<Latest>>,
    paused: Arc<std::sync::atomic::AtomicBool>,
    token: i64,

    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    worker: wgc::Worker,
}
struct Desktop {
    relay: Option<relay::Relay>,
    hwnd: HWND,
    bounds: windows::Win32::Foundation::RECT,
    duplication: IDXGIOutputDuplication,
    frequency: i64,
}
pub struct Capture {
    pub path: &'static str,
    pub capture_name: String,
    pub render_name: String,
    pub raw: [i32; 2],
    pub crop_origin: [u32; 2],
    pub crop_size: [u32; 2],
    adapter: Option<IDXGIAdapter3>,
    pub earliest: f64,
    pub throttled: usize,
    wgc: Option<Wgc>,
    desktop: Option<Desktop>,
    pub copy_gpu_ms: Option<f64>,
    pub copy_time: Duration,
    size: SizeInt32,
    context: ID3D11DeviceContext4,
    fence: ID3D11Fence,
    serial: u64,
    slots: Vec<Slot>,
    current: usize,
    pending: Option<(usize, f64, Instant)>,
    pub dropped: usize,
    pub desktop_merged: usize,
}

fn client(hwnd: HWND) -> Result<(SizeInt32, windows::Win32::Foundation::POINT)> {
    let mut rect = Default::default();
    let mut origin = Default::default();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rect)?;
        windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin).ok()?;
    }
    Ok((
        SizeInt32 {
            Width: rect.right,
            Height: rect.bottom,
        },
        origin,
    ))
}
impl Capture {
    pub fn new(
        engine: &Engine,
        hwnd: HWND,
        depth: usize,
        cursor: bool,
        dxgi: bool,
        hdr: bool,
        opt: &crate::config::Config,
    ) -> Result<Self> {
        let item: Option<GraphicsCaptureItem> = if dxgi {
            None
        } else {
            ensure!(GraphicsCaptureSession::IsSupported()?, "engine.unsupported");
            let interop: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
            Some(unsafe { interop.CreateForWindow(hwnd)? })
        };
        let size = if let Some(item) = &item {
            item.Size()?
        } else {
            client(hwnd)?.0
        };
        ensure!(size.Width > 0 && size.Height > 0, "engine.restore");
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
        let adapter = adapter::renderer(engine)?;
        let (device, context) = adapter::d3d11(&adapter)?;
        let from_display = dxgi
            || opt.capture_gpu == 1
            || opt.capture_gpu == 0 && (opt.transfer == 2 || opt.limit != 0);
        let from = if from_display {
            adapter::display(hwnd).context("engine.dxOutput")?
        } else {
            adapter.clone()
        };
        let cross = unsafe { from.GetDesc1()?.AdapterLuid != adapter.GetDesc1()?.AdapterLuid };
        let direct = cross
            && opt.transfer == 2
            && engine.gpu().adapter.get_info().backend == wgpu::Backend::Dx12;
        ensure!(interop::d3d11_import_supported(engine), "engine.vkInterop");
        let mut fence: Option<ID3D11Fence> = None;
        unsafe {
            device.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
        }
        let crop = crate::config::resolve_crop(size.Width as u32, size.Height as u32, opt.crop);
        let (crop_x, crop_y, crop_w, crop_h) = match crop {
            Some(c) => (c.x, c.y, c.width, c.height),
            None => (0, 0, size.Width as u32, size.Height as u32),
        };
        let crop_box = crop.map(|c| D3D11_BOX {
            left: c.x,
            top: c.y,
            front: 0,
            right: c.x + c.width,
            bottom: c.y + c.height,
            back: 1,
        });
        let desc = D3D11_TEXTURE2D_DESC {
            Width: crop_w,
            Height: crop_h,
            MipLevels: 1,
            ArraySize: 1,
            Format: if hdr {
                DXGI_FORMAT_R16G16B16A16_FLOAT
            } else {
                DXGI_FORMAT_B8G8R8A8_UNORM
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0)
                as u32,
            ..Default::default()
        };
        let source = desc;
        let (width, height) =
            relay::scaled(desc.Width, desc.Height, if cross { opt.limit } else { 0 });
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            ..desc
        };
        let mut slots = Vec::new();
        for _ in 0..depth {
            let mut shared = None;
            unsafe {
                device.CreateTexture2D(&desc, None, Some(&mut shared))?;
            }
            let shared = shared.context("shared texture")?;
            let resource: IDXGIResource1 = shared.cast()?;
            let handle = unsafe {
                resource.CreateSharedHandle(
                    None,
                    DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
                    PCWSTR::null(),
                )?
            };
            let texture = if hdr {
                unsafe { import_scrgb(engine, handle, desc.Width, desc.Height) }
            } else {
                unsafe {
                    interop::d3d11_shared_texture(
                        engine,
                        handle.0 as isize,
                        &interop::SharedTexture {
                            width: desc.Width,
                            height: desc.Height,
                            format: wgpu::TextureFormat::Bgra8Unorm,
                        },
                    )
                }
            };
            unsafe {
                CloseHandle(handle)?;
            }
            let imported = texture?;
            slots.push(Slot {
                imported,
                shared,
                free: std::sync::Arc::new(true.into()),
            });
        }
        let fence = fence.context("D3D11 fence")?;
        let relay = if cross {
            Some(
                relay::Relay::new(engine, &from, source, desc, &slots, direct)
                    .context("engine.transfer")?,
            )
        } else {
            None
        };
        let capture_device = relay.as_ref().map_or(&device, |r| &r.device).clone();
        let path = if direct {
            "D3D12"
        } else if cross {
            "CPU"
        } else if dxgi {
            "DXGI"
        } else {
            "WGC"
        };
        let all_hw = adapter::hardware();
        let capture_name = adapter::label(&from, &all_hw);
        let render_name = adapter::label(&adapter, &all_hw);
        eprintln!(
            "Capture GPU: {capture_name}, path: {path}, {}x{} (crop {crop_x},{crop_y} {crop_w}x{crop_h}) -> {width}x{height}",
            size.Width, size.Height
        );
        let (wgc, desktop) = match item {
            Some(item) => (
                Some(wgc::open(
                    &capture_device,
                    relay,
                    item,
                    size,
                    crop_box,
                    hdr,
                    cursor,
                    &slots,
                    context.clone(),
                    fence.clone(),
                )?),
                None,
            ),
            None => (
                None,
                Some(dxgi::open(&capture_device, &factory, relay, hwnd)?),
            ),
        };
        Ok(Self {
            path,
            capture_name,
            render_name,
            raw: [size.Width, size.Height],
            crop_origin: [crop_x, crop_y],
            crop_size: [crop_w, crop_h],
            adapter: adapter.cast().ok(),
            earliest: 0.,
            throttled: 0,
            wgc,
            desktop,
            copy_gpu_ms: None,
            copy_time: Duration::ZERO,
            size,
            context,
            fence,
            serial: 0,
            slots,
            current: 0,
            pending: None,
            dropped: 0,
            desktop_merged: 0,
        })
    }
    pub fn counter_identity(&self) -> Option<(String, u64)> {
        let desc = unsafe { self.adapter.as_ref()?.GetDesc1().ok()? };
        let id = desc.AdapterLuid;
        Some((
            format!(
                "luid_0x{:08x}_0x{:08x}_phys_",
                id.HighPart as u32, id.LowPart
            ),
            (desc.DedicatedVideoMemory >> 20) as u64,
        ))
    }
    pub fn memory(&self) -> Option<[u64; 2]> {
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        unsafe {
            self.adapter
                .as_ref()?
                .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
                .ok()?;
        }
        Some([info.CurrentUsage >> 20, info.Budget >> 20])
    }
    pub fn cross_gpu(&self) -> bool {
        matches!(self.path, "CPU" | "D3D12")
    }
    pub fn start(&self) -> Result<()> {
        if let Some(wgc) = &self.wgc {
            wgc.session.StartCapture()?;
        }
        Ok(())
    }

    pub fn texture(&self) -> &wgpu::Texture {
        &self.slots[self.current].imported
    }
    pub fn slot(&self) -> usize {
        self.current
    }
    pub fn textures(&self) -> Vec<wgpu::Texture> {
        self.slots.iter().map(|s| s.imported.clone()).collect()
    }
    pub fn has_newer_frame(&self) -> bool {
        self.wgc
            .as_ref()
            .is_some_and(|w| w.worker.ready.try_lock().is_ok_and(|slot| slot.is_some()))
    }
    // Only for completed copies that have never been referenced by D3D12.
    pub fn release_unused(&self) {
        self.slots[self.current]
            .free
            .store(true, std::sync::atomic::Ordering::Release);
    }
    pub fn release_slot(&self, slot: usize, queue: &wgpu::Queue) {
        let free = self.slots[slot].free.clone();
        queue
            .on_submitted_work_done(move || free.store(true, std::sync::atomic::Ordering::Release));
    }
    pub fn submitted(&self, queue: &wgpu::Queue) {
        self.release_slot(self.current, queue);
    }
    pub fn next(
        &mut self,
        paced: bool,
        before_select: impl FnOnce() -> Result<()>,
    ) -> Result<Option<f64>> {
        if self.wgc.is_some() {
            return self.next_wgc(paced, before_select);
        }
        if let Some((index, pts, start)) = self.pending {
            let done = unsafe { self.fence.GetCompletedValue() };
            ensure!(done != u64::MAX, "engine.lost");
            if done < self.serial {
                ensure!(start.elapsed() < Duration::from_secs(2), "engine.timeout");
                std::thread::yield_now();
                return Ok(None);
            }
            self.copy_time = start.elapsed();
            self.pending = None;
            self.current = index;
            return Ok(Some(pts));
        }
        let Some(index) = self
            .slots
            .iter()
            .position(|s| s.free.load(std::sync::atomic::Ordering::Acquire))
        else {
            std::thread::yield_now();
            return Ok(None);
        };
        self.next_dxgi(index, paced)
    }
}
