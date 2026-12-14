use anyhow::Result;
use flyhigh_engine::{Engine, stream::Stream};
use windows::Win32::{
    Foundation::HWND,
    System::Performance::QueryPerformanceCounter,
    UI::{Input::*, WindowsAndMessaging::*},
};

pub struct Motion {
    window: HWND,
    source: HWND,
    frequency: i64,
    pub applied: usize,
}

fn register(window: HWND, flags: RAWINPUTDEVICE_FLAGS) -> Result<()> {
    let mouse = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: flags,
        hwndTarget: window,
    };
    unsafe {
        RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32)?;
    }
    Ok(())
}

impl Motion {
    pub fn new(window: HWND, source: HWND, frequency: i64) -> Result<Self> {
        register(window, RIDEV_INPUTSINK)?;
        Ok(Self {
            window,
            source,
            frequency,
            applied: 0,
        })
    }
    fn active(&self) -> bool {
        let mut cursor = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            GetForegroundWindow() == self.source
                && GetCursorInfo(&mut cursor).is_ok()
                && cursor.flags.0 & CURSOR_SHOWING.0 == 0
        }
    }
    pub fn input(&self, msg: &MSG, engine: &Engine, s: &mut Stream) -> Result<()> {
        if !self.active() {
            s.set_mouse_captured(false);
            return Ok(());
        }
        let mut packet = RAWINPUT::default();
        let mut bytes = size_of::<RAWINPUT>() as u32;
        unsafe {
            let n = GetRawInputData(
                HRAWINPUT(msg.lParam.0 as _),
                RID_INPUT,
                Some((&mut packet as *mut RAWINPUT).cast()),
                &mut bytes,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if n != size_of::<RAWINPUT>() as u32 || packet.header.dwType != RIM_TYPEMOUSE.0 {
                return Ok(());
            }
            let m = packet.data.mouse;
            if m.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 || (m.lLastX == 0 && m.lLastY == 0) {
                return Ok(());
            }
            let mut ticks = 0;
            QueryPerformanceCounter(&mut ticks)?;
            let t = ticks as f64 * 1000. / self.frequency as f64;
            s.mouse(engine.gpu(), t, m.lLastX as f64, m.lLastY as f64);
            s.set_mouse_captured(true);
        }
        Ok(())
    }
    // Sample again after acquiring the swapchain buffer, just before the final blit.
    pub fn late_input(&self, engine: &Engine, s: &mut Stream) -> Result<bool> {
        unsafe {
            let mut msg = MSG::default();
            for _ in 0..256 {
                if !PeekMessageW(&mut msg, Some(self.window), WM_INPUT, WM_INPUT, PM_REMOVE)
                    .as_bool()
                {
                    break;
                }
                self.input(&msg, engine, s)?;
                DispatchMessageW(&msg);
            }
        }
        let active = self.active();
        s.set_mouse_captured(active);
        Ok(active)
    }
}
impl Drop for Motion {
    fn drop(&mut self) {
        let _ = register(HWND::default(), RIDEV_REMOVE);
    }
}
