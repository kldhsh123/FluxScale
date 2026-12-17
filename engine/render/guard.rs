use anyhow::Result;
use flyhigh_engine::{Gpu, gpu::readback::Readback, stream::Classification};
use std::time::{Duration, Instant};

// Keep late maps alive until their staging buffers can be recycled. Never apply a
// classification to a different pair, including after a pause or a resize.
#[derive(Default)]
pub(crate) struct Detector {
    late: Vec<Readback<Classification>>,
    pub wait: Duration,
    pub missed: usize,
}
impl Detector {
    pub fn resolve(
        &mut self,
        gpu: &Gpu,
        mut read: Readback<Classification>,
        budget: Duration,
    ) -> Result<Option<Classification>> {
        let start = Instant::now();
        loop {
            gpu.device.poll(wgpu::PollType::Poll)?;
            match read.try_finish() {
                Ok(result) => {
                    self.wait += start.elapsed();
                    return result.map(Some);
                }
                Err(r) => read = r,
            }
            if start.elapsed() >= budget {
                self.wait += start.elapsed();
                self.missed += 1;
                self.late.push(read);
                return Ok(None);
            }
            std::thread::yield_now();
        }
    }
    pub fn recycle(&mut self) -> Result<()> {
        for i in (0..self.late.len()).rev() {
            let item = self.late.swap_remove(i);
            match item.try_finish() {
                Ok(v) => {
                    v?;
                }
                Err(r) => {
                    self.late.push(r);
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Guard {
    period: f64,
    cooldown: u32,
    strikes: u32,
    pub bypassed: usize,
}
impl Guard {
    pub fn reset_timing(&mut self) {
        *self = Self {
            bypassed: self.bypassed,
            ..Self::default()
        };
    }
    pub fn period(&mut self, dt: f64, dropped: usize) -> f64 {
        if (2.0..=150.).contains(&dt) {
            let v = (dt / (1 + dropped.min(8)) as f64).clamp(6., 80.);
            self.period = if self.period == 0. {
                v
            } else {
                self.period * 0.8 + v * 0.2
            };
        }
        self.period.max(8.)
    }
    pub fn cooling(&self) -> bool {
        self.cooldown > 0
    }
    pub fn skip(&mut self, age: f64) -> bool {
        let skip = self.cooldown > 0 || (self.period > 0. && age > self.period * 0.95);
        self.cooldown = self.cooldown.saturating_sub(1);
        if skip {
            self.bypassed += 1;
        }
        skip
    }
    pub fn account(&mut self, cost: f64, age: f64, surface: f64, gpu_ms: f64) {
        let period = self.period.max(8.);
        if cost > period * 1.15 || cost + age > period * 1.55 || surface > period * 0.9 {
            self.strikes = (self.strikes + 1).min(4);
            // Probe again within five real frames, even after several slow presents.
            // A single slow present need not penalize the next timely capture.
            let headroom = gpu_ms > 0. && gpu_ms <= period * 0.8;
            self.cooldown = if headroom && cost < period * 1.5 && surface < period * 1.5 {
                self.strikes - 1
            } else {
                self.strikes
            };
        } else {
            self.strikes = self.strikes.saturating_sub(1);
        }
    }
}
#[test]
fn overload_preserves_sources_and_retries() {
    let mut g = Guard::default();
    assert_eq!(g.period(75., 2), 25.);
    assert!(g.skip(31.));
    for misses in [1, 2, 3, 4, 4] {
        g.account(50., 12., 30., 0.);
        for _ in 0..misses {
            assert!(g.skip(1.));
        }
        assert!(!g.skip(1.));
    }
    for _ in 0..8 {
        g.account(6., 1., 1., 0.);
    }
    assert_eq!(g.strikes, 0);
}

#[derive(Default)]
pub(super) struct PassThrough {
    remaining: u32,
    clean: u8,
    probe: bool,
    pub in_bypass: bool,
}
impl PassThrough {
    pub fn resume(&mut self) -> (bool, bool) {
        let warmup = std::mem::take(&mut self.in_bypass);
        let probe = std::mem::replace(&mut self.probe, warmup);
        (warmup, probe)
    }
    pub fn stall(&mut self) {
        self.remaining = 12;
        self.clean = 0;
    }
    pub fn direct(&mut self, wait: f64, age: f64, dt: f64, lost: usize) -> bool {
        // A stream reset requires two consecutive inputs. Never let later stalls
        // extend a drain or interrupt the first pair after it.
        if self.probe || self.in_bypass && self.remaining == 0 {
            return false;
        }
        if self.remaining == 0 && (wait > 45. || (lost > 0 && age > 35. && dt > 45.)) {
            self.stall();
        }
        if self.remaining == 0 {
            return false;
        }
        // Two timely source frames let a transient stall recover early.
        if lost == 0 && (2.0..=45.).contains(&dt) && age.max(wait) < dt.min(22.) {
            self.clean += 1;
            if self.clean >= 2 && self.in_bypass {
                self.remaining = 0;
                return false;
            }
        } else {
            self.clean = 0;
        }
        self.remaining -= 1;
        true
    }
}
#[test]
fn severe_stall_drains_then_restarts() {
    let mut p = PassThrough::default();
    assert!(!p.direct(1., 1., 17., 0));
    assert!(p.direct(80., 2., 56., 2));
    p.in_bypass = true;
    assert!(p.direct(1., 1., 17., 0));
    assert!(!p.direct(1., 1., 17., 0));
    assert_eq!(p.resume(), (true, false));
    assert!(!p.direct(60., 1., 17., 0));
    assert_eq!(p.resume(), (false, true));
}

#[test]
fn recovery_keeps_interval_overload_count() {
    let mut g = Guard::default();
    g.period(17., 0);
    assert!(g.skip(30.));
    g.reset_timing();
    assert_eq!(g.bypassed, 1);
    assert!(!g.skip(30.));
}

#[test]
fn repeated_stalls_allow_one_complete_recovery_pair() {
    let mut p = PassThrough::default();
    for _ in 0..4 {
        for _ in 0..12 {
            assert!(p.direct(31.9, 73.6, 76.9, 3));
            p.in_bypass = true;
        }
        assert!(!p.direct(64.1, 73.6, 76.9, 3));
        assert_eq!(p.resume(), (true, false));
        assert!(!p.direct(64.1, 73.6, 76.9, 3));
        assert_eq!(p.resume(), (false, true));
    }
}

#[test]
fn brief_present_spike_with_gpu_headroom() {
    let mut guard = Guard::default();
    guard.period(16.67, 0);
    guard.account(18., 8.7, 16., 6.8 + 4.8);
    assert!(!guard.skip(8.7));
    guard.account(18., 8.7, 16., 11.6);
    assert!(guard.skip(8.7));
    assert!(!guard.skip(8.7));
    guard.account(40., 8.7, 32., 11.6);
    assert!(guard.skip(8.7));
}
