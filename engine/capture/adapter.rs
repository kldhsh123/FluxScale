use super::*;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};

pub fn hardware() -> Vec<IDXGIAdapter1> {
    let Ok(f) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return vec![];
    };
    (0..)
        .map_while(|i| unsafe { f.EnumAdapters1(i).ok() })
        .filter(|a| unsafe {
            a.GetDesc1()
                .is_ok_and(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
        })
        .collect()
}
pub fn display(hwnd: HWND) -> Option<IDXGIAdapter1> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    hardware().into_iter().find(|a| unsafe {
        (0..)
            .map_while(|i| a.EnumOutputs(i).ok())
            .any(|o| o.GetDesc().is_ok_and(|d| d.Monitor == monitor))
    })
}
pub fn name(a: &IDXGIAdapter1) -> String {
    unsafe { a.GetDesc1() }
        .map(|d| {
            String::from_utf16_lossy(&d.Description)
                .trim_end_matches('\0')
                .to_owned()
        })
        .unwrap_or_default()
}
pub fn id(a: &IDXGIAdapter1) -> String {
    unsafe { a.GetDesc1() }
        .map(|d| format!("{:04x}:{:04x}", d.VendorId, d.DeviceId))
        .unwrap_or_default()
}
pub fn identity(a: &IDXGIAdapter1) -> Option<(String, u64)> {
    let d = unsafe { a.GetDesc1().ok()? };
    let l = d.AdapterLuid;
    Some((
        format!("luid_0x{:08x}_0x{:08x}_phys_", l.HighPart as u32, l.LowPart),
        (d.DedicatedVideoMemory >> 20) as u64,
    ))
}
pub fn renderer(engine: &Engine) -> Result<IDXGIAdapter1> {
    let luid = unsafe {
        engine
            .gpu()
            .device
            .as_hal::<wgpu::hal::api::Dx12>()
            .context("engine.dx")?
            .raw_device()
            .GetAdapterLuid()
    };
    hardware()
        .into_iter()
        .find(|a| unsafe { a.GetDesc1().is_ok_and(|d| d.AdapterLuid == luid) })
        .context("engine.adapter")
}
pub fn choices() -> Vec<serde_json::Value> {
    let devices = hardware();
    let mut seen = std::collections::BTreeSet::new();
    devices
        .iter()
        .filter_map(|a| {
            let key = id(a);
            if key.is_empty() || !seen.insert(key.clone()) {
                return None;
            }
            Some(serde_json::json!({"id":key,"name":name(a)}))
        })
        .collect()
}
pub fn d3d11(adapter: &IDXGIAdapter1) -> Result<(ID3D11Device5, ID3D11DeviceContext4)> {
    let (mut d, mut c) = (None, None);
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d),
            None,
            Some(&mut c),
        )?;
    }
    Ok((
        d.context("D3D11 device")?.cast()?,
        c.context("D3D11 context")?.cast()?,
    ))
}
