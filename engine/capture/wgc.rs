use super::*;
pub(super) fn open(
    device: &ID3D11Device5,
    relay: Option<relay::Relay>,
    item: GraphicsCaptureItem,
    size: SizeInt32,
    crop_box: Option<D3D11_BOX>,
    hdr: bool,
    cursor: bool,
    slots: &[Slot],
    ctx: ID3D11DeviceContext4,
    fence: ID3D11Fence,
) -> Result<Wgc> {
    let winrt: IDirect3DDevice =
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()? };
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
    let paused = Arc::new(AtomicBool::new(false));
    let inbox = latest.clone();
    let paused_cb = paused.clone();
    let token = pool.FrameArrived(&TypedEventHandler::<
        Direct3D11CaptureFramePool,
        windows::core::IInspectable,
    >::new(move |sender, _| {
        if let Some(sender) = sender.as_ref() {
            if let Ok(frame) = sender.TryGetNextFrame() {
                if paused_cb.load(Ordering::Acquire) {
                    let _ = frame.Close();
                    return Ok(());
                }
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
    // Older Windows builds keep their default capture interval.
    let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: 0 });
    Ok(Wgc {
        session,
        pool,
        worker: Worker::start(
            device,
            relay,
            ctx,
            fence,
            slots,
            latest.clone(),
            arrived,
            size,
            crop_box,
        )?,
        latest,
        paused,
        token,
    })
}
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use windows::Win32::{
    Foundation::WAIT_OBJECT_0,
    System::Threading::{CreateEventW, WaitForSingleObject},
};

pub(super) struct Ready {
    pub slot: usize,
    pub pts: f64,
    pub elapsed: Duration,
    pub gpu_ms: Option<f64>,
    pub epoch: u64,
}
pub(super) struct Worker {
    pub ready: Arc<Mutex<Option<Result<Ready>>>>,
    pub signal: Receiver<()>,
    pub stop: Arc<AtomicBool>,
    pub earliest: Arc<AtomicU64>,
    pub epoch: Arc<AtomicU64>,
    pub skipped: Arc<AtomicU64>,
    pub join: Option<std::thread::JoinHandle<()>>,
}
struct Timers(ID3D11Query, ID3D11Query, ID3D11Query);
impl Timers {
    fn new(device: &ID3D11Device5) -> Option<Self> {
        let query = |kind| {
            let mut q = None;
            unsafe {
                device
                    .CreateQuery(
                        &D3D11_QUERY_DESC {
                            Query: kind,
                            MiscFlags: 0,
                        },
                        Some(&mut q),
                    )
                    .ok()?;
            }
            q
        };
        Some(Self(
            query(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
            query(D3D11_QUERY_TIMESTAMP)?,
            query(D3D11_QUERY_TIMESTAMP)?,
        ))
    }
    fn read(&self, c: &ID3D11DeviceContext4) -> Option<f64> {
        fn get<T: Default>(ctx: &ID3D11DeviceContext4, q: &ID3D11Query) -> Option<T> {
            let mut v = T::default();
            unsafe {
                ctx.GetData(q, Some((&mut v as *mut T).cast()), size_of::<T>() as u32, 1)
                    .ok()?;
            }
            Some(v)
        }
        let d: D3D11_QUERY_DATA_TIMESTAMP_DISJOINT = get(c, &self.0)?;
        let a: u64 = get(c, &self.1)?;
        let b: u64 = get(c, &self.2)?;
        (d.Frequency > 0 && !d.Disjoint.as_bool() && a > 0 && b > a)
            .then(|| (b - a) as f64 * 1000. / d.Frequency as f64)
    }
}
impl Worker {
    fn start(
        device: &ID3D11Device5,
        mut relay: Option<relay::Relay>,
        ctx: ID3D11DeviceContext4,
        fence: ID3D11Fence,
        slots: &[Slot],
        inbox: Arc<Mutex<Latest>>,
        arrived: Receiver<()>,
        size: SizeInt32,
        crop_box: Option<D3D11_BOX>,
    ) -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut worker = Self {
            ready: Default::default(),
            signal: rx,
            stop: Default::default(),
            earliest: Default::default(),
            epoch: Default::default(),
            skipped: Default::default(),
            join: None,
        };

        let ready = worker.ready.clone();
        let stop = worker.stop.clone();
        let earliest = worker.earliest.clone();
        let epoch = worker.epoch.clone();
        let skipped = worker.skipped.clone();
        let textures: Vec<_> = slots
            .iter()
            .map(|s| (s.shared.clone(), s.free.clone()))
            .collect();
        let timers = if relay.is_none() {
            Timers::new(device)
        } else {
            None
        };
        worker.join = Some(std::thread::Builder::new().name("wgc-copy".into()).spawn(
            move || {
                let mut run = || -> Result<()> {
                    use windows::Win32::System::WinRT::*;
                    unsafe {
                        RoInitialize(RO_INIT_MULTITHREADED)?;
                    }
                    struct Resources(windows::Win32::Foundation::HANDLE);
                    impl Drop for Resources {
                        fn drop(&mut self) {
                            unsafe {
                                let _ = CloseHandle(self.0);
                                RoUninitialize();
                            }
                        }
                    }
                    let event = Resources(unsafe { CreateEventW(None, false, false, None)? });
                    let mut serial = 0;
                    while !stop.load(Ordering::Acquire) {
                        if arrived.recv_timeout(Duration::from_millis(10)).is_err() {
                            continue;
                        }
                        let frame_epoch = epoch.load(Ordering::Acquire);
                        let Some(frame) = inbox.lock().unwrap().frame.take() else {
                            continue;
                        };
                        let pts = frame.SystemRelativeTime()?.Duration as f64 / 10000.;
                        let min_pts = f64::from_bits(earliest.load(Ordering::Acquire));
                        if pts < min_pts {
                            frame.Close()?;
                            if min_pts.is_finite() {
                                skipped.fetch_add(1, Ordering::Relaxed);
                            }
                            continue;
                        }
                        if frame.ContentSize()? != size {
                            frame.Close()?;
                            anyhow::bail!("engine.resize");
                        }
                        let Some(slot) = textures.iter().position(|(_, free)| {
                            free.compare_exchange(true, false, Ordering::AcqRel, Ordering::Relaxed)
                                .is_ok()
                        }) else {
                            frame.Close()?;
                            inbox.lock().unwrap().replaced += 1;
                            continue;
                        };
                        let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                        let src: ID3D11Texture2D = unsafe { surface.GetInterface()? };
                        serial += 1;
                        let start = Instant::now();
                        let sample = timers.as_ref().filter(|_| serial % 8 == 1);
                        unsafe {
                            if let Some(q) = sample {
                                ctx.Begin(&q.0);
                                ctx.End(&q.1);
                            }
                            if let Some(link) = &mut relay {
                                link.send(
                                    &src,
                                    crop_box.as_ref().map(|b| b as *const D3D11_BOX),
                                    &ctx,
                                    slot,
                                    &textures[slot].0,
                                )
                                .context("engine.transfer")?;
                            } else if let Some(region) = &crop_box {
                                ctx.CopySubresourceRegion(
                                    &textures[slot].0,
                                    0,
                                    0,
                                    0,
                                    0,
                                    &src,
                                    0,
                                    Some(region),
                                );
                            } else {
                                ctx.CopyResource(&textures[slot].0, &src);
                            }
                            if let Some(q) = sample {
                                ctx.End(&q.2);
                                ctx.End(&q.0);
                            }
                            ctx.Signal(&fence, serial)?;
                            ctx.Flush();
                            frame.Close()?;
                            fence.SetEventOnCompletion(serial, event.0)?;
                            ensure!(
                                WaitForSingleObject(event.0, 2000) == WAIT_OBJECT_0,
                                "engine.timeout"
                            );
                            ensure!(fence.GetCompletedValue() != u64::MAX, "engine.lost");
                        }
                        if epoch.load(Ordering::Acquire) != frame_epoch {
                            textures[slot].1.store(true, Ordering::Release);
                            continue;
                        }
                        let copy = Ready {
                            slot,
                            pts,
                            elapsed: start.elapsed(),
                            gpu_ms: sample.and_then(|q| q.read(&ctx)),
                            epoch: frame_epoch,
                        };
                        // Only one completed copy can wait. A consumed slot belongs to D3D12 until its queue callback.
                        if let Some(Ok(old)) = ready.lock().unwrap().replace(Ok(copy)) {
                            textures[old.slot].1.store(true, Ordering::Release);
                            inbox.lock().unwrap().replaced += 1;
                        }
                        let _ = tx.try_send(());
                    }
                    Ok(())
                };
                if let Err(e) = run() {
                    *ready.lock().unwrap() = Some(Err(e));
                    let _ = tx.try_send(());
                }
            },
        )?);
        Ok(worker)
    }
}
impl Capture {
    pub fn pause_copy(&self, paused: bool) {
        if let Some(w) = &self.wgc {
            if paused {
                w.paused.store(true, Ordering::Release);
                w.worker.epoch.fetch_add(1, Ordering::AcqRel);
                w.worker
                    .earliest
                    .store(f64::INFINITY.to_bits(), Ordering::Release);
                if let Some(old) = w.latest.lock().unwrap().frame.take() {
                    let _ = old.Close();
                }
                let mut ready = w.worker.ready.lock().unwrap();
                if matches!(&*ready, Some(Ok(_)))
                    && let Some(Ok(old)) = ready.take()
                {
                    self.slots[old.slot].free.store(true, Ordering::Release);
                }
            } else {
                w.worker.epoch.fetch_add(1, Ordering::AcqRel);
                w.worker
                    .earliest
                    .store(self.earliest.to_bits(), Ordering::Release);
                w.paused.store(false, Ordering::Release);
            }
        }
    }
    pub fn sync_counters(&mut self) {
        if let Some(w) = &self.wgc {
            self.dropped = w.latest.lock().unwrap().replaced;
            self.throttled = w.worker.skipped.load(Ordering::Relaxed) as usize;
        }
    }
    pub(super) fn next_wgc(
        &mut self,
        paced: bool,
        before_select: impl FnOnce() -> Result<()>,
    ) -> Result<Option<f64>> {
        let w = self.wgc.as_ref().context("engine.unsupported")?;
        w.worker
            .earliest
            .store(self.earliest.to_bits(), Ordering::Relaxed);
        if w.worker
            .signal
            .recv_timeout(Duration::from_millis(if paced { 1 } else { 8 }))
            .is_err()
        {
            ensure!(
                !w.worker.join.as_ref().is_some_and(|j| j.is_finished()),
                "engine.capture"
            );
            return Ok(None);
        }
        // Leave the mailbox unlocked while the swapchain is busy. The worker can
        // replace a completed copy, even with only two shared texture slots.
        if w.worker.ready.lock().unwrap().is_none() {
            return Ok(None);
        }
        before_select()?;
        let Some(result) = w.worker.ready.lock().unwrap().take() else {
            return Ok(None);
        };
        let item = result?;
        if item.epoch != w.worker.epoch.load(Ordering::Acquire) {
            self.slots[item.slot].free.store(true, Ordering::Release);
            return Ok(None);
        }
        self.dropped = w.latest.lock().unwrap().replaced;
        self.throttled = w.worker.skipped.load(Ordering::Relaxed) as usize;
        self.current = item.slot;
        self.copy_time = item.elapsed;
        self.copy_gpu_ms = item.gpu_ms;
        Ok(Some(item.pts))
    }
}
impl Drop for Wgc {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        self.worker.stop.store(true, Ordering::Release);
        if let Some(join) = self.worker.join.take() {
            let _ = join.join();
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
