// Feed the same FlyHigh Stream used by the renderer and read back actual 4x intermediate frames.
use anyhow::{Result, ensure};
use flyhigh_engine::{
    Engine, EngineOptions, Model, SessionOptions,
    stream::{Generated, Stream, StreamOptions},
};
fn main() -> Result<()> {
    let e = Engine::new(&EngineOptions {
        backend: Some(wgpu::Backends::DX12),
        autotune: false,
        ..Default::default()
    })?;
    let g = e.gpu();
    let model = Model::from_dir(std::path::Path::new("vendor/flyhigh/models"))?;
    let (w, h) = (448, 256);
    let mut s = Stream::open(
        &e,
        &model,
        &SessionOptions::new(w, h),
        &StreamOptions {
            inputs: 3,
            outputs: 1,
            ..Default::default()
        },
    )?;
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
    for i in 0..=48 {
        let slot = i % 3;
        g.queue.write_texture(
            s.input_texture(slot).as_image_copy(),
            &std::fs::read(format!("target/demo/src{i}.rgba"))?,
            layout,
            size,
        );
        s.push(g, slot, i as f64 * 1000. / 12.)?;
        if i == 0 {
            continue;
        }
        for phase in 1..=3 {
            ensure!(
                matches!(s.generate(g, phase as f32 / 4., 0)?, Generated::Written),
                "no phase {phase} for pair {i}"
            );
            let mut enc = g.device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(
                s.output_texture(0).as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout,
                },
                size,
            );
            g.queue.submit([enc.finish()]);
            buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            g.device.poll(wgpu::PollType::wait_indefinitely())?;
            std::fs::write(
                format!("target/demo/mid{i}-{phase}.rgba"),
                &*buf.slice(..).get_mapped_range()?,
            )?;
            buf.unmap();
        }
    }
    Ok(())
}
