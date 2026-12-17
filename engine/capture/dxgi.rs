use super::*;
pub(super) fn open(
    device: &ID3D11Device5,
    factory: &IDXGIFactory1,
    adapter: &IDXGIAdapter1,
    desc: D3D11_TEXTURE2D_DESC,
    hwnd: HWND,
) -> Result<Desktop> {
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
        Ok(Desktop {
            bridge,
            hwnd,
            bounds: desc.DesktopCoordinates,
            duplication,
            frequency,
        })
    }
}
impl Capture {
    pub(super) fn next_dxgi(&mut self, index: usize, paced: bool) -> Result<Option<f64>> {
        let desktop = self.desktop.as_ref().context("engine.dxOutput")?;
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
                return Err(e).context("engine.capture");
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
}
