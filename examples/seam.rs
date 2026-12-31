//! Measures how well a shooting star passes the seam with Discord: cargo run --release --example seam -- PATH-OF-starry-sky.exe
//! Two own windows stand side by side on the second monitor, over everything else: on the left a black one with the
//! real starry-sky over it, on the right the sky of Rustify. In every frame of the monitor the heads of the
//! stars are looked for in both windows and compared with the formula. Nothing outside of the two windows is read.
#[path = "../src/motion.rs"]
#[allow(dead_code)]
mod motion;
#[path = "../src/sky_layer.rs"]
#[allow(dead_code)]
mod sky_layer;
#[path = "../src/surface.rs"]
#[allow(dead_code)]
mod surface;
#[macro_use]
#[path = "../src/words.rs"]
#[allow(dead_code)]
mod words;
#[path = "../src/theme.rs"]
#[allow(dead_code)]
mod theme;

use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::{Common::*, *};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Performance::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result, w};

const HALF: i32 = 20; // half of the side of the piece that is read around a head
const SECONDS: u64 = 12;

unsafe extern "system" fn procedure(window: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { DefWindowProcW(window, message, a, b) } }

fn main() -> Result<()> {
    let program = std::env::args().nth(1).expect("the path of starry-sky.exe");
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        // starry-sky looks for a window with the name of Rustify's class to know what is on the right
        for class in [w!("SeamTest"), w!("Rustify")] { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: class, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() }); }
        let make = |class, left: i32, style| CreateWindowExW(style | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, left, 0, 960, 1032, None, None, None, None);
        let (left, right) = (make(w!("SeamTest"), 1920, WINDOW_EX_STYLE(0))?, make(w!("Rustify"), 2880, WS_EX_NOREDIRECTIONBITMAP)?);
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let mut plain = None;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut plain), None, None)?;
        let composition: IDCompositionDesktopDevice = DCompositionCreateDevice2(&factory.CreateDevice(&plain.unwrap().cast::<IDXGIDevice>()?)?)?;
        let target = composition.CreateTargetForHwnd(right, true)?;
        let mut layer = sky_layer::SkyLayer::create(&composition)?;
        target.SetRoot(&layer.root)?;
        layer.place(&composition, right, [0; 3], [0; 3], true, false)?;
        composition.Commit()?;
        for w in [left, right] { let _ = ShowWindow(w, SW_SHOWNOACTIVATE); let _ = UpdateWindow(w); }
        let mut sky = std::process::Command::new(program).arg((left.0 as isize).to_string()).spawn().expect("starry-sky does not start");

        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
        let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.unwrap(), context.unwrap());
        let monitor = MonitorFromWindow(left, MONITOR_DEFAULTTONEAREST);
        let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
        let output = (0..).map_while(|i| adapter.EnumOutputs(i).ok()).find(|o| o.GetDesc().is_ok_and(|d| d.Monitor == monitor)).expect("the monitor");
        let screen = output.GetDesc()?.DesktopCoordinates;
        let (width, height) = ((screen.right - screen.left) as f64, (screen.bottom - screen.top) as f64);
        let copy = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
        let side = 2 * HALF as u32;
        let mut pieces = None;
        device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: side, Height: side * 6, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() }, None, Some(&mut pieces))?;
        let pieces = pieces.unwrap();
        let mut second = 0; let _ = QueryPerformanceFrequency(&mut second);

        let (begin, mut found, mut frames, mut last) = (Instant::now(), [vec![], vec![]], 0, 0);
        while begin.elapsed() < Duration::from_secs(SECONDS) {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&message); }
            let (mut about, mut picture) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            if copy.AcquireNextFrame(100, &mut about, &mut picture).is_err() { continue; }
            if about.LastPresentTime != 0 && about.LastPresentTime != last && begin.elapsed() > Duration::from_secs(2) {
                frames += 1;
                last = about.LastPresentTime;
                let mut now = 0; let _ = QueryPerformanceCounter(&mut now);
                let time = sky::now_ms() - (now - about.LastPresentTime) as f64 / second as f64 * 1000.0;
                let from: ID3D11Texture2D = picture.as_ref().unwrap().cast()?;
                let stars = sky::sky_at(time, width, height).stars;
                // only heads that are well inside of one of the windows
                let which = |s: &[f32; 4]| { let (x, y) = (s[0] as i32, s[1] as i32); if s[2] < 1.0 || !(30..1000).contains(&y) { None } else if (30..930).contains(&x) { Some(0) } else if (990..1890).contains(&x) { Some(1) } else { None } };
                for (i, s) in stars.iter().enumerate() { if which(s).is_some() {
                    let (l, t) = ((s[0] as i32 - HALF) as u32, (s[1] as i32 - HALF) as u32);
                    context.CopySubresourceRegion(&pieces, 0, 0, side * i as u32, 0, &from, 0, Some(&D3D11_BOX { left: l, top: t, front: 0, right: l + side, bottom: t + side, back: 1 }));
                } }
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&pieces, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                for (i, s) in stars.iter().enumerate() { if let Some(window) = which(s) {
                    let light = |x: usize, y: usize| (*(map.pData as *const u8).add((i * side as usize + y) * map.RowPitch as usize + x * 4 + 1) as f64 - 60.0).max(0.0);
                    // the brightest place of 5 x 5 pixels is the head; its middle is taken from a piece that is always
                    // cut in the same way around it, so that the tail pulls it equally in both windows
                    let around = |cx: usize, cy: usize, r: usize| { let (mut sum, mut sx, mut sy) = (0.0, 0.0, 0.0);
                        for y in cy - r..=cy + r { for x in cx - r..=cx + r { let l = light(x, y); sum += l; sx += l * (x as f64 + 0.5); sy += l * (y as f64 + 0.5); } }
                        (sum, sx / sum, sy / sum) };
                    let mut best = (0.0, 0, 0);
                    for cy in 4..side as usize - 4 { for cx in 4..side as usize - 4 { let sum = around(cx, cy, 2).0; if sum > best.0 { best = (sum, cx, cy); } } }
                    if best.0 < 1200.0 { continue; }
                    let (_, sx, sy) = around(best.1, best.2, 2);
                    let (x, y) = ((s[0] as i32 - HALF) as f64 + sx - s[0] as f64, (s[1] as i32 - HALF) as f64 + sy - s[1] as f64);
                    let speed = height / sky::PERIODS[i] as f64; // pixels a millisecond, down and to the left
                    found[window].push(((y - x) / 2.0 / speed, (y + x) / 2.0)); // how far the star is ahead, and how far beside its way
                } }
                context.Unmap(&pieces, 0);
            }
            let _ = copy.ReleaseFrame();
        }
        let _ = sky.kill();
        println!("{frames} frames in {} s", SECONDS - 2);
        for (name, mut list) in ["starry-sky", "Rustify"].into_iter().zip(found) {
            let at = |list: &Vec<(f64, f64)>, part: f64| list[(list.len() as f64 * part) as usize].0;
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            println!("{name:10}: {} heads, ahead of the frame's time by {:.2} ms (middle half {:.2} to {:.2}), beside the way {:.2} px", list.len(), at(&list, 0.5), at(&list, 0.25), at(&list, 0.75), list.iter().map(|p| p.1).sum::<f64>() / list.len() as f64);
        }
    }
    Ok(())
}
