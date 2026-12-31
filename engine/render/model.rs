use super::*;
use flyhigh_engine::{Blend, Contrail, Internal};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) enum Checkpoint {
    #[default]
    Classic,
    Full,
    Light,
    FsfgBase,
    FsfgLite,
    FsfgPro,
}
impl Checkpoint {
    pub(super) fn is_fsfg(self) -> bool {
        matches!(self, Self::FsfgBase | Self::FsfgLite | Self::FsfgPro)
    }

    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("fsfg-lite") => Self::FsfgLite,
            Some("fsfg-pro") => Self::FsfgPro,
            Some("fsfg-base") => Self::FsfgBase,
            Some("flyhighfg2") => Self::Full,
            Some("flyhighfg2s") => Self::Light,
            _ => Self::Classic,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "FlyHighFG",
            Self::FsfgLite => "FluxScale Lite R3",
            Self::FsfgPro => "FluxScale Pro R3",
            Self::FsfgBase => "FluxScale Base R3",
            Self::Full => "FlyHighFG2",
            Self::Light => "FlyHighFG2s",
        }
    }
    pub(super) fn load(self) -> Result<Model> {
        let root = std::env::current_exe()?.with_file_name("models");
        let dir = match self {
            Self::FsfgLite => return load_fsfg(&root.join("fsfg-lite")).context("engine.model"),
            Self::FsfgPro => return load_fsfg(&root.join("fsfg-pro")).context("engine.model"),
            Self::FsfgBase => return load_fsfg(&root.join("fsfg-base")).context("engine.model"),
            Self::Classic => root,
            Self::Full => root.join("flyhighfg2"),
            Self::Light => root.join("flyhighfg2s"),
        };
        Model::from_dir(&dir)
            .inspect_err(|e| eprintln!("{}: {e:#}", self.name()))
            .context("engine.model")
    }
}

fn load_fsfg(dir: &std::path::Path) -> Result<Model> {
    let model = Model::from_bytes(
        &std::fs::read(dir.join("graph.json"))?,
        &std::fs::read(dir.join("manifest.json"))?,
        std::fs::read(dir.join("motion.bin"))?,
    )?;
    ensure!(dir.file_name().and_then(|n| n.to_str()) == Some(model.info().name.as_str()), "unexpected FSFG model");
    Ok(model)
}

#[test]
fn lite_bundle_and_session() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("models/fsfg-lite");
    let m = load_fsfg(&dir).unwrap();
    assert_eq!(m.info().train_step, 20000);
    let o = Options::parse(&json!({"fg_engine":"fluxscale","model":"fsfg-lite","passes":3}));
    assert_eq!(o.model, Checkpoint::FsfgLite);
    let s = o.session(1920, 1080, true);
    assert!(s.fast_render && s.linear_t && !s.refine);
    assert_eq!(s.k, 1);
    assert_eq!(s.internal, Internal::Size(424, 240));
}

#[test]
fn pro_bundle_and_session() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("models/fsfg-pro");
    let m = load_fsfg(&dir).unwrap();
    assert_eq!(m.info().train_step, 45000);
    let o = Options::parse(&json!({"fg_engine":"fluxscale","model":"fsfg-pro","passes":3}));
    assert_eq!(o.model, Checkpoint::FsfgPro);
    let s = o.session(1920, 1080, true);
    assert!(s.fast_render && s.linear_t && !s.refine);
    assert_eq!(s.k, 1);
    assert_eq!(s.internal, Internal::Size(424, 240));
}

#[test]
fn fsfg_bundle_and_session() {
    let m = load_fsfg(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("models/fsfg-base")).unwrap();
    assert_eq!(m.info().train_step, 29988);
    let o = Options::parse(&json!({"fg_engine":"fluxscale","model":"fsfg-base","passes":3,"linear":true,"fast_render":false}));
    let s = o.session(1920, 1080, false);
    assert!(s.fast_render && s.linear_t && !s.refine);
    let defaults = Options::parse(&json!({"model":"fsfg-base"}));
    assert!(!defaults.session(1920, 1080, false).linear_t);
    let quick = defaults.session(1920, 1080, true);
    assert!(quick.linear_t);
    assert_eq!(quick.internal, Internal::Size(424, 240));
    for height in [128, 192, 240, 288] {
        let o = Options::parse(&json!({"model":"fsfg-base","linear":false,"internal":height}));
        let custom = o.session(1920, 1080, true);
        assert!(!custom.linear_t);
        assert!(matches!(custom.internal, Internal::Size(_, h) if h == height));
    }
    assert_eq!(s.k, 1);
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
    pub anchor: flyhigh_engine::Anchor,
    pub crosswind: bool,
    pub vernier: bool,
    pub native_hdr: bool,
    pub ladder: bool,
    pub warmup: bool,
    pub slice_pair: bool,
    pub even_source: bool,
    pub half_fast: bool,
    pub auto_spread: bool,
    pub arrival: bool,
}
impl Options {
    pub fn parse(v: &serde_json::Value) -> Self {
        let model = if v["fg_engine"] == "fluxscale" && v["model"].is_null() {
            Checkpoint::FsfgBase
        } else {
            Checkpoint::parse(v["model"].as_str())
        };
        Self {
            render: if model.is_fsfg() { Some(true) } else { v["fast_render"].as_bool() },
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
            model,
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
                Some("mouse") => Contrail::Mouse,
                _ => Contrail::Auto,
            },
            middles: v["middles"] == true,
            anchor: match v["anchor"].as_str() {
                Some("hold") => flyhigh_engine::Anchor::Hold,
                Some("contours") => flyhigh_engine::Anchor::Contours,
                Some("off") => flyhigh_engine::Anchor::Off,
                _ => flyhigh_engine::Anchor::Auto,
            },
            crosswind: v["crosswind"] == true,
            vernier: v["vernier"] == true,
            native_hdr: v["native_hdr"] == true,
            ladder: v["ladder"] == true,
            warmup: v["warmup"] == true,
            slice_pair: v["slice_pair"] == true,
            even_source: v["even_source"] == true,
            half_fast: v["half_fast"] == true,
            auto_spread: v["auto_spread"] == true,
            arrival: v["arrival"] == true,
        }
    }
    pub fn use_ladder(&self) -> bool {
        self.ladder && self.model == Checkpoint::Full
    }
    pub fn needs_warmup(&self) -> bool {
        self.warmup || self.use_ladder()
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
        // Respect each bundled manifest's K_range while preserving zero for auto.
        let max_passes = match self.model {
            Checkpoint::Classic => 3,
            Checkpoint::Full => 2,
            Checkpoint::Light | Checkpoint::FsfgBase | Checkpoint::FsfgLite | Checkpoint::FsfgPro => 1,
        };
        s.k = self.passes.unwrap_or(s.k).min(max_passes);
        if self.use_ladder() {
            s.k = 0;
        }
        s.crosswind = self.crosswind && s.linear_t;
        s.vernier = self.vernier && s.linear_t;
        s.repair = self.repair.unwrap_or(s.repair);
        s.protection_mask = !self.regions.is_empty();
        let size = |scale: f64| {
            let dim = |x: u32| ((x as f64 * scale / 8.).round() as u32 * 8).max(64).min(x);
            Internal::Size(dim(w), dim(h))
        };
        s.internal = match self.internal {
            // Zero preserves the original long-side cap for legacy performance profiles.
            0 if fast && w.max(h) > 960 => size(640. / w.max(h) as f64),
            128 | 192 | 240 | 288 | 360 | 480 | 600 | 800 => size(self.internal as f64 / h as f64),
            1 => Internal::Frame,
            _ => Internal::Auto,
        };
        if self.model.is_fsfg() {
            // Fast mode computes midpoint maps once per pair; exact mode decodes each phase.
            s.fast_render = true;
            s.linear_t = self.linear.unwrap_or(fast);
            s.k = 1;
            s.refine = false;
            s.repair = 0;
            s.blend = Blend::Soft;
            s.contrail = Contrail::Off;
            s.crosswind = false;
            s.vernier = false;
            s.precise_motion = flyhigh_engine::PreciseMotion::Off;
            if self.internal == 0 || self.internal == 2 {
                s.internal = size(if fast { 240. } else { 480. } / h as f64);
            }
        }
        s
    }
}
pub(super) fn stats(s: &Stream) -> serde_json::Value {
    let r = s.report();
    json!({"model":r.model,"anchor":r.anchor,"native_hdr":r.frames.is_some(),
    "crosswind":r.crosswind,"vernier":r.vernier,"pair_slices":r.pair_slices,
    "pairs_sliced":s.counters().pairs_sliced,"memory_mib":r.costs.bytes.div_ceil(1048576),"width":r.internal_width,"height":r.internal_height,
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

#[test]
fn model_pass_limits_preserve_auto() {
    for (model, limit) in [("flyhighfg", 3), ("flyhighfg2", 2), ("flyhighfg2s", 1)] {
        for passes in 0..=3u32 {
            let opt = Options::parse(&json!({"model": model, "passes": passes}));
            assert_eq!(opt.session(1920, 1080, true).k, passes.min(limit));
        }
    }
}

#[test]
fn motion_corrections_require_fast_linear_rendering() {
    for (fast, linear) in [(false, true), (true, false), (true, true)] {
        let opts = Options::parse(&json!({"crosswind":true,"vernier":true,"linear":linear}));
        let s = opts.session(1280, 720, fast);
        assert_eq!((s.crosswind, s.vernier), (fast && linear, fast && linear));
    }
}

#[test]
fn native_hdr_uses_compatible_sessions_only() {
    let mut cfg = Config::parse(&json!({"fg":true,"hdr":true,"native_hdr":true,"fast":true}));
    assert!(cfg.native_hdr());
    cfg.warp = true;
    assert!(!cfg.native_hdr());
    cfg.warp = false;
    cfg.fast = false;
    assert!(!cfg.native_hdr());
    cfg.fast = true;
    cfg.hdr = false;
    assert!(!cfg.native_hdr());
}

#[test]
fn ladder_only_overrides_passes_for_full_model() {
    for (model, k) in [("flyhighfg", 2), ("flyhighfg2", 0), ("flyhighfg2s", 1)] {
        let opts = Options::parse(&json!({"model":model,"ladder":true,"passes":2}));
        assert_eq!(opts.session(1280, 720, true).k, k);
    }
}
