use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    Win32::System::Performance::*,
    core::{PCWSTR, w},
};

#[derive(Clone, Copy, Default)]
pub(super) struct Usage {
    pub game: Option<f64>,
    pub busy: Option<f64>,
    pub dedicated: Option<f64>,
    pub capacity: Option<u64>,
}
impl Usage {
    pub fn pressure(self) -> (bool, bool) {
        (
            self.busy.is_some_and(|v| v >= 95.),
            self.dedicated
                .zip(self.capacity)
                .is_some_and(|(v, c)| c > 0 && v >= c as f64 * 0.95),
        )
    }
    pub fn adjust(self, load: f64, late: bool) -> f64 {
        let (busy, full) = self.pressure();
        if full || busy && late {
            load.max(1.)
        } else if self.busy.is_some_and(|v| v >= 85.) && load > 0. {
            load.max(0.4)
        } else {
            load
        }
    }
}
struct Query(PDH_HQUERY);
impl Drop for Query {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.0);
        }
    }
}
fn values(counter: PDH_HCOUNTER, mut add: impl FnMut(&str, f64)) {
    if counter.is_invalid() {
        return;
    }
    unsafe {
        let (mut bytes, mut count) = (0, 0);
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
        if bytes == 0 || bytes > 16777216 {
            return;
        }
        // PDH stores both the records and their pointed-to strings in this allocation.
        let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
        let ptr = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(ptr))
            != 0
        {
            return;
        }
        for item in std::slice::from_raw_parts(ptr, count as usize) {
            let val = item.FmtValue.Anonymous.doubleValue;
            if item.FmtValue.CStatus <= 1 && val.is_finite() && val >= 0. && !item.szName.is_null()
            {
                if let Ok(name) = item.szName.to_string() {
                    add(&name.to_ascii_lowercase(), val)
                }
            }
        }
    }
}
fn accumulate(map: &mut HashMap<String, f64>, key: &str, name: &str, val: f64) {
    if let Some((_, suffix)) = name.split_once(key) {
        if let Some((node, _)) = suffix.split_once("_engtype_") {
            *map.entry(node.to_owned()).or_default() += val;
        }
    }
}
#[derive(Default)]
pub(super) struct Monitor(Arc<Mutex<Option<(Instant, Usage)>>>);
impl Monitor {
    pub fn read(&self) -> Usage {
        self.0
            .try_lock()
            .ok()
            .and_then(|v| *v)
            .filter(|(t, _)| t.elapsed() < Duration::from_secs(3))
            .map(|(_, v)| v)
            .unwrap_or_default()
    }
    pub fn start(info: Option<(String, u64)>, pid: u32) -> Self {
        let monitor = Self::default();
        let Some((key, capacity)) = info else {
            return monitor;
        };
        let dest = Arc::downgrade(&monitor.0);
        let _ = std::thread::Builder::new()
            .name("GPU counters".into())
            .spawn(move || unsafe {
                let mut q = PDH_HQUERY::default();
                if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
                    return;
                }
                let query = Query(q);
                let mut engines = PDH_HCOUNTER::default();
                let mut mem = PDH_HCOUNTER::default();
                PdhAddEnglishCounterW(
                    query.0,
                    w!(r"\GPU Engine(*)\Utilization Percentage"),
                    0,
                    &mut engines,
                );
                PdhAddEnglishCounterW(
                    query.0,
                    w!(r"\GPU Adapter Memory(*)\Dedicated Usage"),
                    0,
                    &mut mem,
                );
                PdhCollectQueryData(query.0);
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let Some(out) = dest.upgrade() else { break };
                    if PdhCollectQueryData(query.0) != 0 {
                        continue;
                    }
                    let mut nodes = HashMap::new();
                    let mut game = HashMap::new();
                    let prefix = format!("pid_{pid}_");
                    values(engines, |name, v| {
                        accumulate(&mut nodes, &key, name, v);
                        if name.starts_with(&prefix) && name.contains("_engtype_3d") {
                            accumulate(&mut game, &key, name, v)
                        }
                    });
                    let mut used = None;
                    values(mem, |name, v| {
                        if name.starts_with(&key) {
                            used = Some(used.unwrap_or(0.) + v / 1048576.)
                        }
                    });
                    let usage = Usage {
                        game: game.into_values().reduce(f64::max).filter(|v| *v > 0.1),
                        busy: nodes.into_values().reduce(f64::max).map(|v| v.min(100.)),
                        dedicated: used,
                        capacity: (capacity > 0).then_some(capacity),
                    };
                    if let Ok(mut slot) = out.lock() {
                        *slot = Some((Instant::now(), usage))
                    }
                }
            });
        monitor
    }
}
#[test]
fn adapter_and_pressure() {
    let mut map = HashMap::new();
    for (name, v) in [
        ("pid_1_luid_a_phys_0_eng_0_engtype_3d", 60.),
        ("pid_2_luid_a_phys_0_eng_0_engtype_3d", 36.),
        ("pid_3_luid_b_phys_0_eng_0_engtype_3d", 90.),
        ("pid_1_luid_a_phys_0_eng_1_engtype_copy", 30.),
    ] {
        accumulate(&mut map, "luid_a_phys_", name, v)
    }
    assert_eq!(map.len(), 2);
    assert_eq!(map["0_eng_0"], 96.);
    let mut u = Usage::default();
    assert_eq!(u.adjust(0.2, true), 0.2);
    u.busy = Some(96.);
    assert_eq!(u.adjust(0.2, false), 0.4);
    assert_eq!(u.adjust(0., true), 1.);
    u.capacity = Some(4096);
    u.dedicated = Some(4000.);
    assert_eq!(u.adjust(0.1, false), 1.);
}
