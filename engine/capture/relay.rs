use super::*;
use windows::{
    Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, Fxc::D3DCompile},
    core::s,
};

pub fn scaled(w: u32, h: u32, limit: u32) -> (u32, u32) {
    if limit == 0 || h <= limit {
        return (w, h);
    }
    (
        ((w as u64 * limit as u64 / h as u64) as u32 & !1).max(2),
        limit,
    )
}
fn texture(d: &ID3D11Device5, desc: D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
    let mut t = None;
    unsafe { d.CreateTexture2D(&desc, None, Some(&mut t))? }
    t.context("engine.transfer")
}
struct Scale {
    input: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    target: ID3D11RenderTargetView,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    viewport: D3D11_VIEWPORT,
}
impl Scale {
    fn new(
        d: &ID3D11Device5,
        src: D3D11_TEXTURE2D_DESC,
        out: &ID3D11Texture2D,
        desc: D3D11_TEXTURE2D_DESC,
    ) -> Result<Self> {
        let input = texture(
            d,
            D3D11_TEXTURE2D_DESC {
                MiscFlags: 0,
                ..src
            },
        )?;
        let shader=b"Texture2D image:register(t0); SamplerState linearClamp:register(s0);
    float4 vs(uint id:SV_VertexID,out float2 uv:TEXCOORD):SV_Position{
        uv=float2((id<<1)&2,id&2);return float4(uv*float2(2,-2)+float2(-1,1),0,1);
    }
    float4 ps(float4 p:SV_Position,float2 uv:TEXCOORD):SV_Target{return image.SampleLevel(linearClamp,uv,0);}";
        let compile =
            |entry: windows::core::PCSTR, profile: windows::core::PCSTR| -> Result<Vec<u8>> {
                let mut b = None;
                unsafe {
                    D3DCompile(
                        shader.as_ptr().cast(),
                        shader.len(),
                        windows::core::PCSTR::null(),
                        None,
                        None,
                        entry,
                        profile,
                        0,
                        0,
                        &mut b,
                        None,
                    )?;
                    let b = b.context("shader")?;
                    Ok(
                        std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize())
                            .to_vec(),
                    )
                }
            };
        let (mut vs, mut ps, mut view, mut target, mut sampler) = (None, None, None, None, None);
        unsafe {
            d.CreateVertexShader(&compile(s!("vs"), s!("vs_5_0"))?, None, Some(&mut vs))?;
            d.CreatePixelShader(&compile(s!("ps"), s!("ps_5_0"))?, None, Some(&mut ps))?;
            d.CreateShaderResourceView(&input, None, Some(&mut view))?;
            d.CreateRenderTargetView(out, None, Some(&mut target))?;
            d.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxAnisotropy: 1,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
        }
        Ok(Self {
            input,
            vs: vs.context("vs")?,
            ps: ps.context("ps")?,
            view: view.context("view")?,
            target: target.context("target")?,
            sampler: sampler.context("sampler")?,
            viewport: D3D11_VIEWPORT {
                Width: desc.Width as f32,
                Height: desc.Height as f32,
                MaxDepth: 1.,
                ..Default::default()
            },
        })
    }
    fn draw(&self, c: &ID3D11DeviceContext4) {
        unsafe {
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetViewports(Some(&[self.viewport]));
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetShaderResources(0, Some(&[Some(self.view.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.OMSetRenderTargets(Some(&[Some(self.target.clone())]), None);
            c.Draw(3, 0);
            c.OMSetRenderTargets(None, None);
            c.PSSetShaderResources(0, Some(&[None]));
        }
    }
}
pub(super) struct Relay {
    pub device: ID3D11Device5,
    ctx: ID3D11DeviceContext4,
    image: ID3D11Texture2D,
    scale: Option<Scale>,
    path: Path,
}
enum Path {
    Cpu(ID3D11Texture2D),
    Gpu(Box<bridge::Link>),
}
impl Relay {
    pub fn new(
        engine: &Engine,
        from: &IDXGIAdapter1,
        source: D3D11_TEXTURE2D_DESC,
        desc: D3D11_TEXTURE2D_DESC,
        slots: &[Slot],
        direct: bool,
    ) -> Result<Self> {
        let (device, ctx) = adapter::d3d11(from)?;
        let image = texture(
            &device,
            D3D11_TEXTURE2D_DESC {
                BindFlags: desc.BindFlags | D3D11_BIND_RENDER_TARGET.0 as u32,
                ..desc
            },
        )?;
        let scale = (source.Height != desc.Height)
            .then(|| Scale::new(&device, source, &image, desc))
            .transpose()?;
        let path = if direct {
            Path::Gpu(Box::new(bridge::Link::new(
                engine, from, &device, &image, slots, desc,
            )?))
        } else {
            Path::Cpu(texture(
                &device,
                D3D11_TEXTURE2D_DESC {
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    BindFlags: 0,
                    MiscFlags: 0,
                    ..desc
                },
            )?)
        };
        Ok(Self {
            device,
            ctx,
            image,
            scale,
            path,
        })
    }
    pub fn send(
        &mut self,
        src: &ID3D11Texture2D,
        region: Option<*const D3D11_BOX>,
        ctx: &ID3D11DeviceContext4,
        index: usize,
        out: &ID3D11Texture2D,
    ) -> Result<()> {
        unsafe {
            let input = self.scale.as_ref().map_or(&self.image, |s| &s.input);
            self.ctx
                .CopySubresourceRegion(input, 0, 0, 0, 0, src, 0, region);
            if let Some(s) = &self.scale {
                s.draw(&self.ctx)
            }
            match &mut self.path {
                Path::Gpu(link) => link.send(&self.ctx, index)?,
                Path::Cpu(staging) => {
                    self.ctx.CopyResource(&*staging, &self.image);
                    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                    self.ctx
                        .Map(&*staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                    ctx.UpdateSubresource(out, 0, None, mapped.pData, mapped.RowPitch, 0);
                    self.ctx.Unmap(&*staging, 0);
                }
            }
        }
        Ok(())
    }
}
#[test]
fn transfer_limits() {
    assert_eq!(scaled(3840, 2160, 1440), (2560, 1440));
    assert_eq!(scaled(3440, 1440, 1080), (2580, 1080));
    assert_eq!(scaled(1280, 720, 1080), (1280, 720));
    assert_eq!(scaled(3840, 2160, 0), (3840, 2160));
}
