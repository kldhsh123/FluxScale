//! One in-flight frame per capture worker. Each copy queue returns resources to COMMON.
//! Fence completion protects allocator reuse and the shared row-major buffer.
use super::*;
use std::mem::ManuallyDrop;
use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_11_0, Direct3D12::*};
struct Lane {
    queue: ID3D12CommandQueue,
    alloc: ID3D12CommandAllocator,
    cmd: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    buffer: ID3D12Resource,
    _heap: ID3D12Heap,
}
impl Lane {
    fn new(device: &ID3D12Device, buffer: ID3D12Resource, heap: ID3D12Heap) -> Result<Self> {
        unsafe {
            let kind = D3D12_COMMAND_LIST_TYPE_COPY;
            let queue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: kind,
                ..Default::default()
            })?;
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
            let cmd: ID3D12GraphicsCommandList = device.CreateCommandList(0, kind, &alloc, None)?;
            cmd.Close()?;
            Ok(Self {
                queue,
                alloc,
                cmd,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                buffer,
                _heap: heap,
            })
        }
    }
    fn copy(
        &self,
        texture: &ID3D12Resource,
        footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
        upload: bool,
        serial: u64,
    ) -> Result<()> {
        unsafe {
            self.alloc.Reset()?;
            self.cmd.Reset(&self.alloc, None)?;
            let mut tex = D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(Some(texture.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                ..Default::default()
            };
            let mut buf = D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(Some(self.buffer.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                ..Default::default()
            };
            buf.Anonymous.PlacedFootprint = footprint;
            let (dst, src) = if upload { (&buf, &tex) } else { (&tex, &buf) };
            self.cmd.CopyTextureRegion(dst, 0, 0, 0, src, None);
            ManuallyDrop::drop(&mut tex.pResource);
            ManuallyDrop::drop(&mut buf.pResource);
            self.cmd.Close()?;
            self.queue.ExecuteCommandLists(&[Some(self.cmd.cast()?)]);
            self.queue.Signal(&self.fence, serial)?;
            let start = Instant::now();
            loop {
                let done = self.fence.GetCompletedValue();
                ensure!(done != u64::MAX, "engine.lost");
                if done >= serial {
                    return Ok(());
                }
                ensure!(start.elapsed() < Duration::from_secs(2), "engine.timeout");
                std::thread::yield_now();
            }
        }
    }
}
fn open(
    device: &ID3D12Device,
    handle: windows::Win32::Foundation::HANDLE,
) -> Result<ID3D12Resource> {
    unsafe {
        let mut resource = None;
        let result = device.OpenSharedHandle(handle, &mut resource);
        CloseHandle(handle)?;
        result?;
        resource.context("engine.transfer")
    }
}
fn import(device: &ID3D12Device, tex: &ID3D11Texture2D) -> Result<ID3D12Resource> {
    let r: IDXGIResource1 = tex.cast()?;
    open(device, unsafe {
        r.CreateSharedHandle(
            None,
            DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
            PCWSTR::null(),
        )?
    })
}
pub(super) struct Link {
    src: Lane,
    dst: Lane,
    input: ID3D12Resource,
    outputs: Vec<ID3D12Resource>,
    layout: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    fence: ID3D11Fence,
    serial: u64,
}
impl Link {
    pub fn new(
        engine: &Engine,
        adapter: &IDXGIAdapter1,
        d: &ID3D11Device5,
        tex: &ID3D11Texture2D,
        slots: &[Slot],
        desc: D3D11_TEXTURE2D_DESC,
    ) -> Result<Self> {
        unsafe {
            let mut source = None;
            D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut source)?;
            let source: ID3D12Device = source.context("engine.transfer")?;
            let dest = engine
                .gpu()
                .device
                .as_hal::<wgpu::hal::api::Dx12>()
                .context("engine.dx")?
                .raw_device()
                .clone();
            let pitch = (desc.Width
                * if desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                    8
                } else {
                    4
                })
            .next_multiple_of(256);
            let layout = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: desc.Format,
                    Width: desc.Width,
                    Height: desc.Height,
                    Depth: 1,
                    RowPitch: pitch,
                },
            };
            let props = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_CUSTOM,
                CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
                MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
                CreationNodeMask: 1,
                VisibleNodeMask: 1,
            };
            let resource = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: pitch as u64 * desc.Height as u64,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER,
                ..Default::default()
            };
            let size = resource.Width.next_multiple_of(65536);
            let mut heap = None;
            source
                .CreateHeap(
                    &D3D12_HEAP_DESC {
                        SizeInBytes: size,
                        Properties: props,
                        Alignment: 0,
                        Flags: D3D12_HEAP_FLAG_SHARED | D3D12_HEAP_FLAG_SHARED_CROSS_ADAPTER,
                    },
                    &mut heap,
                )
                .context("D3D12 CreateHeap")?;
            let heap: ID3D12Heap = heap.context("shared heap")?;
            let handle = source
                .CreateSharedHandle(&heap, None, 0x10000000, PCWSTR::null())
                .context("D3D12 CreateSharedHandle")?;
            let mut peer = None;
            let opened = dest.OpenSharedHandle(handle, &mut peer);
            CloseHandle(handle)?;
            opened.context("D3D12 OpenSharedHandle")?;
            let peer: ID3D12Heap = peer.context("destination heap")?;
            let make = |device: &ID3D12Device, heap: &ID3D12Heap| {
                let mut buf = None;
                device
                    .CreatePlacedResource(
                        heap,
                        0,
                        &resource,
                        D3D12_RESOURCE_STATE_COMMON,
                        None,
                        &mut buf,
                    )
                    .context("D3D12 CreatePlacedResource")?;
                buf.context("shared buffer")
            };
            let buf = make(&source, &heap)?;
            let other = make(&dest, &peer)?;
            let mut fence = None;
            d.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
            // Each DXGI resource permits only one CreateSharedHandle. The slot was already imported.
            let outputs = slots
                .iter()
                .map(|s| {
                    Ok(s.imported
                        .as_hal::<wgpu::hal::api::Dx12>()
                        .context("engine.dx")?
                        .raw_resource()
                        .clone())
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Self {
                src: Lane::new(&source, buf, heap).context("source queue")?,
                dst: Lane::new(&dest, other, peer).context("destination queue")?,
                input: import(&source, tex).context("capture texture")?,
                outputs,
                layout,
                fence: fence.context("engine.transfer")?,
                serial: 0,
            })
        }
    }
    pub fn send(&mut self, ctx: &ID3D11DeviceContext4, index: usize) -> Result<()> {
        self.serial += 1;
        unsafe {
            ctx.Signal(&self.fence, self.serial)?;
            ctx.Flush();
            let start = Instant::now();
            loop {
                let n = self.fence.GetCompletedValue();
                ensure!(n != u64::MAX, "engine.lost");
                if n >= self.serial {
                    break;
                }
                ensure!(start.elapsed() < Duration::from_secs(2), "engine.timeout");
                std::thread::yield_now();
            }
        }
        self.src.copy(&self.input, self.layout, true, self.serial)?;
        self.dst
            .copy(&self.outputs[index], self.layout, false, self.serial)
    }
}
