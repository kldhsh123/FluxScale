use super::*;
pub(super) struct Stutters {
    pub count: usize,
    pub suppressed: usize,
    last: Instant,
}
impl Default for Stutters {
    fn default() -> Self {
        Self {
            count: 0,
            suppressed: 0,
            last: Instant::now() - Duration::from_secs(1),
        }
    }
}
impl Stutters {
    pub(super) fn surface(&mut self, frames: usize, surf_ms: f64) {
        if surf_ms > 20. {
            self.count += 1;
            if self.last.elapsed() >= Duration::from_millis(250) {
                eprintln!(
                    "[stutter] reason=surface frame={frames} surface={surf_ms:.1}ms paced=true suppressed={}",
                    self.suppressed
                );
                self.suppressed = 0;
                self.last = Instant::now();
            } else {
                self.suppressed += 1;
            }
        }
    }
    pub(super) fn record(
        &mut self,
        frame: &FrameCost,
        work_cost: f64,
        surf_ms: f64,
        is_reset: bool,
    ) {
        let FrameCost {
            frames,
            dt,
            has_prev,
            age,
            copy,
            dropped_delta,
            paced,
        } = *frame;
        let mut reasons: [&str; 6] = [""; 6];
        let mut n = 0;
        if is_reset {
            reasons[n] = "reset";
            n += 1;
        } else if has_prev && dt > 50. {
            reasons[n] = "gap";
            n += 1;
        }
        if age > 25. {
            reasons[n] = "capture";
            n += 1;
        }
        if work_cost > 35. {
            reasons[n] = "work";
            n += 1;
        }
        if surf_ms > 20. {
            reasons[n] = "surface";
            n += 1;
        }
        if dropped_delta > 0 {
            reasons[n] = "drop";
            n += 1;
        }
        if n == 0 {
            return;
        }
        self.count += 1;
        if is_reset || self.last.elapsed() >= Duration::from_millis(250) {
            let reason = reasons[..n].join("+");
            let dt_val = if has_prev { dt } else { 0. };
            eprintln!(
                "[stutter] reason={reason} frame={frames} dt={dt_val:.1}ms capture={age:.1}ms(queue={:.1}ms,copy={copy:.1}ms) work={work_cost:.1}ms surface={surf_ms:.1}ms dropped={dropped_delta} paced={paced} suppressed={}",
                (age - copy).max(0.),
                self.suppressed
            );
            self.suppressed = 0;
            self.last = Instant::now();
        } else {
            self.suppressed += 1;
        }
    }
}
pub(super) struct FrameCost {
    pub frames: usize,
    pub dt: f64,
    pub has_prev: bool,
    pub age: f64,
    pub copy: f64,
    pub dropped_delta: usize,
    pub paced: bool,
}
pub(super) fn surface_stats(samples: &mut Vec<Duration>) -> (f64, f64, f64) {
    samples.sort_unstable();
    let surface_ms = samples.iter().sum::<Duration>().as_secs_f64() * 1000.;
    let p95 = samples
        .get((samples.len() * 95).div_ceil(100).saturating_sub(1))
        .map_or(0., |d| (d.as_secs_f64() * 10000.).round() / 10.);
    let max_surface = samples
        .last()
        .map_or(0., |d| (d.as_secs_f64() * 10000.).round() / 10.);
    samples.clear();
    (surface_ms, p95, max_surface)
}

#[derive(Default)]
pub(super) struct Reasons {
    pub drain: usize,
    pub cooldown: usize,
    pub late: usize,
    pub target: usize,
    pub shed: usize,
    pub cut: usize,
    pub deadline: usize,
    pub no_pair: usize,
    pub pacer: usize,
    pub success: usize,
}
impl Reasons {
    pub fn total(&self) -> usize {
        self.drain
            + self.cooldown
            + self.late
            + self.target
            + self.shed
            + self.cut
            + self.deadline
            + self.no_pair
            + self.pacer
    }
    pub fn report(&self) -> serde_json::Value {
        json!({"drain":self.drain,"cooldown":self.cooldown,"late":self.late,"target":self.target,"shed":self.shed,"cut":self.cut,"deadline":self.deadline,"no_pair":self.no_pair,"pacer":self.pacer})
    }
}

#[derive(Default)]
pub(super) struct TimingWindow {
    pub capture_ms: f64,
    pub queue_ms: f64,
    pub valid_capture: usize,
    pub invalid_capture: usize,
    pub max_capture_ms: f64,
    pub delay_ms: f64,
    pub valid_delay: usize,
    pub invalid_delay: usize,
    pub copy_ms: f64,
    pub pacing_ms: f64,
    pub work_ms: f64,
    pub max_work_ms: f64,
}
impl TimingWindow {
    pub fn record_capture(&mut self, raw_age: f64, copy: f64) -> f64 {
        self.copy_ms += copy;
        if raw_age < 0. {
            self.invalid_capture += 1;
            0.
        } else {
            self.capture_ms += raw_age;
            self.queue_ms += (raw_age - copy).max(0.);
            self.valid_capture += 1;
            self.max_capture_ms = self.max_capture_ms.max(raw_age);
            raw_age
        }
    }
    pub fn record_delay(&mut self, raw_delay: f64) {
        if raw_delay < 0. {
            self.invalid_delay += 1;
        } else {
            self.delay_ms += raw_delay;
            self.valid_delay += 1;
        }
    }
    pub fn record_work(&mut self, cost: f64) {
        self.work_ms += cost;
        self.max_work_ms = self.max_work_ms.max(cost);
    }
    pub fn capture_avg(&self) -> Option<f64> {
        (self.valid_capture > 0)
            .then(|| (self.capture_ms * 10. / self.valid_capture as f64).round() / 10.)
    }
    pub fn queue_avg(&self) -> Option<f64> {
        (self.valid_capture > 0)
            .then(|| (self.queue_ms * 10. / self.valid_capture as f64).round() / 10.)
    }
    pub fn max_capture(&self) -> Option<f64> {
        (self.valid_capture > 0).then(|| (self.max_capture_ms * 10.).round() / 10.)
    }
    pub fn delay_avg(&self) -> Option<f64> {
        (self.valid_delay > 0)
            .then(|| (self.delay_ms * 10. / self.valid_delay as f64).round() / 10.)
    }
}

#[test]
fn negative_timestamps_are_excluded_from_averages() {
    let mut t = TimingWindow::default();
    assert_eq!(t.record_capture(-3.5, 0.4), 0.);
    assert_eq!(t.invalid_capture, 1);
    assert_eq!(t.capture_avg(), None);
    assert_eq!(t.queue_avg(), None);
    assert_eq!(t.max_capture(), None);

    assert_eq!(t.record_capture(2.4, 0.4), 2.4);
    assert_eq!(t.valid_capture, 1);
    assert_eq!(t.capture_avg(), Some(2.4));
    assert_eq!(t.queue_avg(), Some(2.0));
    assert_eq!(t.max_capture(), Some(2.4));

    t.record_delay(-1.2);
    assert_eq!(t.invalid_delay, 1);
    assert_eq!(t.delay_avg(), None);

    t.record_delay(5.6);
    assert_eq!(t.valid_delay, 1);
    assert_eq!(t.delay_avg(), Some(5.6));

    t.record_work(1.25);
    assert!((t.work_ms - 1.25).abs() < 1e-9);
    assert!((t.max_work_ms - 1.25).abs() < 1e-9);
}
