use anyhow::Result;
use flyhigh_engine::{
    Engine, TimedRun,
    pacer::*,
    stream::{Generated, Shown, Stream},
};
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Waker},
    time::Instant,
};

pub const INPUTS: usize = 8;
pub const OUTPUTS: usize = 6;
type Sample = (Stage, Pin<Box<dyn Future<Output = f64>>>);

pub struct Scheduler {
    pub detector: crate::render::guard::Detector,
    clock: Instant,
    _timer: TimerResolution,
    next_tick: f64,
    display_tick: bool,
    period: f64,
    monitor_hz: Option<f64>,
    target: f64,
    pacer: Pacer,
    samples: Vec<Sample>,
    previous: Option<usize>,
    input: [Option<(u32, f64)>; INPUTS],
    output: [Option<(u32, f64)>; OUTPUTS],
    serial: u32,
    probe: f64,
    probe_left: usize,
    still: u32,
    pub shed: bool,
    shed_phase: bool,
    measured: [f64; 2],
    pub cuts: usize,
    pub held: usize,
    pub dropped: usize,
    pub submitted: usize,
}

impl Scheduler {
    pub fn new(
        hz: Option<f64>,
        target: f64,
        responsive: bool,
        options: &crate::render::model::Options,
    ) -> Result<Self> {
        let fps_limit = hz.map_or(Some(target), |h| (target + 0.5 < h).then_some(target));
        let pacer = Pacer::new(&PacerOptions {
            mode: RateMode::Auto,
            max_factor: 4,
            fps_limit,
            min_present_interval_ms: 0.,
            low_latency: true,
            slice_pair: options.slice_pair,
            half_rate: if options.half_fast {
                HalfRate::Fast
            } else {
                HalfRate::Smooth
            },
            uneven_source: if options.even_source {
                UnevenSource::Even
            } else {
                UnevenSource::Fast
            },
            timestamps: if options.arrival {
                Timestamps::Arrival
            } else {
                Timestamps::Content
            },
            spread: if options.auto_spread {
                0.
            } else if responsive {
                0.65
            } else {
                1.0
            },
            compute_budget: 0.7,
            delay_floor_ms: 0.,
            // UnevenSource::Even bounds its stamped grid delay by delay_max_ms (FlyHigh #151).
            // A 24-30 FPS uneven source needs one frame interval plus pair/mid work (~45-65 ms).
            delay_max_ms: if options.even_source { 120. } else { 35. },
            motion_adaptive: false,
            mid_cost_seed_ms: 3.,
            queue_capacity: 6,
            ..Default::default()
        })?;
        Ok(Self {
            detector: Default::default(),
            clock: Instant::now(),
            _timer: TimerResolution(unsafe { timeBeginPeriod(1) == 0 }),
            next_tick: 0.,
            display_tick: false,
            monitor_hz: hz,
            target,
            period: 1000. / hz.unwrap_or(60.),
            pacer,
            samples: vec![],
            previous: None,
            input: [None; INPUTS],
            output: [None; OUTPUTS],
            serial: 0,
            probe: 0.,
            probe_left: 0,
            still: 0,
            shed: false,
            shed_phase: false,
            measured: [0.; 2],
            cuts: 0,
            held: 0,
            dropped: 0,
            submitted: 0,
        })
    }
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64() * 1000.
    }
    pub fn reset(&mut self) {
        self.next_tick = self.now();
        self.pacer.reset(self.next_tick);
        self.still = 0;
        self.measured = [0.; 2];
        self.previous = None;
        self.probe = 0.;
        self.probe_left = 0;
        self.input.fill(None);
        self.output.fill(None);
        self.samples.clear();
    }
    fn sample(&mut self, stage: Stage, run: Option<TimedRun>) {
        if let Some(run) = run {
            self.samples.push((stage, Box::pin(run.finish())));
        }
    }
    fn generate(&mut self, e: &Engine, s: &mut Stream, requests: Vec<Request>) -> Result<()> {
        for r in requests {
            if self.shed {
                self.shed_phase = !self.shed_phase;
            }
            if self.shed && self.shed_phase {
                self.pacer.skipped(r.id);
                continue;
            }
            let now = self.now();
            // Slot one belongs to camera warp. A generation ID makes expired references harmless.
            let slot = (0..OUTPUTS)
                .find(|&i| i != 1 && self.output[i].is_none_or(|(_, due)| due + self.period < now));
            let Some(slot) = slot.filter(|_| self.pacer.deadline_ms(r.id).is_none_or(|d| now <= d))
            else {
                self.pacer.skipped(r.id);
                continue;
            };
            let (result, run) = s.generate_timed(e.gpu(), r.t, slot)?;
            self.sample(Stage::Mid, run);
            if matches!(result, Generated::Written) {
                self.serial = self.serial.wrapping_add(1);
                self.output[slot] = Some((self.serial, r.due_ms));
                self.pacer
                    .generated(self.now(), r.id, Frame::Output(self.serial));
            } else {
                self.pacer.skipped(r.id);
            }
        }
        Ok(())
    }
    fn should_push(&mut self, now: f64, wanted: bool, motion: bool) -> bool {
        if wanted {
            self.probe_left = 0;
            self.probe = now + 1000.;
            return true;
        }
        if !motion {
            self.probe_left = 0;
            return false;
        }
        if now >= self.probe {
            // A single idle probe can include the GPU clock ramp. When a pair
            // exceeds a display tick, collect enough consecutive samples for
            // FlyHigh's rolling cost to discard a transient spike.
            let report = self.pacer.report();
            self.probe_left = if report.pair_cost_ms.max(report.mid_cost_ms) > self.period {
                costs::RollingCost::SPIKE_OVER_AFTER
            } else {
                0
            };
        } else if self.probe_left > 0 {
            self.probe_left -= 1;
        } else {
            return false;
        }
        self.probe = now + 1000.;
        true
    }
    pub fn source(
        &mut self,
        e: &Engine,
        s: &mut Stream,
        slot: usize,
        pts: f64,
        skipped: u32,
    ) -> Result<bool> {
        let gpu = e.gpu();
        self.detector.recycle()?;
        let mut kind = IntervalKind::Motion;
        let mut motion = None;
        if let Some(prev) = self.previous {
            if let Some(read) = s.classify(gpu, prev, slot)
                && let Some(result) =
                    self.detector
                        .resolve(gpu, read, std::time::Duration::from_micros(1500))?
            {
                self.still = if result.max == 0. {
                    self.still.saturating_add(1)
                } else {
                    0
                };
                kind = if self.still >= 5 {
                    IntervalKind::Hold
                } else {
                    result.kind
                };
                motion = Some(result.motion);
                self.cuts += usize::from(kind == IntervalKind::Cut);
                self.held += usize::from(kind == IntervalKind::Hold);
            }
        }
        let now = self.now();
        self.serial = self.serial.wrapping_add(1);
        self.input[slot] = Some((self.serial, pts));
        let flush = self.pacer.source_frame(
            now,
            SourceFrame {
                id: self.serial,
                pts_ms: pts,
                kind,
                motion,
                skipped,
            },
        );
        self.generate(e, s, flush)?;
        let wanted = self.pacer.wants_pair();
        s.set_pair_slices(if wanted { self.pacer.pair_slices() } else { 1 });
        if self.should_push(now, wanted, kind == IntervalKind::Motion) {
            let (push, run) = s.push_timed(gpu, slot, pts)?;
            self.sample(Stage::Pair, run);
            if push.stats_pending {
                s.resolve_stats(gpu)?;
            }
            // At 1x there are no scheduled middles to displace a cold-start
            // timing. Recheck only during an idle probe, without presenting it
            // or touching the warp slot or any queued output.
            if !wanted
                && push.interval.is_some()
                && self.pacer.report().mid_cost_ms > self.period
                && let Some(out) = (0..OUTPUTS).find(|&i| i != 1 && self.output[i].is_none())
            {
                let (_, mid) = s.generate_timed(gpu, 0.5, out)?;
                self.sample(Stage::Mid, mid);
            }
        } else {
            s.push_idle(gpu, slot, pts)?;
        }
        self.previous = Some(slot);
        if s.slices_left() == 0 {
            let requests = self.pacer.pair_ready(self.now());
            self.generate(e, s, requests)?;
        }
        Ok(wanted)
    }
    pub fn after_present(&mut self, e: &Engine, s: &mut Stream) -> Result<()> {
        if self.display_tick && s.slices_left() > 0 && s.slice() == 0 {
            let requests = self.pacer.pair_ready(self.now());
            self.generate(e, s, requests)?;
        }
        Ok(())
    }
    pub fn tick(&mut self, e: &Engine, s: &mut Stream) -> Result<Option<(Shown, Option<f64>)>> {
        let now = self.now();
        let mut cx = Context::from_waker(Waker::noop());
        self.samples.retain_mut(|(stage, f)| {
            if let std::task::Poll::Ready(ms) = f.as_mut().poll(&mut cx) {
                if ms.is_finite() && ms > 0. {
                    self.pacer.cost_sample(now, *stage, ms);
                    let index = usize::from(matches!(stage, Stage::Mid));
                    let old = self.measured[index];
                    self.measured[index] = if old == 0. { ms } else { 0.8 * old + 0.2 * ms };
                }
                false
            } else {
                true
            }
        });
        self.display_tick = now >= self.next_tick;
        let tick = if self.display_tick {
            self.next_tick += (((now - self.next_tick) / self.period).floor() + 1.) * self.period;
            self.pacer.display_tick(now)
        } else {
            self.pacer.poll(now)
        };
        self.dropped += tick.dropped as usize;
        let shown = tick.present.and_then(|p| match p.frame {
            Frame::Source(id) => self.input.iter().enumerate().find_map(|(i, v)| {
                v.filter(|(key, _)| *key == id)
                    .map(|(_, pts)| (Shown::Input(i), Some(pts)))
            }),
            Frame::Output(id) => self.output.iter_mut().enumerate().find_map(|(i, v)| {
                if v.is_some_and(|(key, _)| key == id) {
                    *v = Some((id, f64::INFINITY));
                    Some((Shown::Output(i), None))
                } else {
                    None
                }
            }),
        });
        if tick.present.is_some() && shown.is_none() {
            self.dropped += 1;
        }
        self.generate(e, s, tick.generate)?;
        // The caller submits the blit before the next tick or source upload.
        if let Some((Shown::Output(i), _)) = &shown {
            self.output[*i] = None;
        }
        Ok(shown)
    }
    fn effective_factor(r: &PacerReport) -> u32 {
        let source_hz = r
            .source_hz
            .unwrap_or_else(|| 1000. / r.source_interval_ms.max(1.));
        if r.plan
            .as_ref()
            .and_then(|p| p.output_hz)
            .is_some_and(|out| !source::target_needs_interpolation(source_hz, out))
        {
            1
        } else {
            r.factor
        }
    }
    pub fn factor(&self) -> u64 {
        Self::effective_factor(&self.pacer.report()) as u64
    }
    pub fn load(&self) -> (f64, f64, f64) {
        let r = self.pacer.report();
        let src = r
            .source_hz
            .unwrap_or_else(|| 1000. / r.source_interval_ms.max(1.));
        (self.measured[0], self.measured[1], src)
    }
    pub fn stats(&self) -> serde_json::Value {
        let r = self.pacer.report();
        let factor = Self::effective_factor(&r);
        let opts = self.pacer.options();
        let source_hz = r
            .source_hz
            .unwrap_or_else(|| 1000. / r.source_interval_ms.max(1.));
        let display_hz = if r.display_ready {
            r.display.display_hz
        } else {
            self.monitor_hz.unwrap_or(r.display.display_hz)
        };
        let display_cap = if r.display_ready {
            r.display.capacity_hz
        } else {
            self.monitor_hz.unwrap_or(r.display.capacity_hz)
        };
        let cap = display_cap.min(self.target);
        let budget = source::auto_display_budget_hz(source_hz, cap, opts.display_headroom);
        let queue_capacity_hz = opts.queue_capacity as f64 * 1000. / r.delay_ms.max(16.);
        let penalty = r.penalty.max(r.strain_penalty);
        let reason = if !r.source_ready {
            "measuring"
        } else if source::cap_factor_for_display(2, source_hz, source_hz, budget) < 2 {
            if self.target < display_hz {
                "target"
            } else {
                "display"
            }
        } else if queue_capacity_hz < source_hz * 2. {
            "queue"
        } else if penalty > 0 {
            "pressure"
        } else if r.pair_cost_ms + r.mid_cost_ms > 1100. / source_hz.max(1.) {
            "gpu"
        } else if factor <= 1 {
            "settling"
        } else {
            "active"
        };
        serde_json::json!({
            "display_ms":r.display_ready.then_some(r.display_floor_ms),
            "monitor_hz":self.monitor_hz,"capacity_hz":cap,"policy_source_hz":source_hz,
            "reason":reason,"pressure":r.pressure,"source_ms":r.source_interval_ms,
            "penalty":penalty,"held":self.held,"dropped":self.dropped,"submitted":self.submitted,
            "factor":factor,"pair_ms":r.pair_cost_ms,"mid_ms":r.mid_cost_ms,"delay_ms":r.delay_ms
        })
    }
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}
struct TimerResolution(bool);
impl Drop for TimerResolution {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}

#[test]
fn irregular_ticks_use_monitor_until_confirmed() {
    let mut scheduler = Scheduler::new(
        Some(144.),
        120.,
        false,
        &crate::render::model::Options::parse(&serde_json::json!({})),
    )
    .unwrap();
    for t in [0., 5., 26., 32., 55., 62., 85.] {
        scheduler.pacer.display_tick(t);
    }
    assert!(scheduler.stats()["display_ms"].is_null());
    assert_eq!(scheduler.stats()["capacity_hz"].as_f64(), Some(120.));
    for i in 1..80 {
        scheduler.pacer.display_tick(85. + i as f64 * 1000. / 60.);
    }
    assert!(scheduler.pacer.report().display_ready);
    assert!((scheduler.stats()["capacity_hz"].as_f64().unwrap() - 60.).abs() < 1.);
}

#[test]
fn source_above_target_passes_through_without_dropping_frames() {
    let opts = crate::render::model::Options::parse(&serde_json::json!({}));
    let mut scheduler = Scheduler::new(Some(120.), 60., false, &opts).unwrap();
    let tick_ms = 1000. / 120.;
    let src_ms = 1000. / 64.;
    let mut next_tick = 0.;
    let mut next_src = 0.;
    let mut id = 0u32;
    let mut presented = 0usize;
    let mut total_dropped = 0u32;
    let mut t = 0.;
    while t < 2000. {
        if next_src <= next_tick {
            t = next_src;
            next_src += src_ms;
            id += 1;
            let _ = scheduler.pacer.source_frame(
                t,
                SourceFrame {
                    id,
                    pts_ms: t,
                    kind: IntervalKind::Motion,
                    motion: Some(0.1),
                    skipped: 0,
                },
            );
            let tick = scheduler.pacer.poll(t);
            if t >= 500. {
                presented += usize::from(tick.present.is_some());
                total_dropped += tick.dropped;
            }
        } else {
            t = next_tick;
            next_tick += tick_ms;
            let tick = scheduler.pacer.display_tick(t);
            if t >= 500. {
                presented += usize::from(tick.present.is_some());
                total_dropped += tick.dropped;
            }
        }
    }
    assert_eq!(scheduler.factor(), 1);
    assert_eq!(scheduler.stats()["capacity_hz"].as_f64(), Some(60.));
    assert_eq!(total_dropped, 0);
    assert!(presented >= 90, "expected ~96 frames in 1.5s at 64 FPS, got {presented}");
}

#[test]
fn advanced_pacing_options_are_independent() {
    let o = crate::render::model::Options::parse(&serde_json::json!({
        "slice_pair":true, "auto_spread":true, "arrival":true, "even_source":true, "half_fast":true
    }));
    let s = Scheduler::new(Some(144.), 120., true, &o).unwrap();
    let p = s.pacer.options();
    assert!(p.slice_pair);
    assert_eq!(p.half_rate, HalfRate::Fast);
    assert_eq!(p.uneven_source, UnevenSource::Even);
    assert_eq!(p.timestamps, Timestamps::Arrival);
    assert_eq!(p.spread, 0.);
    assert_eq!(p.delay_max_ms, 120.);
    let fast = Scheduler::new(
        Some(144.),
        120.,
        true,
        &crate::render::model::Options::parse(&serde_json::json!({})),
    )
    .unwrap();
    assert_eq!(fast.pacer.options().delay_max_ms, 35.);
}

#[test]
#[ignore = "requires a GPU with DX12"]
fn gpu_pair_slices_advance_only_on_display_ticks() -> Result<()> {
    let e = Engine::new(&flyhigh_engine::EngineOptions {
        backend: Some(wgpu::Backends::DX12),
        dxc_path: Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug")),
        ..Default::default()
    })?;
    let model = flyhigh_engine::Model::from_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/flyhigh/models/flyhighfg2"),
    )?;
    let opt = crate::render::model::Options::parse(&serde_json::json!({"slice_pair":true}));
    let mut scheduler = Scheduler::new(Some(144.), 144., false, &opt)?;
    let mut session = flyhigh_engine::SessionOptions::new(640, 360);
    session.fast_render = true;
    session.linear_t = true;
    session.k = 1;
    let mut stream = Stream::open(&e, &model, &session, &Default::default())?;
    stream.set_pair_slices(3);
    stream.push(e.gpu(), 0, 0.)?;
    let (_, run) = stream.push_timed(e.gpu(), 1, 40.)?;
    let pending = stream.slices_left();
    assert!(pending > 0);
    scheduler.after_present(&e, &mut stream)?;
    assert_eq!(stream.slices_left(), pending);
    for left in (0..pending).rev() {
        scheduler.display_tick = true;
        scheduler.after_present(&e, &mut stream)?;
        assert_eq!(stream.slices_left(), left);
    }
    if let Some(run) = run {
        assert!(run.block(e.gpu()).is_finite());
    }
    assert_eq!(stream.generate(e.gpu(), 0.5, 0)?, Generated::Written);
    assert_eq!(stream.counters().pairs_sliced, 1);
    Ok(())
}

#[test]
fn costly_pair_probe_is_bounded_and_stops_on_hold() {
    let opts = crate::render::model::Options::parse(&serde_json::json!({}));
    let mut s = Scheduler::new(Some(120.), 120., false, &opts).unwrap();
    assert!(s.pacer.cost_sample(2000., Stage::Pair, 40.));
    assert!(s.should_push(2000., false, true));
    for n in 1..=3 {
        assert!(s.should_push(2000. + 40. * n as f64, false, true));
    }
    assert!(!s.should_push(2160., false, true));
    assert!(s.should_push(3200., false, true));
    assert!(!s.should_push(3240., false, false));
    assert!(!s.should_push(3280., false, true));
}
