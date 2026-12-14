use anyhow::{Context, Result, ensure};
use flyhigh_engine::{Engine, interop};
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
    token: i64,

    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    arrived: Receiver<()>,
}
struct Bridge {
    ctx: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
}
struct Desktop {
    bridge: Option<Bridge>,
    hwnd: HWND,
    bounds: windows::Win32::Foundation::RECT,
    duplication: IDXGIOutputDuplication,
    frequency: i64,
}
pub struct Capture {
    wgc: Option<Wgc>,
    desktop: Option<Desktop>,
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
        let info = engine.gpu().adapter.get_info();
        // Both devices must refer to the same physical GPU.
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
        let adapter = (0..)
            .map_while(|i| unsafe { factory.EnumAdapters1(i).ok() })
            .find(|a| unsafe {
                a.GetDesc1()
                    .is_ok_and(|d| d.VendorId == info.vendor && d.DeviceId == info.device)
            })
            .context("engine.adapter")?;
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device: ID3D11Device5 = device.context("D3D11 device")?.cast()?;
        let context = context.context("D3D11 context")?.cast()?;
        let mut fence = None;
        unsafe {
            device.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.Width as u32,
            Height: size.Height as u32,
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
        let mut desktop = None;
        let wgc = if let Some(item) = item {
            let winrt: IDirect3DDevice = unsafe {
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?
            };
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &winrt,
                if hdr {
                    DirectXPixelFormat::R16G16B16A16Float
                } else {
                    DirectXPixelFormat::B8G8R8A8UIntNormalized
                },
                2,
                size,
            )?;
            let (tx, arrived) = mpsc::sync_channel(1);
            // Drain WGC on its own thread even while Present is blocked.
            let latest = Arc::new(Mutex::new(Latest::default()));
            let inbox = latest.clone();
            let token = pool.FrameArrived(&TypedEventHandler::<
                Direct3D11CaptureFramePool,
                windows::core::IInspectable,
            >::new(move |sender, _| {
                if let Some(sender) = sender.as_ref() {
                    if let Ok(frame) = sender.TryGetNextFrame() {
                        let old = {
                            let mut slot = inbox.lock().unwrap();
                            let old = slot.frame.replace(frame);
                            slot.replaced += usize::from(old.is_some());
                            old
                        };
                        if let Some(old) = old {
                            let _ = old.Close();
                        }
                        let _ = tx.try_send(());
                    }
                }
                Ok(())
            }))?;
            let session = pool.CreateCaptureSession(&item)?;
            session.SetIsCursorCaptureEnabled(cursor)?;
            Some(Wgc {
                session,
                pool,
                arrived,
                latest,
                token,
            })
        } else {
            use windows::Win32::Graphics::Gdi::*;
            unsafe {
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let (owner, output) = (0..)
                    .map_while(|i| factory.EnumAdapters1(i).ok())
                    .find_map(|a| {
                        let o = (0..)
                            .map_while(|i| a.EnumOutputs(i).ok())
                            .find(|o| o.GetDesc().is_ok_and(|d| d.Monitor == monitor))?;
                        Some((a, o))
                    })
                    .context("engine.dxOutput")?;
                let mut capture_device = device.clone();
                let mut bridge = None;
                if owner.GetDesc1()?.AdapterLuid != adapter.GetDesc1()?.AdapterLuid {
                    let (mut local, mut ctx) = (None, None);
                    D3D11CreateDevice(
                        &owner,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut local),
                        None,
                        Some(&mut ctx),
                    )?;
                    capture_device = local.context("engine.dxOutput")?.cast()?;
                    let mut staging = None;
                    capture_device.CreateTexture2D(
                        &D3D11_TEXTURE2D_DESC {
                            Usage: D3D11_USAGE_STAGING,
                            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                            BindFlags: 0,
                            MiscFlags: 0,
                            ..desc
                        },
                        None,
                        Some(&mut staging),
                    )?;
                    bridge = Some(Bridge {
                        ctx: ctx.context("engine.dxOutput")?,
                        staging: staging.context("engine.dxOutput")?,
                    });
                }
                let desc = output.GetDesc()?;
                ensure!(
                    desc.Rotation == DXGI_MODE_ROTATION_IDENTITY,
                    "engine.dxBounds"
                );
                let duplication = output
                    .cast::<IDXGIOutput1>()?
                    .DuplicateOutput(&capture_device)
                    .context("engine.dxOutput")?;
                let mut frequency = 0;
                windows::Win32::System::Performance::QueryPerformanceFrequency(&mut frequency)?;
                desktop = Some(Desktop {
                    bridge,
                    hwnd,
                    bounds: desc.DesktopCoordinates,
                    duplication,
                    frequency,
                });
            }
            None
        };
        Ok(Self {
            wgc,
            desktop,
            copy_time: Duration::ZERO,
            size,
            context,
            fence: fence.context("D3D11 fence")?,
            serial: 0,
            slots,
            current: 0,
            pending: None,
            dropped: 0,
            desktop_merged: 0,
        })
    }
    pub fn cross_gpu(&self) -> bool {
        self.desktop.as_ref().is_some_and(|d| d.bridge.is_some())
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
    pub fn submitted(&self, queue: &wgpu::Queue) {
        let free = self.slots[self.current].free.clone();
        queue
            .on_submitted_work_done(move || free.store(true, std::sync::atomic::Ordering::Release));
    }
    pub fn next(&mut self, paced: bool, restoring: bool) -> Result<Option<f64>> {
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
        if let Some(desktop) = &self.desktop {
            let (size, origin) = client(desktop.hwnd)?;
            ensure!(size == self.size, "engine.resize");
            let bounds = desktop.bounds;
            let x = origin.x - bounds.left;
            let y = origin.y - bounds.top;
            ensure!(
                x >= 0
                    && y >= 0
                    && origin.x + size.Width <= bounds.right
                    && origin.y + size.Height <= bounds.bottom,
                "engine.dxBounds"
            );
            let region = D3D11_BOX {
                left: x as _,
                top: y as _,
                front: 0,
                right: (x + size.Width) as _,
                bottom: (y + size.Height) as _,
                back: 1,
            };
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut image = None;
            unsafe {
                if let Err(e) = desktop.duplication.AcquireNextFrame(
                    if paced { 1 } else { 8 },
                    &mut info,
                    &mut image,
                ) {
                    if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                        return Ok(None);
                    }
                    return Err(e.into());
                }
                let result = (|| -> Result<()> {
                    if info.LastPresentTime == 0
                        || windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow()
                            != desktop.hwnd
                    {
                        return Ok(());
                    }
                    let src = image
                        .context("engine.dxOutput")?
                        .cast::<ID3D11Texture2D>()?;
                    let started = Instant::now();
                    if let Some(bridge) = &desktop.bridge {
                        bridge.ctx.CopySubresourceRegion(
                            &bridge.staging,
                            0,
                            0,
                            0,
                            0,
                            &src,
                            0,
                            Some(&region),
                        );
                        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                        bridge
                            .ctx
                            .Map(&bridge.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                        self.context.UpdateSubresource(
                            &self.slots[index].shared,
                            0,
                            None,
                            mapped.pData,
                            mapped.RowPitch,
                            0,
                        );
                        bridge.ctx.Unmap(&bridge.staging, 0);
                    } else {
                        self.context.CopySubresourceRegion(
                            &self.slots[index].shared,
                            0,
                            0,
                            0,
                            0,
                            &src,
                            0,
                            Some(&region),
                        );
                    }
                    self.desktop_merged += info.AccumulatedFrames.saturating_sub(1) as usize;
                    self.serial += 1;
                    self.context.Signal(&self.fence, self.serial)?;
                    self.context.Flush();
                    self.slots[index]
                        .free
                        .store(false, std::sync::atomic::Ordering::Release);
                    self.pending = Some((
                        index,
                        info.LastPresentTime as f64 * 1000. / desktop.frequency as f64,
                        started,
                    ));
                    Ok(())
                })();
                desktop.duplication.ReleaseFrame()?;
                result?;
            }
            return Ok(None);
        }
        let wgc = self.wgc.as_ref().context("engine.unsupported")?;
        if wgc
            .arrived
            .recv_timeout(Duration::from_millis(if paced { 1 } else { 8 }))
            .is_err()
        {
            return Ok(None);
        }
        let frame = {
            let mut inbox = wgc.latest.lock().unwrap();
            self.dropped = inbox.replaced;
            let Some(frame) = inbox.frame.take() else {
                return Ok(None);
            };
            frame
        };
        let size = frame.ContentSize()?;
        if restoring && size != self.size {
            frame.Close()?;
            return Ok(None);
        }
        ensure!(size == self.size, "engine.resize");
        let pts = frame.SystemRelativeTime()?.Duration as f64 / 10000.;
        let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let src: ID3D11Texture2D = unsafe { surface.GetInterface()? };
        self.serial += 1;
        unsafe {
            self.slots[index]
                .free
                .store(false, std::sync::atomic::Ordering::Release);
            self.context.CopyResource(&self.slots[index].shared, &src);
            self.context.Signal(&self.fence, self.serial)?;
            self.context.Flush();
            self.pending = Some((index, pts, Instant::now()));
        }
        frame.Close()?;
        Ok(None)
    }
}
impl Drop for Wgc {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

// Adapted from FlyHigh interop::import for WGC scRGB. Only import textures we
// created on this adapter with the matching size and FP16 format.
unsafe fn import_scrgb(
    engine: &Engine,
    handle: windows::Win32::Foundation::HANDLE,
    width: u32,
    height: u32,
) -> Result<wgpu::Texture> {
    use wgpu::hal::api::Dx12;
    use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
    let device = &engine.gpu().device;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = wgpu::TextureFormat::Rgba16Float;
    let dimension = wgpu::TextureDimension::D2;
    let raw = unsafe {
        let hal = device.as_hal::<Dx12>().context("engine.dx")?;
        let mut resource: Option<ID3D12Resource> = None;
        hal.raw_device().OpenSharedHandle(handle, &mut resource)?;
        wgpu::hal::dx12::Device::texture_from_raw(
            resource.context("engine.dx")?,
            format,
            dimension,
            size,
            1,
            1,
        )
    };
    Ok(unsafe {
        device.create_texture_from_hal::<Dx12>(
            raw,
            &wgpu::TextureDescriptor {
                label: Some("WGC scRGB"),
                size,
                format,
                dimension,
                mip_level_count: 1,
                sample_count: 1,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::TextureUses::UNINITIALIZED,
        )
    })
}
