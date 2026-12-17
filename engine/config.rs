pub struct Config {
    pub capture_only: bool,
    pub initial_start: bool,
    pub generation: crate::render::model::Options,
    pub full: bool,
    pub fg: bool,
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
}
impl Config {
    pub fn parse(opt: &serde_json::Value) -> Self {
        Self {
            capture_only: opt["capture_only"] == true
                && opt["fg"] != true
                && opt["full"] != true
                && opt["dxgi"] != true,
            initial_start: true,
            generation: crate::render::model::Options::parse(opt),
            full: opt["full"] == true,
            fg: opt["fg"] == true,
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
            factor: opt["factor"].as_u64().unwrap_or(2).clamp(2, 4),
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
        }
    }
}
#[test]
fn legacy_defaults_and_limits() {
    let c = Config::parse(&serde_json::json!({"factor":12,"latency":0,"queue":9}));
    assert_eq!(
        (c.factor, c.latency, c.queue, c.target, c.show),
        (4, 1, 3, 120., true)
    );
}
