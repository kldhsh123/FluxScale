use super::*;
// Adapted from FlyHigh interop::import for WGC scRGB. Only import textures we
// created on this adapter with the matching size and FP16 format.
pub(super) unsafe fn import_scrgb(
    engine: &Engine,
    handle: windows::Win32::Foundation::HANDLE,
    width: u32,
    height: u32,
) -> Result<wgpu::Texture> {
    use wgpu::hal::api::Dx12;
    use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
    let device = &engine.gpu().device;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let format = wgpu::TextureFormat::Rgba16Float;
    let dimension = wgpu::TextureDimension::D2;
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
    Ok(unsafe {
        device.create_texture_from_hal::<Dx12>(
            raw,
            &wgpu::TextureDescriptor {
                label: Some("WGC scRGB"),
                size,
                format,
                dimension,
                mip_level_count: 1,
                sample_count: 1,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::TextureUses::UNINITIALIZED,
        )
    })
}
