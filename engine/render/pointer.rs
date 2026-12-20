// Keep the OS hotspot in the real game. Only its visual representation moves
// to the scaled output. The layered window never receives mouse input.
use super::*;
use crate::cursor::{SIDE, map_position, raster, raw_to_input};
use windows::Win32::{
    Graphics::{Dwm::*, Gdi::*},
    UI::Magnification::*,
};

pub(super) struct Geometry {
    pub source: HWND,
    pub dxgi: bool,
    pub crop: [u32; 2],
    pub size: [u32; 2],
    pub raw: [i32; 2],
    pub guard: bool,
}

impl Geometry {
    fn bounds(&self) -> Result<RECT> {
        unsafe {
            let mut rect = RECT::default();
            if self.dxgi {
                let mut pt = POINT::default();
                ClientToScreen(self.source, &mut pt).ok()?;
                rect = RECT {
                    left: pt.x,
                    top: pt.y,
                    right: pt.x + self.raw[0],
                    bottom: pt.y + self.raw[1],
                };
            } else if DwmGetWindowAttribute(
                self.source,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
            {
                GetWindowRect(self.source, &mut rect)?;
            }
            Ok(rect)
        }
    }

    // Convert the captured pixel rectangle to physical desktop coordinates,
    // including the 1.5% camera-warp margin on each side.
    fn visible(&self, rect: RECT) -> ([f32; 2], [f32; 2]) {
        let scale = [
            (rect.right - rect.left) as f32 / self.raw[0] as f32,
            (rect.bottom - rect.top) as f32 / self.raw[1] as f32,
        ];
        let origin = [rect.left as f32, rect.top as f32];
        let margin = if self.guard { 0.015 } else { 0. };
        let start = std::array::from_fn(|i| {
            origin[i] + (self.crop[i] as f32 + self.size[i] as f32 * margin) * scale[i]
        });
        let extent = std::array::from_fn(|i| self.size[i] as f32 * (1. - 2. * margin) * scale[i]);
        (start, extent)
    }

    pub fn clip(&self) -> Result<RECT> {
        let (start, extent) = self.visible(self.bounds()?);
        Ok(RECT {
            left: start[0].round() as i32,
            top: start[1].round() as i32,
            right: (start[0] + extent[0]).round() as i32,
            bottom: (start[1] + extent[1]).round() as i32,
        })
    }
}

pub(super) struct PointerWindow {
    layer: Window,
    output: HWND,
    input: [f32; 2],
    ratio: f32,
    scale: f32,
    icon: HCURSOR,
    hotspot: [f32; 2],
    position: Option<POINT>,
    initialized: bool,
    hidden: bool,
    pub draws: usize,
}

impl PointerWindow {
    pub fn new(output: HWND, input: [f32; 2], opt: &Config) -> Result<Self> {
        unsafe {
            let layer = Window(CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                w!("FluxScaleOutput"),
                w!("FluxScale Pointer"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                Some(output),
                None,
                Some(HINSTANCE(GetModuleHandleW(None)?.0)),
                None,
            )?);
            if opt.dxgi {
                SetWindowDisplayAffinity(layer.0, WDA_EXCLUDEFROMCAPTURE)?;
            }
            Ok(Self {
                layer,
                output,
                input,
                ratio: opt.ratio,
                scale: opt.cursor_scale,
                icon: HCURSOR::default(),
                hotspot: [0.; 2],
                position: None,
                initialized: MagInitialize().as_bool(),
                hidden: false,
                draws: 0,
            })
        }
    }
    pub fn suspend(&mut self) {
        unsafe {
            if self.hidden && MagShowSystemCursor(true).as_bool() {
                self.hidden = false;
            }
            if self.position.take().is_some() {
                let _ = ShowWindow(self.layer.0, SW_HIDE);
            }
        }
    }
    pub fn active(&self) -> bool {
        self.hidden && self.position.is_some()
    }
    pub fn reassert_topmost(&mut self) {
        self.position = None;
    }

    pub fn update(&mut self, geom: &Geometry) -> Result<()> {
        let mut c = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if GetForegroundWindow() != geom.source
                || GetCursorInfo(&mut c).is_err()
                || c.flags != CURSOR_SHOWING
                || c.hCursor.is_invalid()
            {
                self.suspend();
                return Ok(());
            }
            let hit = WindowFromPoint(c.ptScreenPos);
            if hit != geom.source && !IsChild(geom.source, hit).as_bool() {
                self.suspend();
                return Ok(());
            }
            let (start, extent) = geom.visible(geom.bounds()?);
            let p = raw_to_input(
                [c.ptScreenPos.x as f32 + 0.5, c.ptScreenPos.y as f32 + 0.5],
                start,
                extent,
                self.input,
            );
            if (0..2).any(|i| !(0. ..self.input[i]).contains(&p[i])) {
                self.suspend();
                return Ok(());
            }
            let mut out = RECT::default();
            GetWindowRect(self.output, &mut out)?;
            let mapped = map_position(
                p,
                self.input,
                [(out.right - out.left) as f32, (out.bottom - out.top) as f32],
                self.ratio,
                false,
            );
            let changed = self.icon != c.hCursor;
            if changed {
                let Ok((pixels, hotspot)) = raster(c.hCursor) else {
                    self.suspend();
                    return Ok(());
                };
                upload(self.layer.0, &pixels, self.scale)?;
                self.hotspot = hotspot;
                self.icon = c.hCursor;
            }
            let pos = POINT {
                x: out.left + (mapped[0] - self.hotspot[0] * self.scale).round() as i32,
                y: out.top + (mapped[1] - self.hotspot[1] * self.scale).round() as i32,
            };
            if changed || self.position != Some(pos) {
                SetWindowPos(
                    self.layer.0,
                    Some(HWND_TOPMOST),
                    pos.x,
                    pos.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
                self.position = Some(pos);
                self.draws += 1;
            }
            if self.initialized && !self.hidden {
                self.hidden = MagShowSystemCursor(false).as_bool();
            }
        }
        Ok(())
    }
}
impl Drop for PointerWindow {
    fn drop(&mut self) {
        self.suspend();
        if self.initialized {
            unsafe {
                let _ = MagUninitialize();
            }
        }
    }
}

// UpdateLayeredWindow takes premultiplied BGRA, the same pixels raster() produces.
fn upload(hwnd: HWND, pixels: &[u8], scale: f32) -> Result<()> {
    let n = (SIDE as f32 * scale).round() as i32;
    unsafe {
        let dc = CreateCompatibleDC(None);
        ensure!(!dc.is_invalid(), "cursor DC");
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            Some(dc),
            &BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: n,
                    biHeight: -n,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            },
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        );
        let result = bitmap.and_then(|dib| {
            let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (n * n * 4) as usize);
            for (i, p) in dst.chunks_exact_mut(4).enumerate() {
                let coord = |v: usize| (((v as f32 + 0.5) / scale) as usize).min(SIDE as usize - 1);
                let j = 4 * (coord(i / n as usize) * SIDE as usize + coord(i % n as usize));
                p.copy_from_slice(&pixels[j..j + 4]);
            }
            let old = SelectObject(dc, dib.into());
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let result = UpdateLayeredWindow(
                hwnd,
                None,
                None,
                Some(&SIZE { cx: n, cy: n }),
                Some(dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            let _ = DeleteObject(dib.into());
            result
        });
        let _ = DeleteDC(dc);
        result?;
    }
    Ok(())
}

#[test]
fn negative_monitor_coordinates_with_dpi_crop_and_guard() {
    let geom = Geometry {
        source: HWND::default(),
        dxgi: false,
        crop: [100, 50],
        size: [800, 400],
        raw: [1000, 500],
        guard: true,
    };
    let (start, extent) = geom.visible(RECT {
        left: -1600,
        top: -100,
        right: -100,
        bottom: 650,
    });
    assert_eq!(start, [-1432., -16.]);
    assert_eq!(extent, [1164., 582.]);
    let input = [400., 200.];
    let point = raw_to_input([-850., 275.], start, extent, input);
    assert_eq!(
        map_position(point, input, [1920., 1080.], 0., false),
        [960., 540.]
    );
}
