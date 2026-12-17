use super::*;
use flyhigh_engine::{Blend, Contrail, Internal};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) enum Checkpoint {
    #[default]
    Classic,
    Full,
    Light,
}
impl Checkpoint {
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("flyhighfg2") => Self::Full,
            Some("flyhighfg2s") => Self::Light,
            _ => Self::Classic,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "FlyHighFG",
            Self::Full => "FlyHighFG2",
            Self::Light => "FlyHighFG2s",
        }
    }
    pub(super) fn load(self) -> Result<Model> {
        let root = std::env::current_exe()?.with_file_name("models");
        let dir = match self {
            Self::Classic => root,
            Self::Full => root.join("flyhighfg2"),
            Self::Light => root.join("flyhighfg2s"),
        };
        Model::from_dir(&dir)
            .inspect_err(|e| eprintln!("{}: {e:#}", self.name()))
            .context("engine.model")
    }
}

pub(crate) struct Options {
    pub model: Checkpoint,
    pub render: Option<bool>,
    linear: Option<bool>,
    passes: Option<u32>,
    repair: Option<u32>,
    pub smart: bool,
    pub scene: bool,
    pub regions: Vec<[u32; 4]>,
    pub internal: u64,
    pub blend: Blend,
    pub pin: bool,
    pub contrail: Contrail,
    pub middles: bool,
}
impl Options {
    pub fn parse(v: &serde_json::Value) -> Self {
        Self {
            render: v["fast_render"].as_bool(),
            linear: v["linear"].as_bool(),
            passes: v["passes"].as_u64().filter(|n| *n <= 3).map(|n| n as u32),
            repair: v["repair"].as_u64().filter(|n| *n <= 2).map(|n| n as u32),
            smart: v["smart"] == true,
            scene: v["scene"] != false,
            regions: v["regions"]
                .as_array()
                .into_iter()
                .flatten()
                .take(16)
                .filter_map(|r| {
                    let a: [u32; 4] = serde_json::from_value(r.clone()).ok()?;
                    (a[0] < a[2] && a[1] < a[3] && a[2] <= 10000 && a[3] <= 10000).then_some(a)
                })
                .collect(),
            model: Checkpoint::parse(v["model"].as_str()),
            internal: v["internal"].as_u64().unwrap_or(0),
            blend: match v["blend"].as_str() {
                Some("soft") => Blend::Soft,
                Some("decisive") => Blend::Decisive,
                _ => Blend::FhV1,
            },
            pin: v["pin"] != false,
            contrail: match v["contrail"].as_str() {
                Some("off") => Contrail::Off,
                Some("on") => Contrail::On,
                _ => Contrail::Mouse,
            },
            middles: v["middles"] == true,
        }
    }
    pub fn mask(&self, w: u32, h: u32) -> Vec<u8> {
        let mut data = vec![0; w as usize * h as usize];
        for &[l, t, r, b] in &self.regions {
            let x = (l * w / 10000) as usize;
            let end = (r * w).div_ceil(10000) as usize;
            for y in t * h / 10000..(b * h).div_ceil(10000) {
                let offset = (y * w) as usize;
                data[offset + x..offset + end].fill(255);
            }
        }
        data
    }
    pub(super) fn session(&self, w: u32, h: u32, fast: bool) -> SessionOptions {
        let mut s = SessionOptions::new(w, h);
        s.blend = self.blend;
        s.pin = self.pin;
        s.contrail = self.contrail;
        if fast {
            s.fast_render = true;
            s.linear_t = true;
            s.k = 1;
            s.repair = 0;
        }
        s.fast_render = self.render.unwrap_or(fast);
        s.linear_t = s.fast_render && self.linear.unwrap_or(fast);
        s.k = self.passes.unwrap_or(s.k);
        s.repair = self.repair.unwrap_or(s.repair);
        s.protection_mask = !self.regions.is_empty();
        let size = |scale: f64| {
            let dim = |x: u32| ((x as f64 * scale / 8.).round() as u32 * 8).max(64).min(x);
            Internal::Size(dim(w), dim(h))
        };
        s.internal = match self.internal {
            // Zero preserves the original long-side cap for legacy performance profiles.
            0 if fast && w.max(h) > 960 => size(640. / w.max(h) as f64),
            360 | 480 | 600 | 800 => size(self.internal as f64 / h as f64),
            1 => Internal::Frame,
            _ => Internal::Auto,
        };
        s
    }
}
pub(super) fn stats(s: &Stream, model: Checkpoint) -> serde_json::Value {
    let r = s.report();
    json!({"model":model.name(),"width":r.internal_width,"height":r.internal_height,
    "k":r.k,"fast_render":s.tex_options().fast_render,"linear":s.tex_options().linear_t,"repair":s.tex_options().repair,"pin":r.pin,"blend":r.blend,"contrail":r.contrail,"precise":r.precise_motion,
    "middles":r.camera_warp.as_ref().is_some_and(|w|w.middles),"warmup_pair_ms":r.precise_pair_ms})
}
#[test]
fn profiles_and_sizes() {
    let mut o = Options::parse(&json!({}));
    assert_eq!(o.model, Checkpoint::Classic);
    assert_eq!(
        o.session(1920, 1080, true).internal,
        Internal::Size(640, 360)
    );
    assert_eq!(o.session(1920, 1080, false).internal, Internal::Auto);
    o.internal = 480;
    assert_eq!(
        o.session(1920, 1080, true).internal,
        Internal::Size(856, 480)
    );
    assert_eq!(o.session(320, 240, true).internal, Internal::Size(320, 240));
    assert_eq!(Checkpoint::parse(Some("../")), Checkpoint::Classic);
}
#[test]
fn independent_paths_and_normalized_regions() {
    let opt = Options::parse(
        &json!({"fast_render":true,"linear":false,"passes":2,"repair":1,
    "regions":[[0,0,5000,5000],[9900,9900,10000,10000],[1,2,3,40000]]}),
    );
    let s = opt.session(1920, 1080, false);
    assert!(s.fast_render && !s.linear_t && s.protection_mask);
    assert_eq!((s.k, s.repair, s.internal), (2, 1, Internal::Auto));
    assert_eq!(opt.mask(3, 3), [255, 255, 0, 255, 255, 0, 0, 0, 255]);
}
