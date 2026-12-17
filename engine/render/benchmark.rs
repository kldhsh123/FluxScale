use super::*;
use std::io::Write;
// Reuse one DX12 device for all cases. Input upload, shader compilation and warm-up are outside the timestamps.
pub(crate) fn benchmark(adapter: Option<String>) -> Result<()> {
    let engine = Engine::new(&EngineOptions {
        backend: Some(wgpu::Backends::DX12),
        adapter,
        autotune: false,
        ..Default::default()
    })?;
    let g = engine.gpu();
    let (w, h) = (1920u32, 1080u32);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        let x = i as u32 % w;
        let y = i as u32 / w;
        p.copy_from_slice(&[
            (x / 9 + y / 16) as u8,
            (y / 5) as u8,
            ((x ^ y) / 8) as u8,
            255,
        ]);
    }
    for (index, name, height) in [
        (0, "flyhighfg", 360),
        (2, "flyhighfg2s", 360),
        (2, "flyhighfg2s", 480),
        (1, "flyhighfg2", 480),
    ] {
        let cfg = Config::parse(
            &json!({"fg":true,"fast":true,"model":name,"internal":height,"scene":false}),
        );
        let model = cfg.generation.model.load()?;
        let mut s = session::open(&engine, w, h, &cfg, Some(&model))?.context("engine.model")?;
        let mut pairs = Vec::new();
        let mut mids = Vec::new();
        for i in 0..21 {
            let slot = i % s.inputs();
            pixels.rotate_right(4 * 6);
            g.queue.write_texture(
                s.input_texture(slot).as_image_copy(),
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            let (p, run) = s.push_timed(g, slot, i as f64 * 24.)?;
            let pair = run.map(|r| r.block(g)).unwrap_or(0.);
            if p.stats_pending {
                s.resolve_stats(g)?;
            }
            if p.interval.is_none() {
                continue;
            }
            let (_, run) = s.generate_timed(g, 0.5, 0)?;
            let mid = run.map(|r| r.block(g)).unwrap_or(0.);
            if i > 4 && pair.is_finite() && mid.is_finite() && pair > 0. && mid > 0. {
                pairs.push(pair);
                mids.push(mid);
            }
        }
        anyhow::ensure!(pairs.len() >= 8, "GPU timestamps unavailable");
        let mut sums: Vec<_> = pairs.iter().zip(&mids).map(|(a, b)| a + b).collect();
        sums.sort_by(f64::total_cmp);
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        println!(
            "{}",
            json!({"gpu":g.adapter.get_info().name,"model":cfg.generation.model.name(),"index":index,"height":height,
            "pair":mean(&pairs),"mid":mean(&mids),"p95":sums[(sums.len()*95).div_ceil(100)-1],"memory":crate::capture::memory_for(&engine)})
        );
        std::io::stdout().flush()?;
    }
    Ok(())
}
