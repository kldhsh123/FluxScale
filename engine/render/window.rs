use super::*;
unsafe extern "system" fn output_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}
pub(super) struct Window(pub HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

pub(super) fn create(source: HWND, opt: &Config) -> Result<(Window, RECT, Option<f64>)> {
    let (full, dxgi) = (opt.full, opt.dxgi);
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    };
    let mut hz = None;
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let handle = if let Some((x, y)) = opt.screen.as_deref().and_then(|s| s.split_once(',')) {
            MonitorFromPoint(
                POINT {
                    x: x.parse()?,
                    y: y.parse()?,
                },
                MONITOR_DEFAULTTONEAREST,
            )
        } else {
            MonitorFromWindow(source, MONITOR_DEFAULTTONEAREST)
        };
        GetMonitorInfoW(handle, &mut monitor).ok()?;
        {
            use windows::Win32::Graphics::Gdi::*;
            let mut ext = MONITORINFOEXW::default();
            ext.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(handle, &mut ext.monitorInfo).ok()?;
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if EnumDisplaySettingsW(
                windows::core::PCWSTR(ext.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut mode,
            )
            .as_bool()
                && mode.dmDisplayFrequency > 1
            {
                hz = Some(mode.dmDisplayFrequency as f64);
            }
        }
    }
    let bounds = monitor.rcMonitor;
    let (sw, sh) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    let (ow, oh, style, ex) = if full {
        (
            sw,
            sh,
            WS_POPUP,
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        )
    } else {
        (
            sw.min(1024),
            sh.min(640),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | if dxgi {
                    WS_EX_NOACTIVATE
                } else {
                    WINDOW_EX_STYLE(0)
                },
        )
    };
    let instance = HINSTANCE(unsafe { GetModuleHandleW(None)? }.0);
    let class = WNDCLASSW {
        hInstance: instance,
        lpszClassName: w!("FluxScaleOutput"),
        lpfnWndProc: Some(output_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        ..Default::default()
    };
    unsafe {
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread().into());
        }
    }
    let window = Window(unsafe {
        CreateWindowExW(
            ex,
            class.lpszClassName,
            w!("FluxScale"),
            style,
            if full { bounds.left } else { bounds.left + 48 },
            if full { bounds.top } else { bounds.top + 48 },
            ow,
            oh,
            None,
            None,
            Some(instance),
            None,
        )?
    });
    let mut rect = RECT::default();
    unsafe {
        if dxgi {
            SetWindowDisplayAffinity(window.0, WDA_EXCLUDEFROMCAPTURE)?;
        }
        if full {
            SetLayeredWindowAttributes(window.0, COLORREF(0), 255, LWA_ALPHA)?;
        }
        // Recovery and resize also recreate the window. Never reactivate a game on those paths.
        if opt.initial_start && (full || dxgi) && GetForegroundWindow() != source {
            let _ = SetForegroundWindow(source);
        }
        GetClientRect(window.0, &mut rect)?;
    }
    Ok((window, rect, hz))
}
impl Window {
    pub(super) unsafe fn show_overlay(&self, full: bool) {
        unsafe {
            if full {
                let _ = SetWindowPos(
                    self.0,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
            }
        }
    }

    pub(super) unsafe fn ensure_above(&self, source: HWND) -> bool {
        unsafe {
            if !IsWindowVisible(self.0).as_bool() {
                self.show_overlay(true);
                return true;
            }
            let mut cur = GetWindow(self.0, GW_HWNDPREV).unwrap_or_default();
            while !cur.is_invalid() {
                if cur == source {
                    self.show_overlay(true);
                    return true;
                }
                cur = GetWindow(cur, GW_HWNDPREV).unwrap_or_default();
            }
            false
        }
    }

    fn forward_wheel(&self, msg: &MSG, geom: &pointer::Geometry, image: [f32; 2], full: bool) {
        use windows::Win32::Graphics::Gdi::ScreenToClient;
        unsafe {
            let active = GetForegroundWindow();
            if active != geom.source && (full || active != self.0) {
                return;
            }
            let mut point = POINT {
                x: msg.lParam.0 as i16 as i32,
                y: (msg.lParam.0 >> 16) as i16 as i32,
            };
            if !full {
                let mut rect = RECT::default();
                if !ScreenToClient(self.0, &mut point).as_bool()
                    || GetClientRect(self.0, &mut rect).is_err()
                {
                    return;
                }
                let Some(uv) = preview_uv(point, rect, image) else { return };
                let Ok(src) = geom.clip() else { return };
                point.x = src.left + (uv[0] * (src.right - src.left) as f32) as i32;
                point.y = src.top + (uv[1] * (src.bottom - src.top) as f32) as i32;
            }
            // Wheel LPARAM uses signed desktop coordinates, even for child windows.
            let coords = LPARAM(((point.x as u16 as u32) | ((point.y as u32) << 16)) as isize);
            let mut target = geom.source;
            loop {
                let mut local = point;
                if !ScreenToClient(target, &mut local).as_bool() {
                    return;
                }
                let child = ChildWindowFromPointEx(target, local,
                    CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT);
                if child.is_invalid() || child == target || !IsChild(geom.source, child).as_bool() {
                    break;
                }
                target = child;
            }
            let _ = PostMessageW(Some(target), msg.message, msg.wParam, coords);
        }
    }

    pub(super) fn pump(
        &self,
        geometry: &pointer::Geometry,
        image: [f32; 2],
        full: bool,
        paused: bool,
        engine: &Engine,
        motion: Option<&crate::motion::Motion>,
        stream: &mut Option<Stream>,
        drag: &mut Option<(i32, i32)>,
    ) -> Result<bool> {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_INPUT && !paused {
                    if let (Some(m), Some(s)) = (motion, stream.as_mut()) {
                        m.input(&msg, engine, s)?;
                    }
                }
                // Only relay wheel packets actually addressed to the output. Fullscreen
                // click-through normally delivers them directly to the source.
                if msg.hwnd == self.0 && matches!(msg.message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
                    if !paused && drag.is_none() {
                        self.forward_wheel(&msg, geometry, image, full);
                    }
                    continue;
                }
                if msg.message == WM_CLOSE {
                    return Ok(false);
                }
                // Avoid entering the modal system move loop on the render thread.
                if !full && msg.hwnd == self.0 {
                    match msg.message {
                        WM_LBUTTONDOWN | WM_NCLBUTTONDOWN
                            if msg.message == WM_LBUTTONDOWN
                                || msg.wParam.0 == HTCAPTION as usize =>
                        {
                            let mut bounds = RECT::default();
                            GetWindowRect(self.0, &mut bounds)?;
                            *drag = Some((msg.pt.x - bounds.left, msg.pt.y - bounds.top));
                            let _ = SetCapture(self.0);
                            continue;
                        }
                        WM_MOUSEMOVE if GetCapture() == self.0 => {
                            if let Some((x, y)) = *drag {
                                SetWindowPos(
                                    self.0,
                                    None,
                                    msg.pt.x - x,
                                    msg.pt.y - y,
                                    0,
                                    0,
                                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                                )?;
                                continue;
                            }
                        }
                        WM_LBUTTONUP if drag.take().is_some() => {
                            if GetCapture() == self.0 {
                                ReleaseCapture()?;
                            }
                            continue;
                        }
                        _ => {}
                    }
                }
                DispatchMessageW(&msg);
            }
        }
        Ok(true)
    }
}
pub(super) struct ClipGuard(pub Option<(RECT, RECT)>);
impl ClipGuard {
    pub(super) unsafe fn apply(&mut self, source: HWND, visible: RECT) -> Result<()> {
        unsafe {
            let mut old = RECT::default();
            GetClipCursor(&mut old)?;
            if let Some((original, applied)) = self.0 {
                if old != applied {
                    // The game took over confinement (e.g. relative input).
                    return Ok(());
                }
                old = original;
            }
            let mut bounds = RECT::default();
            GetClientRect(source, &mut bounds)?;
            let mut origin = POINT::default();
            windows::Win32::Graphics::Gdi::ClientToScreen(source, &mut origin).ok()?;
            bounds.left = origin.x;
            bounds.top = origin.y;
            bounds.right += origin.x;
            bounds.bottom += origin.y;
            // Respect any narrower restriction already set by the game.
            bounds.left = bounds.left.max(old.left).max(visible.left);
            bounds.top = bounds.top.max(old.top).max(visible.top);
            bounds.right = bounds.right.min(old.right).min(visible.right);
            bounds.bottom = bounds.bottom.min(old.bottom).min(visible.bottom);
            if bounds.left < bounds.right && bounds.top < bounds.bottom && bounds != old {
                if self.0.is_some_and(|(_, current)| current == bounds) {
                    return Ok(());
                }
                ClipCursor(Some(&bounds))?;
                self.0 = Some((old, bounds));
            }
            Ok(())
        }
    }
}
impl Drop for ClipGuard {
    fn drop(&mut self) {
        if let Some((old, applied)) = self.0.take() {
            unsafe {
                let mut current = RECT::default();
                if GetClipCursor(&mut current).is_ok() && current == applied {
                    let _ = ClipCursor(Some(&old));
                }
            }
        }
    }
}

// Invert the centred preview scale, ignoring the letterbox and title bar.
fn preview_uv(p: POINT, rect: RECT, image: [f32; 2]) -> Option<[f32; 2]> {
    let uv = [
        0.5 + (p.x as f32 + 0.5 - rect.right as f32 * 0.5) / image[0],
        0.5 + (p.y as f32 + 0.5 - rect.bottom as f32 * 0.5) / image[1],
    ];
    uv.iter().all(|v| (0.0..1.0).contains(v)).then_some(uv)
}

#[test]
fn wheel_mapping_excludes_letterbox() {
    let rect = RECT { right: 1001, bottom: 601, ..Default::default() };
    let map = |x, y| preview_uv(POINT { x, y }, rect, [800., 600.]);
    assert_eq!(map(500,300),Some([0.5,0.5]));
    assert_eq!(map(100,0),Some([0.,0.]));
    assert_eq!(map(99,300),None);
    assert_eq!(map(900,300),None);
    assert_eq!(map(500,-1),None);
}
