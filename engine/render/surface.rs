use super::*;
pub(super) fn configure(
    window: &Window,
    rect: RECT,
    gpu: &flyhigh_engine::Gpu,
    opt: &Config,
) -> Result<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)> {
    let hdr = opt.hdr;
    // The surface is dropped before the owning window on this thread.
    let mut raw = Win32WindowHandle::new((window.0.0 as isize).try_into()?);
    raw.hinstance = Some((unsafe { GetModuleHandleW(None)? }.0 as isize).try_into()?);
    let surface = unsafe {
        gpu.instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(WindowsDisplayHandle::new().into()),
                raw_window_handle: raw.into(),
            })?
    };
    let mut config = surface
        .get_default_config(&gpu.adapter, rect.right as _, rect.bottom as _)
        .context("engine.dx")?;
    let caps = surface.get_capabilities(&gpu.adapter);
    config.format = wgpu::TextureFormat::Bgra8Unorm;
    if hdr {
        anyhow::ensure!(
            caps.formats.contains(&wgpu::TextureFormat::Rgba16Float),
            "engine.hdrUnsupported"
        );
        config.format = wgpu::TextureFormat::Rgba16Float;
        config.color_space = wgpu::SurfaceColorSpace::ExtendedSrgbLinear;
    }
    config.desired_maximum_frame_latency = opt.latency;
    config.present_mode = if opt.vrr {
        anyhow::ensure!(
            caps.present_modes.contains(&wgpu::PresentMode::Immediate),
            "engine.noTearing"
        );
        wgpu::PresentMode::Immediate
    } else if opt.nosync {
        wgpu::PresentMode::AutoNoVsync
    } else {
        wgpu::PresentMode::AutoVsync
    };
    surface.configure(&gpu.device, &config);
    Ok((surface, config))
}

// Only the next swapchain buffer can be outstanding. Present and input
// selection remain on the render thread. Join before the HWND is destroyed.
pub(super) struct Ahead {
    request: Option<std::sync::mpsc::SyncSender<()>>,
    reply: std::sync::mpsc::Receiver<wgpu::CurrentSurfaceTexture>,
    join: Option<std::thread::JoinHandle<()>>,
    pending: std::cell::Cell<bool>,
}
impl Ahead {
    pub fn new(surface: std::sync::Arc<wgpu::Surface<'static>>) -> Result<Self> {
        let (request, rx) = std::sync::mpsc::sync_channel(1);
        let (tx, reply) = std::sync::mpsc::sync_channel(1);
        let join = std::thread::Builder::new()
            .name("DXGI acquire".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    if tx.send(surface.get_current_texture()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            request: Some(request),
            reply,
            join: Some(join),
            pending: false.into(),
        })
    }
    pub fn request(&self) -> Result<()> {
        if !self.pending.get() {
            self.request.as_ref().context("engine.surface")?.send(())?;
            self.pending.set(true);
        }
        Ok(())
    }
    pub fn take(&self, device: &wgpu::Device) -> Result<wgpu::CurrentSurfaceTexture> {
        self.request()?;
        loop {
            match self.reply.recv_timeout(Duration::from_millis(2)) {
                Ok(buffer) => {
                    self.pending.set(false);
                    return Ok(buffer);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // Recycle completed shared textures even when DXGI is blocked.
                    device.poll(wgpu::PollType::Poll)?;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}
impl Drop for Ahead {
    fn drop(&mut self) {
        self.request.take();
        if let Some(worker) = self.join.take() {
            let _ = worker.join();
        }
    }
}
