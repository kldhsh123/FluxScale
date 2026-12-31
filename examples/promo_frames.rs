// Offline 2x and 6x readback for the promo. No changes to the application's shaders or models.
use anyhow::{Context, Result, ensure};
use flyhigh_engine::{
    Engine, EngineOptions, Model, SessionOptions,
    stream::{Generated, Stream, StreamOptions},
};
use serde_json::json;
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path,
    time::Instant,
};
use windows::Win32::Foundation::HANDLE;
#[allow(dead_code)]
#[path = "../engine/render/frayxel/mod.rs"]
mod frayxel;
#[allow(dead_code)]
#[path = "../engine/render/rife/mod.rs"]
mod rife;

fn main() -> Result<()> {
    let e = Engine::new(&EngineOptions {
        backend: Some(wgpu::Backends::DX12),
        autotune: false,
        ..Default::default()
    })?;
    let g = e.gpu();
    println!("DX12: {}", g.adapter.get_info().name);
    let (w, h) = (768, 432);
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let layout = wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(w * 4),
        rows_per_image: None,
    };
    let buf = g.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (w * h * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let dst = Path::new("target/promo-v2");
    fs::create_dir_all(dst)?;
    let frames = (0..=120)
        .map(|i| fs::read(format!("target/rail/src{i}.rgba")))
        .collect::<std::io::Result<Vec<_>>>()?;
    ensure!(frames.iter().all(|a| a.len() == (w * h * 4) as usize));
    let write = |out: &mut BufWriter<fs::File>, tex: &wgpu::Texture| -> Result<()> {
        let mut enc = g.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout,
            },
            size,
        );
        g.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        g.device.poll(wgpu::PollType::wait_indefinitely())?;
        out.write_all(&buf.slice(..).get_mapped_range()?)?;
        buf.unmap();
        Ok(())
    };
    for name in [
        "flyhighfg2",
        "fsfg-base",
        "frayxel",
        "rife",
        "fsfg-lite",
        "fsfg-pro",
        "six",
        "cut",
    ] {
        let factor = if name == "six" { 6 } else { 2 };
        let mut input = frames.clone();
        let mut six_base = frames.clone();
        if name == "cut" {
            input = (0..=48)
                .map(|i| fs::read(dst.join(format!("car{i}.rgba"))))
                .collect::<std::io::Result<Vec<_>>>()?;
            input.insert(0, frames[120].clone());
        }
        if name == "six" {
            input = frames[20..=85].to_vec();
            six_base = frames[20..=85].to_vec();
        }
        let mut out = BufWriter::new(fs::File::create(dst.join(format!("{name}.rgba")))?);
        let mut stream = None;
        let mut fx = None;
        let mut video = None;
        match name {
            "frayxel" | "six" => {
                let v = frayxel::Frayxel::new(
                    &e,
                    w,
                    h,
                    factor,
                    false,
                    false,
                    frayxel::Options {
                        balanced: true,
                        ..Default::default()
                    },
                )?;
                println!("{}", v.stats());
                ensure!(
                    v.stats()["model"] == "Frayxel Balanced",
                    "Balanced not supported"
                );
                fx = Some(v);
            }
            "rife" | "cut" => {
                video = Some(rife::Rife::new(
                    &e,
                    rife::Variant::V422Lite,
                    w,
                    h,
                    1,
                    0,
                    true,
                )?)
            }
            _ => {
                let model = if name.starts_with("fsfg-") {
                    Model::from_bytes(
                        &fs::read(format!("models/{name}/graph.json"))?,
                        &fs::read(format!("models/{name}/manifest.json"))?,
                        fs::read(format!("models/{name}/motion.bin"))?,
                    )?
                } else {
                    Model::from_dir(Path::new("vendor/flyhigh/models/flyhighfg2"))?
                };
                let mut opts = SessionOptions::new(w, h);
                opts.fast_render = true;
                opts.internal = flyhigh_engine::Internal::Frame;
                opts.k = 1;
                opts.repair = 0;
                opts.refine = false;
                opts.pin = false;
                opts.blend = flyhigh_engine::Blend::Soft;
                opts.contrail = flyhigh_engine::Contrail::Off;
                stream = Some(Stream::open(
                    &e,
                    &model,
                    &opts,
                    &StreamOptions {
                        inputs: 3,
                        outputs: 1,
                        ..Default::default()
                    },
                )?);
            }
        }
        if name == "six" {
            out.write_all(&six_base[0])?;
        }
        for (i, src) in input.iter().enumerate() {
            let pts = 1000. + i as f64 * 1000. / 30.;
            let upload = |t: &wgpu::Texture| {
                if t.format() == wgpu::TextureFormat::Bgra8Unorm {
                    let mut bgra = src.clone();
                    for px in bgra.chunks_exact_mut(4) {
                        px.swap(0, 2);
                    }
                    g.queue.write_texture(t.as_image_copy(), &bgra, layout, size);
                } else {
                    g.queue.write_texture(t.as_image_copy(), src, layout, size);
                }
            };
            if let Some(s) = stream.as_mut() {
                upload(s.input_texture(i % 3));
                s.push(g, i % 3, pts)?;
                if i == 0 {
                    continue;
                }
                ensure!(
                    matches!(s.generate(g, 0.5, 0)?, Generated::Written),
                    "no midpoint at {i}"
                );
                write(&mut out, s.output_texture(0))?;
            } else if let Some(f) = fx.as_mut() {
                upload(&f.input);
                let mask = f.record(&e, pts, i == 0)?;
                if i == 0 {
                    continue;
                }
                ensure!(mask == (1 << (factor - 1)) - 1, "missing Frayxel frame {i}");
                for tex in &f.outputs {
                    write(&mut out, tex)?;
                }
                if name == "six" {
                    out.write_all(&six_base[i])?;
                }
            } else if let Some(r) = video.as_mut() {
                upload(r.next_input());
                let state = r.push_frame(&e, true, true)?;
                if i == 0 {
                    continue;
                }
                if name == "cut" && i == 1 {
                    println!("RIFE train to car: {state:?}");
                    ensure!(matches!(state, rife::PushOutcome::SceneCut), "no cut");
                    continue;
                }
                ensure!(
                    matches!(state, rife::PushOutcome::Pair),
                    "RIFE skipped {i}: {state:?}"
                );
                write(&mut out, r.generate_phase(&e, 0, 0.5)?)?;
            }
        }
        out.flush()?;
        println!(
            "{name}: {} generated frames",
            out.get_ref().metadata()?.len() / (w * h * 4) as u64
        );
    }
    Ok(())
}
