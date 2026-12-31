//! High-resolution frame pacing sleep using Windows high-resolution waitable
//! timers (Win10 1803+) with a brief spin finish to avoid default 15.6 ms OS
//! timer jitter without globally altering system timer resolution.

use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    System::Threading::WaitForSingleObject,
};

const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0000_0002;
const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
const SPIN_MARGIN: Duration = Duration::from_micros(450);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateWaitableTimerExW(
        attrs: *const std::ffi::c_void,
        name: *const u16,
        flags: u32,
        access: u32,
    ) -> *mut std::ffi::c_void;
    fn SetWaitableTimer(
        timer: *mut std::ffi::c_void,
        due_time: *const i64,
        period: i32,
        completion: *const std::ffi::c_void,
        arg: *const std::ffi::c_void,
        resume: i32,
    ) -> i32;
}

struct HighResTimer(HANDLE);

impl HighResTimer {
    fn new() -> Option<Self> {
        unsafe {
            let mut raw = CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            );
            if raw.is_null() {
                raw = CreateWaitableTimerExW(
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    TIMER_ALL_ACCESS,
                );
            }
            (!raw.is_null()).then_some(Self(HANDLE(raw)))
        }
    }

    fn wait(&self, dur: Duration) -> bool {
        // Negative relative due time in 100-nanosecond intervals.
        let ticks_100ns = (dur.as_nanos() / 100).clamp(1, i64::MAX as u128) as i64;
        let due = -ticks_100ns;
        let timeout_ms = (dur.as_millis().min(u32::MAX as u128 - 100) as u32) + 100;
        unsafe {
            if SetWaitableTimer(
                self.0.0,
                &due,
                0,
                std::ptr::null(),
                std::ptr::null(),
                0,
            ) == 0
            {
                return false;
            }
            WaitForSingleObject(self.0, timeout_ms) == WAIT_OBJECT_0
        }
    }
}

impl Drop for HighResTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

thread_local! {
    static TIMER: Option<HighResTimer> = HighResTimer::new();
}

pub(super) fn precise_sleep(duration: Duration) {
    if duration.is_zero() {
        return;
    }
    let deadline = Instant::now() + duration;
    if let Some(sleep_for) = duration.checked_sub(SPIN_MARGIN)
        && !sleep_for.is_zero()
    {
        let waited = TIMER.with(|slot| slot.as_ref().is_some_and(|t| t.wait(sleep_for)));
        if !waited {
            std::thread::sleep(sleep_for);
        }
    }
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

#[test]
fn precise_sleep_handles_zero_and_short_waits() {
    let t0 = Instant::now();
    precise_sleep(Duration::ZERO);
    assert!(t0.elapsed() < Duration::from_millis(5));

    let t1 = Instant::now();
    precise_sleep(Duration::from_millis(3));
    let elapsed = t1.elapsed();
    assert!(elapsed >= Duration::from_millis(2), "elapsed={elapsed:?}");
    assert!(elapsed < Duration::from_millis(25), "elapsed={elapsed:?}");
}
