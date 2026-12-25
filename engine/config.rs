#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub fn parse_crop(value: &serde_json::Value) -> Option<[u32; 4]> {
    let rect: [u32; 4] = serde_json::from_value(value.clone()).ok()?;
    if rect[0] < rect[2]
        && rect[1] < rect[3]
        && rect[2] <= 10000
        && rect[3] <= 10000
        && rect != [0, 0, 10000, 10000]
    {
        Some(rect)
    } else {
        None
    }
}

pub fn resolve_crop(raw_w: u32, raw_h: u32, crop: Option<[u32; 4]>) -> Option<CropRect> {
    let [l, t, r, b] = crop?;
    if raw_w == 0 || raw_h == 0 || l >= r || t >= b || r > 10000 || b > 10000 {
        return None;
    }
    let scale = |v: u32, dim: u32| ((v as u64 * dim as u64 + 5000) / 10000) as u32;
    let mut x1 = scale(l, raw_w).min(raw_w);
    let mut y1 = scale(t, raw_h).min(raw_h);
    let mut x2 = scale(r, raw_w).min(raw_w);
    let mut y2 = scale(b, raw_h).min(raw_h);
    let min_w = raw_w.min(64);
    let min_h = raw_h.min(64);
    if x2.saturating_sub(x1) < min_w {
        let mid = x1.saturating_add(x2) / 2;
        x1 = mid.saturating_sub(min_w / 2).min(raw_w - min_w);
        x2 = x1 + min_w;
    }
    if y2.saturating_sub(y1) < min_h {
        let mid = y1.saturating_add(y2) / 2;
        y1 = mid.saturating_sub(min_h / 2).min(raw_h - min_h);
        y2 = y1 + min_h;
    }
    if x1 == 0 && y1 == 0 && x2 == raw_w && y2 == raw_h {
        return None;
    }
    Some(CropRect {
        x: x1,
        y: y1,
        width: x2 - x1,
        height: y2 - y1,
    })
}

pub struct Config {
    pub capture_only: bool,
    pub initial_start: bool,
    pub backend: Option<wgpu::Backends>,
    pub autotune: bool,
    pub tune_cache: Option<std::path::PathBuf>,
    pub generation: crate::render::model::Options,
    pub full: bool,
    pub fg: bool,
    pub frayxel: Option<crate::render::frayxel::Options>,
    pub rife: Option<crate::render::rife::Variant>,
    pub sharp: bool,
    pub responsive: bool,
    pub pacer: bool,
    pub adaptive: bool,
    pub dxgi: bool,
    pub hdr: bool,
    pub independent: bool,
    pub cursor: bool,
    pub fast: bool,
    pub warp: bool,
    pub vrr: bool,
    pub nosync: bool,
    pub nearest: bool,
    pub clip: bool,
    pub follow_refresh: bool,
    pub target: f64,
    pub factor: u64,
    pub queue: usize,
    pub latency: u32,
    pub filter: i64,
    pub strength: f64,
    pub ratio: f32,
    pub fov: f64,
    pub capture_gpu: u64,
    pub transfer: u64,
    pub limit: u32,
    pub fallback: bool,
    pub recovered: bool,
    pub gpu: Option<String>,
    pub screen: Option<String>,
    pub cursor_scale: f32,
    pub warp_strength: f64,
    pub show: bool,
    pub osd: u64,
    pub osd_rows: Vec<usize>,
    pub static_hud: bool,
    pub font: i32,
    pub corner: u64,
    pub opacity: u8,
    pub color: Option<u64>,
    pub crop: Option<[u32; 4]>,
}
impl Config {
    pub fn native_hdr(&self) -> bool {
        self.fg
            && self.hdr
            && (self.frayxel.is_some()
                || (self.generation.native_hdr
                    && !self.warp
                    && self.generation.render.unwrap_or(self.fast)))
    }
    pub fn parse(opt: &serde_json::Value) -> Self {
        let frayxel = (opt["fg_engine"] == "frayxel").then(|| crate::render::frayxel::Options {
            performance: opt["fx_performance"] == true,
            balanced: opt["fx_balanced"] == true,
            dx11: opt["fx_dx11"] == true,
            ai: opt["fx_ai"] == true,
            wide: opt["fx_wide"] == true,
            pixel: opt["fx_pixel"] == true,
        });
        let max_factor = if frayxel.is_some() { 6 } else { 4 };
        Self {
            capture_only: opt["capture_only"] == true
                && opt["fg"] != true
                && opt["full"] != true
                && opt["dxgi"] != true,
            initial_start: true,
            backend: match opt["backend"].as_str() {
                Some("vulkan") => Some(wgpu::Backends::VULKAN),
                _ => Some(wgpu::Backends::DX12),
            },
            autotune: opt["autotune"] == true,
            tune_cache: opt["tune_cache"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    std::env::var_os("LOCALAPPDATA")
                        .map(|d| std::path::PathBuf::from(d).join("FluxScale").join("TuneCache"))
                }),
            generation: crate::render::model::Options::parse(opt),
            full: opt["full"] == true,
            fg: opt["fg"] == true,
            frayxel,
            rife: (opt["fg_engine"] == "rife")
                .then(|| crate::render::rife::Variant::parse(opt["model"].as_str())),
            sharp: opt["sharp"] == true,
            responsive: opt["responsive"] == true,
            pacer: opt["pacer"] == true,
            adaptive: opt["adaptive"] == true,
            dxgi: opt["dxgi"] == true,
            hdr: opt["hdr"] == true,
            independent: opt["independent"] == true,
            cursor: opt["cursor"] == true,
            fast: opt["fast"] == true,
            warp: opt["warp"] == true,
            vrr: opt["vrr"] == true,
            nosync: opt["nosync"] == true,
            nearest: opt["nearest"] == true,
            clip: opt["clip"] == true,
            follow_refresh: opt["follow_refresh"] == true,
            target: opt["target"].as_f64().unwrap_or(120.).clamp(24., 360.),
            factor: opt["factor"].as_u64().unwrap_or(2).clamp(2, max_factor),
            queue: opt["queue"].as_u64().unwrap_or(3).clamp(1, 3) as usize,
            latency: opt["latency"].as_u64().unwrap_or(2).clamp(1, 3) as u32,
            filter: opt["filter"].as_i64().unwrap_or(0).clamp(0, 6),
            strength: opt["strength"].as_f64().unwrap_or(0.85).clamp(0., 1.5),
            ratio: opt["ratio"].as_f64().unwrap_or(0.) as f32,
            fov: opt["fov"].as_f64().unwrap_or(106.),
            capture_gpu: opt["capture_gpu"].as_u64().unwrap_or(0).min(2),
            transfer: opt["transfer"].as_u64().unwrap_or(0).min(2),
            limit: match opt["transfer_size"].as_u64() {
                Some(1) => 1440,
                Some(2) => 1080,
                _ => 0,
            },
            fallback: opt["gpu_fallback"] != false,
            recovered: false,
            gpu: opt["gpu"].as_str().map(String::from),
            screen: opt["screen"].as_str().map(String::from),
            cursor_scale: opt["cursor_scale"].as_f64().unwrap_or(1.).clamp(0.5, 3.) as f32,
            warp_strength: opt["warp_strength"].as_f64().unwrap_or(1.).clamp(0., 1.),
            show: opt["show"] != false,
            static_hud: opt["static_hud"] == true,
            osd_rows: opt["osd_rows"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_u64())
                .filter(|n| *n < 8)
                .take(4)
                .map(|n| n as usize)
                .collect(),
            osd: opt["osd"].as_u64().unwrap_or(0),
            font: opt["font"].as_i64().unwrap_or(18).clamp(12, 36) as i32,
            corner: opt["corner"].as_u64().unwrap_or(0),
            opacity: (opt["opacity"].as_u64().unwrap_or(75).min(100) * 255 / 100) as u8,
            color: opt["color"].as_u64(),
            crop: parse_crop(&opt["crop"]),
        }
    }
}
#[test]
fn legacy_defaults_and_limits() {
    let c = Config::parse(&serde_json::json!({"factor":12,"latency":0,"queue":9}));
    assert_eq!(
        (c.factor, c.latency, c.queue, c.target, c.show, c.crop, c.backend, c.autotune),
        (4, 1, 3, 120., true, None, Some(wgpu::Backends::DX12), false)
    );
    let vk = Config::parse(&serde_json::json!({"backend":"vulkan","autotune":true}));
    assert_eq!((vk.backend, vk.autotune), (Some(wgpu::Backends::VULKAN), true));
    let fx = Config::parse(&serde_json::json!({"fg":true,"fg_engine":"frayxel","factor":12,"hdr":true}));
    assert_eq!((fx.factor, fx.native_hdr()), (6, true));
}
#[test]
fn crop_parsing_and_resolution() {
    assert_eq!(parse_crop(&serde_json::json!([0, 0, 10000, 10000])), None);
    assert_eq!(parse_crop(&serde_json::json!([500, 100, 500, 900])), None);
    assert_eq!(parse_crop(&serde_json::json!([0, 0, 10001, 10000])), None);
    assert_eq!(
        parse_crop(&serde_json::json!([100, 300, 9900, 9700])),
        Some([100, 300, 9900, 9700])
    );
    assert_eq!(
        resolve_crop(1920, 1080, Some([0, 300, 10000, 10000])),
        Some(CropRect {
            x: 0,
            y: 32,
            width: 1920,
            height: 1048
        })
    );
    assert_eq!(
        resolve_crop(1920, 1080, Some([9990, 9990, 10000, 10000])),
        Some(CropRect {
            x: 1856,
            y: 1016,
            width: 64,
            height: 64
        })
    );
    assert_eq!(resolve_crop(32, 32, Some([1000, 1000, 5000, 5000])), None);
}
