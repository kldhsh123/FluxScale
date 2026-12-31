use super::*;
// Adapted from FlyHigh interop::import for WGC scRGB. Only import textures we
// created on this adapter with the matching size and FP16 format.
pub(super) unsafe fn import_scrgb(
    engine: &Engine,
    handle: windows::Win32::Foundation::HANDLE,
    width: u32,
    height: u32,
) -> Result<wgpu::Texture> {
    use wgpu::hal::api::{Dx12, Vulkan};
    use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
    let gpu = engine.gpu();
    let device = &gpu.device;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = wgpu::TextureFormat::Rgba16Float;
    let dimension = wgpu::TextureDimension::D2;
    let wgpu_desc = wgpu::TextureDescriptor {
        label: Some("WGC scRGB"),
        size,
        format,
        dimension,
        mip_level_count: 1,
        sample_count: 1,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    };
    if gpu.adapter.get_info().backend == wgpu::Backend::Dx12 {
        let raw = unsafe {
            let hal = device.as_hal::<Dx12>().context("engine.dx")?;
            let mut resource: Option<ID3D12Resource> = None;
            hal.raw_device().OpenSharedHandle(handle, &mut resource)?;
            wgpu::hal::dx12::Device::texture_from_raw(
                resource.context("engine.dx")?,
                format,
                dimension,
                size,
                1,
                1,
            )
        };
        return Ok(unsafe {
            device.create_texture_from_hal::<Dx12>(
                raw,
                &wgpu_desc,
                wgpu::TextureUses::UNINITIALIZED,
            )
        });
    }
    ensure!(interop::d3d11_import_supported(engine), "engine.vkInterop");
    let hal_desc = wgpu::hal::TextureDescriptor {
        label: Some("WGC scRGB"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension,
        format,
        usage: wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COPY_SRC,
        memory_flags: wgpu::hal::MemoryFlags::empty(),
        view_formats: vec![],
    };
    let raw = unsafe {
        let hal = device.as_hal::<Vulkan>().context("engine.dx")?;
        hal.texture_from_d3d11_shared_handle(handle, &hal_desc)
            .map_err(|e| anyhow::anyhow!("engine.captureInit {e:?}"))?
    };
    Ok(unsafe {
        device.create_texture_from_hal::<Vulkan>(
            raw,
            &wgpu_desc,
            wgpu::TextureUses::UNINITIALIZED,
        )
    })
}
