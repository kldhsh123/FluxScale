pub(super) struct Budget {
    credit_frames: f64,
    budget_factor: usize,
    stable: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            credit_frames: 0.,
            budget_factor: 4,
            stable: 0,
        }
    }
}
impl Budget {
    pub(super) fn choose(&mut self, dt: f64, target: f64) -> usize {
        let Self {
            credit_frames,
            budget_factor,
            ..
        } = self;
        // Carry fractional frame demand across intervals without building a backlog.
        let n = {
            if !(1.0..=150.).contains(&dt) {
                *credit_frames = 0.;
                1
            } else {
                *credit_frames += (target * dt / 1000. - 1.).clamp(0., 3.);
                let extra = credit_frames.floor() as usize;
                *credit_frames -= extra as f64;
                (1 + extra).min(*budget_factor)
            }
        };
        n
    }
    pub(super) fn account(&mut self, cost: f64, dt: f64, produced: usize) {
        if produced == 0 {
            return;
        }
        if cost > dt.clamp(8., 50.) {
            self.budget_factor = produced.max(2);
            // Guard owns cooldown. Here only reduce the number of phases.
            self.stable = 0;
        } else {
            self.stable += 1;
            if self.stable >= 15 {
                self.budget_factor = (self.budget_factor + 1).min(4);
                self.stable = 0;
            }
        }
    }
}
#[test]
fn reduce_phases_without_second_cooldown() {
    let mut b = Budget::default();
    assert_eq!(b.choose(25., 120.), 3);
    b.account(40., 25., 2);
    assert_eq!(b.choose(25., 120.), 2);
    b.account(50., 25., 0);
    assert_eq!(b.choose(25., 120.), 2);
}

// Keep a midpoint available for the normal deadline guard. Eliminate extra
// phases first, otherwise a slow interval creates even more GPU work.
pub(super) fn fit(n: usize, period: f64, pair: f64, mid: f64) -> usize {
    if n <= 2 || pair <= 0. || mid <= 0. {
        return n;
    }
    let extra = ((period * 0.9 - pair) / mid).floor().clamp(1., 3.) as usize;
    n.min(1 + extra)
}
#[test]
fn measured_budget_limits_extra_phases() {
    assert_eq!(fit(4, 27., 36.8, 15.9), 2);
    assert_eq!(fit(4, 25., 10., 6.), 3);
    assert_eq!(fit(4, 25., 5., 2.), 4);
    assert_eq!(fit(1, 25., 5., 2.), 1);
    assert_eq!(fit(4, 25., 0., 0.), 4);
}
