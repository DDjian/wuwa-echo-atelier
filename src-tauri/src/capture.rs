use anyhow::{ensure, Result};
use vision::{Region, RgbImage, DETAIL, TRAIN};
use windows::{
    core::{factory, Interface},
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dwm::*,
            Dxgi::{Common::*, IDXGIDevice},
            Gdi::ClientToScreen,
        },
        System::WinRT::{Direct3D11::*, Graphics::Capture::*},
        UI::WindowsAndMessaging::*,
    },
};
pub struct Capture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    ctx: ID3D11DeviceContext,
    staging: [ID3D11Texture2D; 2],
    offset: (u32, u32),
    size: (i32, i32),
    pub scale: f32,
    pub client: (i32, i32),
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
impl Capture {
    pub unsafe fn open(hwnd: HWND) -> Result<Self> {
        let interop: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
        let item: GraphicsCaptureItem = interop.CreateForWindow(hwnd)?;
        let sz = item.Size()?;
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )?;
        let dev = dev.unwrap();
        let device: IDirect3DDevice =
            CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            sz,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect)?;
        let mut pt = POINT::default();
        ensure!(ClientToScreen(hwnd, &mut pt).as_bool());
        let mut bounds = RECT::default();
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut bounds as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )?;
        if bounds.right - bounds.left != sz.Width || bounds.bottom - bounds.top != sz.Height {
            GetWindowRect(hwnd, &mut bounds)?;
        }
        let client = (rect.right, rect.bottom);
        let (x, y) = if client == (sz.Width, sz.Height) {
            (0, 0)
        } else {
            (pt.x - bounds.left, pt.y - bounds.top)
        };
        ensure!(
            x >= 0
                && y >= 0
                && client.0 >= 960
                && client.1 >= 540
                && x + client.0 <= sz.Width
                && y + client.1 <= sz.Height,
            "invalid client bounds"
        );
        let scale = (client.0 as f32 / 2000.).min(client.1 as f32 / 1125.);
        let offset = (
            (x + (client.0 - (2000. * scale).round() as i32) / 2) as u32,
            (y + (client.1 - (1125. * scale).round() as i32) / 2) as u32,
        );
        let stage = |r: Region| -> Result<ID3D11Texture2D> {
            let Region(_, _, w, h) = r.scale(scale);
            let mut tex = None;
            dev.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as _,
                    ..Default::default()
                },
                None,
                Some(&mut tex),
            )?;
            Ok(tex.unwrap())
        };
        let staging = [stage(DETAIL)?, stage(TRAIN)?];
        session.StartCapture()?;
        Ok(Self {
            pool,
            session,
            ctx: ctx.unwrap(),
            staging,
            offset,
            size: (sz.Width, sz.Height),
            scale,
            client,
        })
    }
    pub unsafe fn grab(&self, hwnd: HWND) -> Result<Option<[RgbImage; 2]>> {
        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc)?;
        ensure!(self.client == (rc.right, rc.bottom), "client resized");
        let Ok(mut frame) = self.pool.TryGetNextFrame() else {
            return Ok(None);
        };
        if let Ok(newer) = self.pool.TryGetNextFrame() {
            frame.Close()?;
            frame = newer
        }
        let size = frame.ContentSize()?;
        ensure!(self.size == (size.Width, size.Height), "frame resized");
        let texture: ID3D11Texture2D = frame
            .Surface()?
            .cast::<IDirect3DDxgiInterfaceAccess>()?
            .GetInterface()?;
        let get = |i: usize, roi: Region| -> Result<RgbImage> {
            let Region(x, y, w, h) = roi.scale(self.scale);
            let (left, top) = (x + self.offset.0, y + self.offset.1);
            let tex = &self.staging[i];
            self.ctx.CopySubresourceRegion(
                tex,
                0,
                0,
                0,
                0,
                &texture,
                0,
                Some(&D3D11_BOX {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                    front: 0,
                    back: 1,
                }),
            );
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(tex, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut im = RgbImage::new(w, h);
            for (y, row) in im.as_mut().chunks_exact_mut(w as usize * 3).enumerate() {
                let src = std::slice::from_raw_parts(
                    m.pData.cast::<u8>().add(y * m.RowPitch as usize),
                    w as usize * 4,
                );
                for (p, b) in row.chunks_exact_mut(3).zip(src.chunks_exact(4)) {
                    p.copy_from_slice(&[b[2], b[1], b[0]])
                }
            }
            self.ctx.Unmap(tex, 0);
            Ok(im)
        };
        let images = [get(0, DETAIL)?, get(1, TRAIN)?];
        frame.Close()?;
        Ok(Some(images))
    }
}
