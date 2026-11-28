//! Windows Graphics Capture. The frame pool is polled at the output frame
//! rate, so nothing runs between frames.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::core::{IInspectable, Interface, Result};

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const BUFFERS: i32 = 2;

/// Our own copy of the newest frame, kept so it can be encoded again while
/// the screen does not change.
pub(crate) struct Latest {
    pub texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
}

pub(crate) struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt_device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    pool_size: SizeInt32,
    closed: Arc<AtomicBool>,
    item: GraphicsCaptureItem,
    closed_handler: i64,
    latest: Option<Latest>,
}

impl Capture {
    pub fn start(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        item: &GraphicsCaptureItem,
        cursor: bool,
    ) -> Result<Self> {
        let dxgi: IDXGIDevice = device.cast()?;
        let winrt_device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        let size = item.Size()?;
        let pool =
            Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt_device, FORMAT, BUFFERS, size)?;
        let session = pool.CreateCaptureSession(item)?;
        session.SetIsCursorCaptureEnabled(cursor)?;
        // Newer Windows versions allow hiding the yellow capture border.
        let _ = session.SetIsBorderRequired(false);

        let closed = Arc::new(AtomicBool::new(false));
        let flag = closed.clone();
        let closed_handler = item.Closed(
            &TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                flag.store(true, Ordering::Relaxed);
                Ok(())
            }),
        )?;
        session.StartCapture()?;
        Ok(Self {
            device: device.clone(),
            context: context.clone(),
            winrt_device,
            pool,
            session,
            pool_size: size,
            closed,
            item: item.clone(),
            closed_handler,
            latest: None,
        })
    }

    /// True once the window or display being recorded is gone.
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    pub fn latest(&self) -> Option<&Latest> {
        self.latest.as_ref()
    }

    /// Takes over any new frame. Returns true if there was one.
    pub fn poll(&mut self) -> Result<bool> {
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        // An empty pool is reported as an error.
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(older) = newest.replace(frame) {
                older.Close()?;
            }
        }
        let Some(frame) = newest else {
            return Ok(false);
        };
        let content = frame.ContentSize()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let source: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { source.GetDesc(&mut desc) };

        // Right after a window grows, the pool's textures are still smaller.
        let width = (content.Width.max(1) as u32).min(desc.Width);
        let height = (content.Height.max(1) as u32).min(desc.Height);
        let latest = match &mut self.latest {
            Some(latest) if latest.width == width && latest.height == height => latest,
            slot => slot.insert(Latest {
                texture: create_texture(&self.device, width, height)?,
                width,
                height,
            }),
        };
        let area = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: width,
            bottom: height,
            back: 1,
        };
        unsafe {
            self.context.CopySubresourceRegion(
                &latest.texture,
                0,
                0,
                0,
                0,
                &source,
                0,
                Some(&area),
            );
        }
        frame.Close()?;

        if content != self.pool_size && content.Width > 0 && content.Height > 0 {
            self.pool
                .Recreate(&self.winrt_device, FORMAT, BUFFERS, content)?;
            self.pool_size = content;
        }
        Ok(true)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.item.RemoveClosed(self.closed_handler);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn create_texture(device: &ID3D11Device, width: u32, height: u32) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        ..Default::default()
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
    texture.ok_or_else(windows::core::Error::empty)
}
