use super::*;
pub(super) fn open(
    device: &ID3D11Device5,
    factory: &IDXGIFactory1,
    relay: Option<relay::Relay>,
    hwnd: HWND,
) -> Result<Desktop> {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let (_, output) = (0..)
            .map_while(|i| factory.EnumAdapters1(i).ok())
            .find_map(|a| {
                let o = (0..)
                    .map_while(|i| a.EnumOutputs(i).ok())
                    .find(|o| o.GetDesc().is_ok_and(|d| d.Monitor == monitor))?;
                Some((a, o))
            })
            .context("engine.dxOutput")?;
        let desc = output.GetDesc()?;
        ensure!(
            desc.Rotation == DXGI_MODE_ROTATION_IDENTITY,
            "engine.dxBounds"
        );
        let duplication = output
            .cast::<IDXGIOutput1>()?
            .DuplicateOutput(device)
            .context("engine.dxOutput")?;
        let mut frequency = 0;
        windows::Win32::System::Performance::QueryPerformanceFrequency(&mut frequency)?;
        Ok(Desktop {
            relay,
            hwnd,
            bounds: desc.DesktopCoordinates,
            duplication,
            frequency,
        })
    }
}
impl Capture {
    pub(super) fn next_dxgi(&mut self, index: usize, paced: bool) -> Result<Option<f64>> {
        let desktop = self.desktop.as_mut().context("engine.dxOutput")?;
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
        let left = x as u32 + self.crop_origin[0];
        let top = y as u32 + self.crop_origin[1];
        let region = D3D11_BOX {
            left,
            top,
            front: 0,
            right: left + self.crop_size[0],
            bottom: top + self.crop_size[1],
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
                if let Some(link) = &mut desktop.relay {
                    link.send(
                        &src,
                        Some(&region),
                        &self.context,
                        index,
                        &self.slots[index].shared,
                    )
                    .context("engine.transfer")?;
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
