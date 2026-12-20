use super::*;
use std::collections::{HashMap, HashSet};
use windows::Win32::{
    Foundation::LUID,
    Graphics::{
        Direct3D::D3D_FEATURE_LEVEL_11_0,
        Direct3D12::{D3D12CreateDevice, ID3D12Device},
        Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    },
    UI::WindowsAndMessaging::MONITORINFOF_PRIMARY,
};

const SKIP_ADAPTER_FLAGS: u32 =
    DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 | DXGI_ADAPTER_FLAG_REMOTE.0 as u32;

fn is_basic_render(d: &DXGI_ADAPTER_DESC1) -> bool {
    d.VendorId == 0x1414 && d.DeviceId == 0x008c
}

pub fn luid_u64(l: LUID) -> u64 {
    (u64::from(l.HighPart as u32) << 32) | u64::from(l.LowPart)
}

pub fn luid_selector(l: LUID) -> String {
    format!("luid:{:016x}", luid_u64(l))
}

pub fn pci_id(d: &DXGI_ADAPTER_DESC1) -> String {
    format!("{:04x}:{:04x}", d.VendorId, d.DeviceId)
}

fn is_render_capable(a: &IDXGIAdapter1, expected: LUID) -> bool {
    let mut dev: Option<ID3D12Device> = None;
    let ok = unsafe { D3D12CreateDevice(a, D3D_FEATURE_LEVEL_11_0, &mut dev) }.is_ok();
    ok && dev.is_some_and(|d| unsafe { d.GetAdapterLuid() } == expected)
}

fn raw_hardware() -> Vec<IDXGIAdapter1> {
    let Ok(f) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return vec![];
    };
    let mut seen_luids = HashSet::new();
    (0..)
        .map_while(|i| unsafe { f.EnumAdapters1(i).ok() })
        .filter(|a| {
            let Ok(d) = (unsafe { a.GetDesc1() }) else {
                return false;
            };
            if (d.Flags & SKIP_ADAPTER_FLAGS) != 0 || is_basic_render(&d) {
                return false;
            }
            let luid = luid_u64(d.AdapterLuid);
            luid == 0 || seen_luids.insert(luid)
        })
        .collect()
}

pub fn hardware() -> Vec<IDXGIAdapter1> {
    let raw = raw_hardware();
    let render: Vec<IDXGIAdapter1> = raw
        .iter()
        .filter(|a| {
            unsafe { a.GetDesc1() }.is_ok_and(|d| is_render_capable(a, d.AdapterLuid))
        })
        .cloned()
        .collect();
    if render.is_empty() { raw } else { render }
}

pub fn display(hwnd: HWND) -> Option<IDXGIAdapter1> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    raw_hardware().into_iter().find(|a| unsafe {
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
        .map(|d| {
            if luid_u64(d.AdapterLuid) != 0 {
                luid_selector(d.AdapterLuid)
            } else {
                pci_id(&d)
            }
        })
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

fn parse_pci_selector(sel: &str) -> Option<(String, usize)> {
    let lower = sel.to_ascii_lowercase();
    let (pci, ordinal) = match lower.split_once('#') {
        Some((p, n)) => (p, n.parse::<usize>().ok().filter(|&v| v >= 1)?),
        None => (lower.as_str(), 1),
    };
    let (v, d) = pci.split_once(':')?;
    if !(4..=8).contains(&v.len())
        || !(4..=8).contains(&d.len())
        || u32::from_str_radix(v, 16).is_err()
        || u32::from_str_radix(d, 16).is_err()
    {
        return None;
    }
    Some((pci.to_owned(), ordinal))
}

fn resolve_selector_from(sel: &str, entries: &[(String, String)]) -> String {
    if sel.is_empty()
        || sel.eq_ignore_ascii_case("high-performance")
        || sel.eq_ignore_ascii_case("low-power")
        || sel.to_ascii_lowercase().starts_with("luid:")
        || sel.to_ascii_lowercase().starts_with("uuid:")
    {
        return sel.to_owned();
    }
    let Some((pci, ordinal)) = parse_pci_selector(sel) else {
        return sel.to_owned();
    };
    entries
        .iter()
        .filter(|(p, _)| *p == pci)
        .nth(ordinal - 1)
        .map(|(_, luid)| luid.clone())
        .unwrap_or_else(|| sel.to_owned())
}

pub fn resolve_selector(sel: &str) -> String {
    if sel.is_empty()
        || sel.eq_ignore_ascii_case("high-performance")
        || sel.eq_ignore_ascii_case("low-power")
        || sel.to_ascii_lowercase().starts_with("luid:")
        || sel.to_ascii_lowercase().starts_with("uuid:")
    {
        return sel.to_owned();
    }
    let entries: Vec<(String, String)> = hardware()
        .iter()
        .filter_map(|a| {
            let d = unsafe { a.GetDesc1().ok()? };
            let luid = (luid_u64(d.AdapterLuid) != 0)
                .then(|| luid_selector(d.AdapterLuid))
                .unwrap_or_else(|| pci_id(&d));
            Some((pci_id(&d), luid))
        })
        .collect();
    resolve_selector_from(sel, &entries)
}

pub fn same_selector(a: &IDXGIAdapter1, sel: Option<&str>) -> bool {
    let Some(sel) = sel else {
        return false;
    };
    let target = id(a);
    !target.is_empty() && resolve_selector(sel).eq_ignore_ascii_case(&target)
}

pub fn renderer(engine: &Engine) -> Result<IDXGIAdapter1> {
    let gpu = engine.gpu();
    let devices = raw_hardware();
    if let Some(luid) = gpu.identity.luid
        && let Some(found) = devices
            .iter()
            .find(|a| unsafe { a.GetDesc1().is_ok_and(|d| luid_u64(d.AdapterLuid) == luid) })
    {
        return Ok(found.clone());
    }
    if gpu.adapter.get_info().backend == wgpu::Backend::Dx12 {
        let luid = unsafe {
            gpu.device
                .as_hal::<wgpu::hal::api::Dx12>()
                .context("engine.dx")?
                .raw_device()
                .GetAdapterLuid()
        };
        return devices
            .into_iter()
            .find(|a| unsafe { a.GetDesc1().is_ok_and(|d| d.AdapterLuid == luid) })
            .context("engine.adapter");
    }
    let info = gpu.adapter.get_info();
    devices
        .iter()
        .find(|a| unsafe {
            a.GetDesc1()
                .is_ok_and(|d| d.VendorId == info.vendor && d.DeviceId == info.device)
        })
        .or_else(|| {
            let lower = info.name.to_ascii_lowercase();
            devices.iter().find(|a| {
                let n = name(a);
                !n.is_empty()
                    && (n.eq_ignore_ascii_case(&info.name)
                        || lower.contains(&n.to_ascii_lowercase()))
            })
        })
        .cloned()
        .context("engine.adapter")
}

fn label_for(target_luid: u64, target_name: &str, entries: &[(u64, String)]) -> String {
    let matches: Vec<u64> = entries
        .iter()
        .filter(|(_, n)| n.eq_ignore_ascii_case(target_name))
        .map(|(l, _)| *l)
        .collect();
    if matches.len() <= 1 {
        return target_name.to_owned();
    }
    match matches.iter().position(|&l| l == target_luid) {
        Some(idx) => format!("{target_name} (#{})", idx + 1),
        None => target_name.to_owned(),
    }
}

pub fn label(a: &IDXGIAdapter1, list: &[IDXGIAdapter1]) -> String {
    let target_name = name(a);
    let target_luid = unsafe { a.GetDesc1().ok() }
        .map(|d| luid_u64(d.AdapterLuid))
        .unwrap_or(0);
    let entries: Vec<(u64, String)> = list
        .iter()
        .map(|item| {
            let luid = unsafe { item.GetDesc1().ok() }
                .map(|d| luid_u64(d.AdapterLuid))
                .unwrap_or(0);
            (luid, name(item))
        })
        .collect();
    label_for(target_luid, &target_name, &entries)
}

fn output_info(a: &IDXGIAdapter1) -> (u32, bool, Option<String>) {
    let mut count = 0u32;
    let mut primary = false;
    let mut primary_res = None;
    let mut first_res = None;
    for i in 0.. {
        let Ok(o) = (unsafe { a.EnumOutputs(i) }) else {
            break;
        };
        count += 1;
        if let Ok(desc) = unsafe { o.GetDesc() } {
            let r = desc.DesktopCoordinates;
            let w = (r.right - r.left).max(0);
            let h = (r.bottom - r.top).max(0);
            let res = (w > 0 && h > 0).then(|| format!("{w}×{h}"));
            if first_res.is_none() {
                first_res = res.clone();
            }
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(desc.Monitor, &mut mi).as_bool() }
                && (mi.dwFlags & MONITORINFOF_PRIMARY) != 0
            {
                primary = true;
                primary_res = res;
            }
        }
    }
    (count, primary, primary_res.or(first_res))
}

fn assign_choice_ids(pci_ids: &[String]) -> Vec<String> {
    let mut totals: HashMap<&str, usize> = HashMap::new();
    for p in pci_ids {
        *totals.entry(p.as_str()).or_default() += 1;
    }
    let mut ordinals: HashMap<&str, usize> = HashMap::new();
    pci_ids
        .iter()
        .map(|p| {
            let count = totals[p.as_str()];
            if count <= 1 {
                p.clone()
            } else {
                let n = ordinals.entry(p.as_str()).or_default();
                *n += 1;
                format!("{p}#{n}")
            }
        })
        .collect()
}

pub fn choices() -> Vec<serde_json::Value> {
    let devices = hardware();
    let infos: Vec<_> = devices
        .iter()
        .filter_map(|a| {
            let d = unsafe { a.GetDesc1().ok()? };
            let pci = pci_id(&d);
            let luid = format!("{:016x}", luid_u64(d.AdapterLuid));
            let vram_mib = (d.DedicatedVideoMemory >> 20) as u64;
            let (outputs, primary, display) = output_info(a);
            Some((pci, luid, name(a), vram_mib, outputs, primary, display))
        })
        .collect();
    let pci_ids: Vec<String> = infos.iter().map(|i| i.0.clone()).collect();
    let ids = assign_choice_ids(&pci_ids);
    infos
        .into_iter()
        .zip(ids)
        .map(|((pci, luid, name, vram_mib, outputs, primary, display), id)| {
            serde_json::json!({
                "id": id,
                "pci": pci,
                "luid": luid,
                "name": name,
                "vram_mib": vram_mib,
                "outputs": outputs,
                "primary": primary,
                "display": display,
            })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_pci_ids_get_stable_indexed_selectors_and_resolve_to_luids() {
        let pcis = vec![
            "10de:2684".to_owned(),
            "8086:9a68".to_owned(),
            "10de:2684".to_owned(),
        ];
        let ids = assign_choice_ids(&pcis);
        assert_eq!(ids, vec!["10de:2684#1", "8086:9a68", "10de:2684#2"]);

        let entries = vec![
            ("10de:2684".to_owned(), "luid:0000000000010a20".to_owned()),
            ("8086:9a68".to_owned(), "luid:000000000000f001".to_owned()),
            ("10de:2684".to_owned(), "luid:0000000000010b40".to_owned()),
        ];
        assert_eq!(
            resolve_selector_from("10de:2684#1", &entries),
            "luid:0000000000010a20"
        );
        assert_eq!(
            resolve_selector_from("10de:2684#2", &entries),
            "luid:0000000000010b40"
        );
        assert_eq!(
            resolve_selector_from("10de:2684", &entries),
            "luid:0000000000010a20"
        );
        assert_eq!(
            resolve_selector_from("8086:9a68", &entries),
            "luid:000000000000f001"
        );
        assert_eq!(
            resolve_selector_from("10de:2684#3", &entries),
            "10de:2684#3"
        );
        assert_eq!(resolve_selector_from("ffff:ffff", &entries), "ffff:ffff");
        assert_eq!(
            resolve_selector_from("high-performance", &entries),
            "high-performance"
        );
        assert_eq!(
            resolve_selector_from("luid:0000000000010b40", &entries),
            "luid:0000000000010b40"
        );
    }

    #[test]
    fn duplicate_adapter_names_receive_ordinal_labels() {
        let entries = vec![
            (0x10a20, "NVIDIA GeForce RTX 4090".to_owned()),
            (0x0f001, "Intel(R) UHD Graphics".to_owned()),
            (0x10b40, "NVIDIA GeForce RTX 4090".to_owned()),
        ];
        assert_eq!(
            label_for(0x10a20, "NVIDIA GeForce RTX 4090", &entries),
            "NVIDIA GeForce RTX 4090 (#1)"
        );
        assert_eq!(
            label_for(0x10b40, "NVIDIA GeForce RTX 4090", &entries),
            "NVIDIA GeForce RTX 4090 (#2)"
        );
        assert_eq!(
            label_for(0x0f001, "Intel(R) UHD Graphics", &entries),
            "Intel(R) UHD Graphics"
        );
        assert_eq!(
            label_for(0x99999, "NVIDIA GeForce RTX 4090", &entries),
            "NVIDIA GeForce RTX 4090"
        );
    }
}
