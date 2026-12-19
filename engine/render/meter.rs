use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    task::{Context, Waker},
    time::Instant,
};
type Pending = Pin<Box<dyn Future<Output = f64>>>;
#[derive(Default)]
pub(super) struct Meter {
    pending: Vec<(usize, Pending)>,
    pub ms: [f64; 2],
    extra_ms: f64,
    last: Option<Instant>,
    intervals: VecDeque<f64>,
}
impl Meter {
    pub fn reset_gpu(&mut self) {
        self.pending.clear();
        self.ms = [0.; 2];
        self.extra_ms = 0.;
    }
    pub fn add(&mut self, stage: usize, run: Option<flyhigh_engine::TimedRun>) {
        if let Some(r) = run {
            self.pending.push((stage, Box::pin(r.finish())));
        }
    }
    pub fn poll(&mut self) {
        let mut cx = Context::from_waker(Waker::noop());
        self.pending.retain_mut(|(i, f)| {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                if v.is_finite() && v > 0. {
                    let sample = if *i == 2 { &mut self.extra_ms } else { &mut self.ms[*i] };
                    *sample = if *sample == 0. { v } else { *sample * 0.8 + v * 0.2 };
                }
                false
            } else {
                true
            }
        });
    }
    pub fn phase_cost(&self, first: f64, phases: f64) -> f64 {
        let extra = if self.extra_ms > 0. { self.extra_ms } else { first };
        first + extra * (phases - 1.).max(0.)
    }
    pub fn sample(&self) -> bool {
        self.pending.len() < 6
    }
    pub fn submit(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            if self.intervals.len() == 240 {
                self.intervals.pop_front();
            }
            self.intervals.push_back((now - last).as_secs_f64() * 1000.);
        }
    }
    pub fn summary(&self) -> (Option<f64>, Option<f64>) {
        let mut v: Vec<_> = self.intervals.iter().copied().collect();
        if v.is_empty() {
            return (None, None);
        }
        let avg = v.iter().sum::<f64>() / v.len() as f64;
        if v.len() < 100 {
            return (Some(avg), None);
        }
        v.sort_by(|a, b| b.total_cmp(a));
        let n = v.len().div_ceil(100);
        (
            Some(avg),
            Some(1000. * n as f64 / v[..n].iter().sum::<f64>()),
        )
    }
}
#[derive(Default)]
pub(super) struct Governor {
    pub low_res: bool,
    hot: u8,
    cool: u8,
    wait: u8,
    pub shed: bool,
}
impl Governor {
    // One observation per second. Upgrades need sustained headroom and a longer cooldown.
    pub fn step(&mut self, h: u32, size: u64, load: f64) -> Option<u64> {
        if self.low_res && load >= 1.5 && load.is_finite() && self.wait == 0 && size > 128 {
            self.hot = 0;
            self.cool = 0;
            self.wait = 2;
            return Some(if size > 288 { 192 } else { 128 });
        }
        if self.wait > 0 {
            self.wait -= 1;
            return None;
        }
        if !load.is_finite() || load <= 0. {
            self.hot = 0;
            self.cool = 0;
            return None;
        }
        self.hot = if load > 0.82 { self.hot + 1 } else { 0 };
        self.cool = if load < 0.34 { self.cool + 1 } else { 0 };
        let next = if self.hot >= 3 {
            self.hot = 0;
            match size {
                800 => 600,
                600 => 480,
                480 => 360,
                360 if self.low_res => 288,
                288 => 240,
                240 => 192,
                192 if self.low_res => 128,
                _ => {
                    self.shed = true;
                    return None;
                }
            }
        } else if self.cool >= 12 {
            self.cool = 0;
            if self.shed {
                self.shed = false;
                return None;
            }
            match size {
                128 if self.low_res && h >= 192 => 192,
                192 if h >= 240 => 240,
                240 if h >= 288 => 288,
                288 if h >= 360 => 360,
                360 if h >= 480 => 480,
                480 if h >= 600 => 600,
                600 if h >= 800 => 800,
                _ => return None,
            }
        } else {
            return None;
        };
        self.wait = 5;
        Some(next)
    }
}
#[test]
fn game_overload_skips_intermediate_rebuilds() {
    let mut gov = Governor::default();
    gov.low_res = true;
    assert_eq!(gov.step(1080, 288, (18.8 + 32.4) * 30. / 1000.), Some(128));
    assert_eq!(gov.step(1080, 128, 1.6), None);
}

#[test]
fn sustained_load_and_recovery() {
    let mut g = Governor::default();
    assert_eq!(g.step(1080, 480, 1.), None);
    g.step(1080, 480, 1.);
    assert_eq!(g.step(1080, 480, 1.), Some(360));
    for _ in 0..16 {
        assert_eq!(g.step(1080, 360, 0.2), None);
    }
    assert_eq!(g.step(1080, 360, 0.2), Some(480));
}
#[test]
fn slowest_percent() {
    let mut m = Meter::default();
    m.intervals.extend([10.; 99]);
    assert!(m.summary().1.is_none());
    m.intervals.push_back(50.);
    assert_eq!(m.summary().1, Some(20.));
}

#[test]
fn lower_motion_resolution_before_shedding() {
    let mut gov = Governor::default();
    gov.low_res = true;
    for (from, to) in [(360, 288), (288, 240), (240, 192)] {
        assert_eq!((0..8).find_map(|_| gov.step(1080, from, 1.0)), Some(to));
        assert!(!gov.shed);
    }
}

#[test]
fn shared_motion_is_charged_once_per_pair() {
    let mut meter = Meter::default();
    meter.extra_ms = 2.;
    assert_eq!(meter.phase_cost(14., 3.), 18.);
    assert_eq!(meter.phase_cost(14., 1.), 14.);
    meter.reset_gpu();
    assert_eq!(meter.phase_cost(14., 3.), 42.);
}
