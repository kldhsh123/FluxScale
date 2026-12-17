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
    still: u32,
    pub shed: bool,
    shed_phase: bool,
    measured: [f64; 2],
    pub cuts: usize,
    pub held: usize,
    pub dropped: usize,
    pub submitted: usize,
    pub delay: f64,
    pub originals: usize,
}

impl Scheduler {
    pub fn new(hz: Option<f64>, target: f64, responsive: bool) -> Result<Self> {
        let mut pacer = Pacer::new(&PacerOptions {
            mode: RateMode::Auto,
            max_factor: 4,
            min_present_interval_ms: 1000. / hz.map_or(target, |h| h.min(target)),
            low_latency: true,
            spread: if responsive { 0.65 } else { 1.0 },
            compute_budget: 0.7,
            delay_floor_ms: 0.,
            delay_max_ms: 35.,
            motion_adaptive: false,
            mid_cost_seed_ms: 3.,
            queue_capacity: 6,
            ..Default::default()
        })?;
        if let Some(hz) = hz {
            pacer.set_host_period(1000. / hz);
        }
        Ok(Self {
            detector: Default::default(),
            clock: Instant::now(),
            _timer: TimerResolution(unsafe { timeBeginPeriod(1) == 0 }),
            next_tick: 0.,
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
            still: 0,
            shed: false,
            shed_phase: false,
            measured: [0.; 2],
            cuts: 0,
            held: 0,
            dropped: 0,
            submitted: 0,
            delay: 0.,
            originals: 0,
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
        if let Some(hz) = self.monitor_hz {
            self.pacer.set_host_period(1000. / hz);
        }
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
        if wanted || (kind == IntervalKind::Motion && now >= self.probe) {
            let (push, run) = s.push_timed(gpu, slot, pts)?;
            self.sample(Stage::Pair, run);
            if push.stats_pending {
                s.resolve_stats(gpu)?;
            }
            self.probe = now + 1000.;
        } else {
            s.push_idle(gpu, slot, pts)?;
        }
        self.previous = Some(slot);
        let requests = self.pacer.pair_ready(self.now());
        self.generate(e, s, requests)?;
        Ok(wanted)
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
        let tick = if now >= self.next_tick {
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
    pub fn factor(&self) -> u64 {
        self.pacer.factor() as u64
    }
    pub fn load(&self) -> (f64, f64, f64) {
        let a = self.pacer.auto_inputs();
        (self.measured[0], self.measured[1], a.source_hz)
    }
    pub fn stats(&self) -> serde_json::Value {
        let r = self.pacer.report();
        let a = self.pacer.auto_inputs();
        let budget = source::auto_display_budget_hz(a.source_hz, a.display_capacity_hz, a.headroom);
        let reason = if !r.source_ready {
            "measuring"
        } else if source::cap_factor_for_display(2, a.source_hz, a.source_hz, budget) < 2 {
            if self.target < a.display_hz {
                "target"
            } else {
                "display"
            }
        } else if a.queue_capacity_hz < a.source_hz * 2. {
            "queue"
        } else if a.penalty > 0 {
            "pressure"
        } else if a.pair_cost_ms + a.mid_cost_ms > 1100. / a.source_hz.max(1.) {
            "gpu"
        } else if r.factor <= 1 {
            "settling"
        } else {
            "active"
        };
        serde_json::json!({
            "display_ms":r.display_ready.then_some(r.display_floor_ms),
            "monitor_hz":self.monitor_hz,"capacity_hz":a.display_capacity_hz,"policy_source_hz":a.source_hz,
            "reason":reason,"pressure":r.pressure,"source_ms":r.source_interval_ms,
            "penalty":a.penalty,"held":self.held,"dropped":self.dropped,"submitted":self.submitted,
            "factor":r.factor,"pair_ms":r.pair_cost_ms,"mid_ms":r.mid_cost_ms,"delay_ms":r.delay_ms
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
    let mut scheduler = Scheduler::new(Some(144.), 120., false).unwrap();
    for t in [0., 5., 26., 32., 55., 62., 85.] {
        scheduler.pacer.display_tick(t);
    }
    assert!(scheduler.stats()["display_ms"].is_null());
    assert_eq!(scheduler.pacer.auto_inputs().display_capacity_hz, 120.);
    for i in 1..80 {
        scheduler.pacer.display_tick(85. + i as f64 * 1000. / 60.);
    }
    assert!(scheduler.pacer.report().display_ready);
    assert!((scheduler.pacer.auto_inputs().display_capacity_hz - 60.).abs() < 1.);
}
