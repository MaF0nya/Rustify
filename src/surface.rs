//! The surfaces that Windows puts together, and drawing on them.
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub fn new_surface(composition: &IDCompositionDesktopDevice, width: i32, height: i32) -> Result<IDCompositionSurface> {
    unsafe { composition.CreateSurface(width as u32, height as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED) }
}

pub fn draw_on(surface: &IDCompositionSurface, paint: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
    unsafe {
        let mut at = POINT::default();
        let context: ID2D1DeviceContext = surface.BeginDraw(None, &mut at)?;
        context.SetDpi(96.0, 96.0);
        context.SetTransform(&windows_numerics::Matrix3x2::translation(at.x as f32, at.y as f32));
        context.Clear(Some(&D2D1_COLOR_F::default()));
        paint(&context);
        surface.EndDraw()
    }
}

pub fn client_size(window: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe { let _ = GetClientRect(window, &mut r); }
    (r.right, r.bottom)
}
