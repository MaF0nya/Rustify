//! The window itself: a frame without a system title bar, and the three layers in it.
//! From the bottom up: the sky, the turning cover, the interface. Windows puts them together, so only
//! what changes is drawn.
use crate::backdrop::Backdrop;
use crate::assets::Assets;
use crate::course::{Course, Digits};
use crate::draw::{Color, Draw, Rect};
use crate::dust::Dust;
use crate::pulse::Ring;
use crate::sky_layer::SkyLayer;
use crate::stage::{Jumpers, Skin, Stage, TILT, Wheel};
pub use crate::surface::{client_size, draw_on, new_surface};
use crate::verses::Verses;
use std::mem::size_of;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::{Common::*, IDXGIDevice3};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, SetWindowTheme};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, Result, w};

pub const BAR: f32 = 64.0; // the top bar moves the window

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit { Client, Caption, Left, Right, Top, Bottom, TopLeft, TopRight, BottomLeft, BottomRight }

/// What the mouse is over, in pixels of the window. `button` says that something to press is there.
pub fn hit_test(x: i32, y: i32, size: (i32, i32), dpi: u32, button: bool) -> Hit {
    let edge = 6 * dpi as i32 / 96;
    let (left, right, top, bottom) = (x < edge, x >= size.0 - edge, y < edge, y >= size.1 - edge);
    match (left, right, top, bottom) {
        (true, _, true, _) => Hit::TopLeft,
        (_, true, true, _) => Hit::TopRight,
        (true, _, _, true) => Hit::BottomLeft,
        (_, true, _, true) => Hit::BottomRight,
        (true, ..) => Hit::Left,
        (_, true, ..) => Hit::Right,
        (_, _, true, _) => Hit::Top,
        (.., true) => Hit::Bottom,
        _ if (y as f32) < BAR * dpi as f32 / 96.0 && !button => Hit::Caption,
        _ => Hit::Client,
    }
}

/// Where the window opens: at its old place if the top bar can be reached there, else on the first screen.
pub fn clamp_place(saved: RECT, screens: &[RECT]) -> RECT {
    let seen = |s: &RECT| {
        let width = saved.right.min(s.right) - saved.left.max(s.left);
        width >= 200 && saved.top >= s.top - 8 && saved.top + 64 <= s.bottom
    };
    let Some(first) = screens.first() else { return saved };
    if screens.iter().any(seen) { return saved; }
    let (width, height) = ((saved.right - saved.left).min(first.right - first.left), (saved.bottom - saved.top).min(first.bottom - first.top));
    let (left, top) = ((first.left + first.right - width) / 2, (first.top + first.bottom - height) / 2);
    RECT { left, top, right: left + width, bottom: top + height }
}

/// Pulls a window that is moved to the edges of the screen when it comes near them.
pub fn snap(place: RECT, screen: RECT, near: i32) -> RECT {
    let pull = |from: i32, to: i32, first: i32, last: i32| if (from - first).abs() < near { first - from } else if (last - to).abs() < near { last - to } else { 0 };
    let (x, y) = (pull(place.left, place.right, screen.left, screen.right), pull(place.top, place.bottom, screen.top, screen.bottom));
    RECT { left: place.left + x, right: place.right + x, top: place.top + y, bottom: place.bottom + y }
}

/// The work areas of all monitors, the main one first.
pub fn screens() -> Vec<RECT> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> windows::core::BOOL {
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let list = &mut *(list.0 as *mut Vec<RECT>);
                if info.dwFlags & MONITORINFOF_PRIMARY != 0 { list.insert(0, info.rcWork) } else { list.push(info.rcWork) }
            }
        }
        true.into()
    }
    let mut list = Vec::new();
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut _ as isize)); }
    list
}

/// Everything that is lost when the graphics driver restarts.
pub struct Layers {
    pub device: ID2D1Device,
    pub dxgi: IDXGIDevice3,
    pub composition: IDCompositionDesktopDevice,
    target: Option<IDCompositionTarget>,
    pub sky: SkyLayer,
    pub backdrop: Backdrop,
    pub wheel: Wheel,
    pub stage: Stage,
    pub verses: Verses,
    pub jumpers: Jumpers,
    pub course: Course<BarLook>,
    pub digits: Digits,
    pub needle: Option<Needle>,
    pub dust: Dust,
    pub ghost: IDCompositionVisual2, // what the mouse carries
    pub ring: Ring,
}

/// All that the look of the bar of the song depends on: its place, how much it is lit, its colours, the parts, the cuts, the cut that is being chosen, the length.
pub type BarLook = (Rect, f32, f32, [Color; 2], Vec<u32>, Vec<(u32, u32)>, Option<(u32, u32)>, u32);
/// What runs over the picture of the song in the window of a cut: the sheet it is on, how often it was drawn, and the part of the song it was drawn for.
pub struct Needle { pub on: IDCompositionVisual2, pub course: Course<u32>, pub drawn: u32, pub view: (f32, f32) }

impl Layers {
    pub fn create(window: HWND, factory: &ID2D1Factory1) -> Result<Layers> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
            let dxgi: IDXGIDevice3 = device.unwrap().cast()?;
            let device = factory.CreateDevice(&dxgi)?;
            let composition: IDCompositionDesktopDevice = DCompositionCreateDevice2(&device)?;
            let target = composition.CreateTargetForHwnd(window, true)?;
            let root = composition.CreateVisual()?;
            let sky = SkyLayer::create(&composition)?;
            let backdrop = Backdrop::create(&composition)?;
            let (course, digits) = (Course::create(&composition)?, Digits::create(&composition)?);
            let (wheel, stage, verses, jumpers) = (Wheel::create(&composition)?, Stage::create(&composition, crate::ui::SHEETS)?, Verses::create(&composition)?, Jumpers::create(&composition)?);
            let (ghost, ring, dust) = (composition.CreateVisual()?, Ring::create(&composition)?, Dust::create(&composition)?);
            for layer in [&sky.root, &backdrop.root, &wheel.root, &ring.root, &stage.root, &course.root, &digits.root, &verses.root, &jumpers.root, &dust.root, &stage.over, &ghost] { root.AddVisual(layer, false, None)?; }
            target.SetRoot(&root)?;
            Ok(Layers { device, dxgi, composition, target: Some(target), sky, backdrop, wheel, stage, verses, jumpers, course, digits, needle: None, dust, ghost, ring })
        }
    }

    /// After a restart of the graphics driver everything is made anew.
    pub fn renew(&mut self, window: HWND, factory: &ID2D1Factory1) -> Result<()> {
        self.target = None; // a window has only one
        *self = Layers::create(window, factory)?;
        Ok(())
    }

    /// The graphics driver was restarted or updated: everything has to be made anew.
    pub fn lost(&self) -> bool { unsafe { self.dxgi.cast::<ID3D11Device>().and_then(|d| d.GetDeviceRemovedReason()).is_err() } }

    pub fn commit(&self) -> Result<()> { unsafe { self.composition.Commit() } }

    /// Gives back the memory of pictures that were only needed to fill a surface.
    pub fn trim(&self) { unsafe { self.device.ClearResources(0); self.dxgi.Trim(); } }

    /// Waits for the next picture of the monitor that the window is on. The compositor's own pace is that of the fastest monitor:
    /// on another one a page that moves would be shown at uneven places of its way.
    pub fn wait_frame(&self, window: HWND) -> Result<()> {
        unsafe {
            let (monitor, adapter) = (MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), self.dxgi.GetAdapter()?);
            for n in 0.. {
                let Ok(output) = adapter.EnumOutputs(n) else { break };
                if output.GetDesc()?.Monitor == monitor { return output.WaitForVBlank(); }
            }
        }
        self.wait()
    }

    /// Waits until the picture that was given last is on the screen.
    pub fn wait(&self) -> Result<()> { unsafe { self.composition.WaitForCommitCompletion() } }

    /// Forgets what has faded or rolled away. True while something is still on its way.
    pub fn sweep(&mut self) -> Result<bool> { Ok(self.sky.sweep()? | self.stage.sweep()? | self.wheel.sweep()? | self.verses.sweep()? | self.backdrop.sweep()? | self.dust.sweep()?) }
}

/// Draws the part `area` of a larger picture: all of the surface (`whole`), or only this place of it.
pub fn draw_in(surface: &IDCompositionSurface, area: RECT, whole: bool, paint: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
    unsafe {
        let mut at = POINT::default();
        let context: ID2D1DeviceContext = surface.BeginDraw(if whole { None } else { Some(&area) }, &mut at)?;
        context.SetDpi(96.0, 96.0);
        context.SetTransform(&windows_numerics::Matrix3x2::translation((at.x - area.left) as f32, (at.y - area.top) as f32));
        context.PushAxisAlignedClip(&D2D_RECT_F { left: area.left as f32, top: area.top as f32, right: area.right as f32, bottom: area.bottom as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
        context.Clear(Some(&D2D1_COLOR_F::default()));
        paint(&context);
        context.PopAxisAlignedClip();
        surface.EndDraw()
    }
}

/// The pictures of a cover, cut out as a disc of `size` pixels, with a ring of light around it that is `ring` pixels wide. Without a picture it is a
/// plate with a note, and without `halo` the one in the middle has no light; else its light is a picture of its own, which can breathe. For the places beside the middle one it fades out between `fade` pixels from its middle, away from the middle one.
#[allow(clippy::too_many_arguments)]
pub fn disc(composition: &IDCompositionDesktopDevice, assets: &Assets, scale: f32, size: u32, ring: u32, pixels: Option<&[u8]>, light: Color, plate: Color, fade: Option<(f32, f32)>, halo: bool) -> Result<Skin> {
    let face = |fade: Option<(f32, f32, f32)>| paint(composition, size + 2 * ring, |context| unsafe {
        let (half, middle) = (size as f32 / 2.0, size as f32 / 2.0 + ring as f32);
        if let Some((from, to, angle)) = fade {
            // the disc stands tilted there, so the direction is turned back
            let (x, y) = (angle.to_radians().cos(), angle.to_radians().sin());
            let stop = |position: f32, a: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } };
            let stops = context.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&[stop(0.0, 0.9), stop(0.3, 0.72), stop(0.7, 0.24), stop(1.0, 0.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let at = |d: f32| windows_numerics::Vector2 { X: middle + d * x, Y: middle + d * y };
            let brush = context.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: at(from), endPoint: at(to) }, None, &stops)?;
            let all = D2D_RECT_F { left: -1e5, top: -1e5, right: 1e5, bottom: 1e5 };
            let layer = D2D1_LAYER_PARAMETERS1 { contentBounds: all, maskTransform: windows_numerics::Matrix3x2::identity(), opacity: 1.0, opacityBrush: std::mem::ManuallyDrop::new(Some(brush.cast()?)), ..Default::default() };
            context.PushLayer(&layer, None);
            drop(std::mem::ManuallyDrop::into_inner(layer.opacityBrush));
        }
        let center = (middle / scale, middle / scale);
        if let Some(pixels) = pixels {
            let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let bitmap = context.CreateBitmap(D2D_SIZE_U { width: size, height: size }, Some(pixels.as_ptr() as _), size * 4, &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
            let brush = context.CreateBitmapBrush(&bitmap, None, None)?;
            brush.SetTransform(&windows_numerics::Matrix3x2::translation(ring as f32, ring as f32));
            context.FillEllipse(&D2D1_ELLIPSE { point: windows_numerics::Vector2 { X: middle, Y: middle }, radiusX: half, radiusY: half }, &brush);
        }
        let d = Draw::new(context, assets, scale)?;
        if pixels.is_none() { d.circle(center, half / scale, plate); d.icon("note24", center, half / scale * 0.6, light.fade(0.7)); }
        if fade.is_some() { d.halo(center, half / scale, light); }
        d.finish();
        if fade.is_some() { context.PopLayer(); }
        Ok(())
    });
    let sides = match fade { Some((from, to)) => Some([face(Some((from, to, 180.0 + TILT)))?, face(Some((from, to, -TILT)))?]), None => None };
    Ok(Skin { whole: face(None)?, sides, glow: glow(composition, size + 2 * ring, size as f32 / 2.0, if halo { light } else { light.fade(0.0) })? })
}

/// The light that breathes behind the cover: as large as the picture of the disc.
fn glow(composition: &IDCompositionDesktopDevice, side: u32, radius: f32, light: Color) -> Result<IDCompositionSurface> {
    paint(composition, side, |context| unsafe {
        let (middle, reach) = (side as f32 / 2.0, side as f32 / 2.0);
        let stops: Vec<D2D1_GRADIENT_STOP> = (0..=12).map(|i| { let t = i as f32 / 12.0; D2D1_GRADIENT_STOP { position: (radius + (reach - radius) * t) / reach, color: light.fade(0.9 * (1.0 - t) * (1.0 - t)).d2d() } }).collect();
        let stops = context.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let center = windows_numerics::Vector2 { X: middle, Y: middle };
        let brush = context.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center, radiusX: reach, radiusY: reach, ..Default::default() }, None, &stops)?;
        context.FillEllipse(&D2D1_ELLIPSE { point: center, radiusX: reach, radiusY: reach }, &brush);
        Ok(())
    })
}

/// A new square surface with something on it.
fn paint(composition: &IDCompositionDesktopDevice, side: u32, paint: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<IDCompositionSurface> {
    let surface = new_surface(composition, side as i32, side as i32)?;
    let mut result = Ok(());
    draw_on(&surface, |context| result = paint(context))?;
    result.map(|_| surface)
}

/// The monitor of the window: all of it, or without the taskbar.
pub fn screen_of(window: HWND, free: bool) -> RECT {
    unsafe {
        let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut about);
        if free { about.rcWork } else { about.rcMonitor }
    }
}

/// How a window stands: its place, and whether it is maximized.
pub type Stand = (RECT, WINDOWPLACEMENT);
pub fn stand(window: HWND) -> Stand {
    let (mut place, mut more) = (RECT::default(), WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() });
    unsafe { let _ = GetWindowRect(window, &mut place); let _ = GetWindowPlacement(window, &mut more); }
    (place, more)
}

/// Puts a window to a place. Windows gives one that is maximized or fills a half of the screen its old size back as soon as it is moved, so that ends first.
pub fn put(window: HWND, place: RECT) {
    let usual = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_SHOWNOACTIVATE.0 as u32, rcNormalPosition: place, ..Default::default() };
    unsafe {
        let _ = SetWindowPlacement(window, &usual);
        let _ = SetWindowPos(window, None, place.left, place.top, place.right - place.left, place.bottom - place.top, SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED);
    }
}

/// Puts it back as it stood.
pub fn put_back(window: HWND, old: Stand) {
    if old.1.showCmd != SW_SHOWMAXIMIZED.0 as u32 { return put(window, old.0); }
    unsafe { let _ = SetWindowPlacement(window, &old.1); let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED); }
}

pub fn create(place: RECT, procedure: WNDPROC, name: &HSTRING) -> Result<HWND> {
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: procedure, hInstance: module, lpszClassName: windows::core::PCWSTR(name.as_ptr()), hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: LoadIconW(Some(module), windows::core::PCWSTR(1 as _)).unwrap_or_default(), style: CS_DBLCLKS, ..Default::default() });
        let window = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW, name, name, WS_OVERLAPPEDWINDOW,
            place.left, place.top, place.right - place.left, place.bottom - place.top, None, None, Some(module), None)?;
        // one pixel of the system frame keeps the shadow and the round corners
        DwmExtendFrameIntoClientArea(window, &MARGINS { cyTopHeight: 1, ..Default::default() })?;
        // beside Discord starry-seam turns that frame off, and then the old theme would cut the upper corners
        SetWindowTheme(window, w!(""), w!(""))?;
        DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as _, size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32)?;
        SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
        Ok(window)
    }
}

/// WM_NCCALCSIZE: the whole window is ours; a maximized one leaves out the part beyond the screen.
pub unsafe fn whole_window(window: HWND, area: &mut RECT) {
    unsafe {
        if !IsZoomed(window).as_bool() { return; }
        let dpi = GetDpiForWindow(window);
        let (x, y) = (GetSystemMetricsForDpi(SM_CXFRAME, dpi), GetSystemMetricsForDpi(SM_CYFRAME, dpi));
        let more = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        area.left += x + more; area.right -= x + more; area.top += y + more; area.bottom -= y + more;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_edges() {
        let at = |x, y| hit_test(x, y, (960, 1032), 96, false);
        assert_eq!([at(0, 500), at(959, 500), at(400, 5), at(400, 1026)], [Hit::Left, Hit::Right, Hit::Top, Hit::Bottom]);
        assert_eq!([at(2, 2), at(958, 2), at(2, 1030), at(958, 1030)], [Hit::TopLeft, Hit::TopRight, Hit::BottomLeft, Hit::BottomRight]);
        assert_eq!([at(6, 6), at(400, 63), at(400, 64)], [Hit::Caption, Hit::Caption, Hit::Client]);
        assert_eq!(hit_test(230, 35, (960, 1032), 96, true), Hit::Client);
        let large = |x, y| hit_test(x, y, (1440, 1548), 144, false);
        assert_eq!([large(8, 700), large(9, 700), large(600, 95), large(600, 96)], [Hit::Left, Hit::Client, Hit::Caption, Hit::Client]);
    }

    #[test]
    fn a_strip_sticks_to_the_edges() {
        let (r, screen) = (|left, top| RECT { left, top, right: left + 400, bottom: top + 80 }, RECT { left: 1920, top: 0, right: 3840, bottom: 1032 });
        assert_eq!([r(1930, 500), r(3430, 940), r(1905, 12), r(2500, 500)].map(|p| snap(p, screen, 20)), [r(1920, 500), r(3440, 952), r(1920, 0), r(2500, 500)]);
    }

    #[test]
    fn place_is_on_screen() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let both = [r(0, 0, 1920, 1032), r(1920, 0, 3840, 1032)];
        assert_eq!(clamp_place(r(2880, 0, 3840, 1032), &both), r(2880, 0, 3840, 1032));
        assert_eq!(clamp_place(r(2880, 0, 3840, 1032), &both[..1]), r(480, 0, 1440, 1032)); // that monitor is gone
        assert_eq!(clamp_place(r(100, 1000, 1060, 2032), &both), r(480, 0, 1440, 1032)); // the bar is below the screen
        assert_eq!(clamp_place(r(-5000, 0, 0, 3000), &both), r(0, 0, 1920, 1032));
    }
}
