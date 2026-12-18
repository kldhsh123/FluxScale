use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::{
    Foundation::RECT,
    Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
        WindowsAndMessaging::{GetWindowRect, IsIconic},
    },
};

static SNAPSHOT_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Snapshot {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

fn encode_bmp_rows(width: u32, height: u32, data: &[u8], row_pitch: usize) -> Vec<u8> {
    let row_bytes = width as usize * 4;
    let image_size = row_bytes * height as usize;
    let file_size = 54 + image_size;
    let mut out = Vec::with_capacity(file_size);
    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes, bottom-up 32-bit BGRA)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height as usize).rev() {
        let start = y * row_pitch;
        let row = &data[start..start + row_bytes];
        for px in row.chunks_exact(4) {
            out.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    out
}

fn client_subbox(hwnd: HWND, frame_w: u32, frame_h: u32) -> D3D11_BOX {
    let full = D3D11_BOX {
        left: 0,
        top: 0,
        front: 0,
        right: frame_w,
        bottom: frame_h,
        back: 1,
    };
    let Ok((client_size, origin)) = client(hwnd) else {
        return full;
    };
    if client_size.Width <= 0 || client_size.Height <= 0 {
        return full;
    }
    let mut win_rect = RECT::default();
    let got_rect = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut win_rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
        .is_ok()
            || GetWindowRect(hwnd, &mut win_rect).is_ok()
    };
    if !got_rect {
        return full;
    }
    let ox = (origin.x - win_rect.left).max(0) as u32;
    let oy = (origin.y - win_rect.top).max(0) as u32;
    if ox >= frame_w || oy >= frame_h {
        return full;
    }
    let cw = (client_size.Width as u32).min(frame_w - ox);
    let ch = (client_size.Height as u32).min(frame_h - oy);
    if cw == 0 || ch == 0 {
        return full;
    }
    D3D11_BOX {
        left: ox,
        top: oy,
        front: 0,
        right: ox + cw,
        bottom: oy + ch,
        back: 1,
    }
}

pub fn capture_window(hwnd: HWND, dxgi: bool) -> Result<Snapshot> {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        ensure!(!IsIconic(hwnd).as_bool(), "engine.restore");
    }
    ensure!(GraphicsCaptureSession::IsSupported()?, "engine.unsupported");
    let interop: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd)? };
    let size = item.Size()?;
    ensure!(size.Width > 0 && size.Height > 0, "engine.restore");

    let adapter = adapter::display(hwnd)
        .or_else(|| adapter::hardware().into_iter().next())
        .context("engine.adapter")?;
    let (device, ctx) = adapter::d3d11(&adapter)?;
    let winrt: IDirect3DDevice =
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()? };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &winrt,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )?;
    let (tx, rx) = mpsc::sync_channel::<Direct3D11CaptureFrame>(1);
    let token = pool.FrameArrived(&TypedEventHandler::<
        Direct3D11CaptureFramePool,
        windows::core::IInspectable,
    >::new(move |sender, _| {
        if let Some(sender) = sender.as_ref() {
            if let Ok(frame) = sender.TryGetNextFrame() {
                if let Err(
                    mpsc::TrySendError::Full(extra) | mpsc::TrySendError::Disconnected(extra),
                ) = tx.try_send(frame)
                {
                    let _ = extra.Close();
                }
            }
        }
        Ok(())
    }))?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    let _ = session.SetIsBorderRequired(false);

    struct Guard {
        session: GraphicsCaptureSession,
        pool: Direct3D11CaptureFramePool,
        token: i64,
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.pool.RemoveFrameArrived(self.token);
            let _ = self.session.Close();
            let _ = self.pool.Close();
        }
    }
    let _guard = Guard {
        session: session.clone(),
        pool: pool.clone(),
        token,
    };

    session.StartCapture()?;
    let frame = rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| anyhow::anyhow!("engine.noFrames"))?;

    let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
    let src: ID3D11Texture2D = unsafe { surface.GetInterface()? };
    let mut src_desc = D3D11_TEXTURE2D_DESC::default();
    unsafe {
        src.GetDesc(&mut src_desc);
    }
    ensure!(src_desc.Width > 0 && src_desc.Height > 0, "engine.restore");

    let region = if dxgi {
        client_subbox(hwnd, src_desc.Width, src_desc.Height)
    } else {
        D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: src_desc.Width,
            bottom: src_desc.Height,
            back: 1,
        }
    };
    let out_w = region.right - region.left;
    let out_h = region.bottom - region.top;
    ensure!(out_w > 0 && out_h > 0, "engine.restore");

    let staging_desc = D3D11_TEXTURE2D_DESC {
        Width: out_w,
        Height: out_h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut staging = None;
    unsafe {
        device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
    }
    let staging = staging.context("snapshot staging")?;

    let bmp = unsafe {
        ctx.CopySubresourceRegion(&staging, 0, 0, 0, 0, &src, 0, Some(&region));
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let pitch = mapped.RowPitch as usize;
        let bytes = if !mapped.pData.is_null() && pitch >= out_w as usize * 4 {
            let slice =
                std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * out_h as usize);
            Ok(encode_bmp_rows(out_w, out_h, slice, pitch))
        } else {
            Err(anyhow::anyhow!("engine.capture"))
        };
        ctx.Unmap(&staging, 0);
        let _ = frame.Close();
        bytes?
    };

    let seq = SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "fluxscale-crop-{}-{seq}.bmp",
        std::process::id()
    ));
    std::fs::write(&path, &bmp)?;
    Ok(Snapshot {
        path,
        width: out_w,
        height: out_h,
    })
}

#[test]
fn bmp_encoding_bottom_up_and_opaque() {
    // 2x2 image with 12-byte pitch (4 bytes padding per row)
    let raw = [
        // row 0 (top): (10,20,30,0), (40,50,60,128), pad
        10, 20, 30, 0, 40, 50, 60, 128, 0, 0, 0, 0,
        // row 1 (bottom): (70,80,90,0), (100,110,120,255), pad
        70, 80, 90, 0, 100, 110, 120, 255, 0, 0, 0, 0,
    ];
    let bmp = encode_bmp_rows(2, 2, &raw, 12);
    assert_eq!(&bmp[0..2], b"BM");
    assert_eq!(bmp.len(), 54 + 2 * 2 * 4);
    assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 70);
    assert_eq!(i32::from_le_bytes(bmp[18..22].try_into().unwrap()), 2);
    assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), 2);
    // First stored row is bottom row (row 1), alpha forced to 255
    assert_eq!(&bmp[54..62], &[70, 80, 90, 255, 100, 110, 120, 255]);
    // Second stored row is top row (row 0), alpha forced to 255
    assert_eq!(&bmp[62..70], &[10, 20, 30, 255, 40, 50, 60, 255]);
}
