//! A row that is taken out of a list turns into dust. Its picture is torn into grains, which lie on a few layers; every layer flies away and fades on its
//! own way, the ones at the left first. Windows moves them.
use crate::motion::{self, Glide, fade};
use crate::order::Dice;
use crate::window::{draw_on, new_surface};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Result;

const GRAIN: usize = 2; // pixels
const SPREAD: f32 = 0.35; // a layer has grains from so wide a part of the row
const WAVE: f32 = 0.45; // seconds until the right end goes too
const FLY: f32 = 0.75; // seconds

pub struct Dust { pub root: IDCompositionVisual2, gone: Vec<(IDCompositionVisual2, f64)> }

/// The pixels (blue, green, red, opacity) of the layers: where each begins, how wide it is, and its grains. Together they are the whole picture.
fn torn(pixels: &[u8], wide: usize, layers: usize, dice: &mut Dice) -> Vec<(usize, usize, Vec<u8>)> {
    let high = pixels.len() / 4 / wide;
    let part = (wide as f32 * SPREAD).ceil() as usize + GRAIN;
    let mut made: Vec<_> = (0..layers).map(|n| { let from = ((wide as f32 * (1.0 - SPREAD)) * n as f32 / (layers - 1) as f32) as usize; let w = part.min(wide - from); (from, w, vec![0u8; w * high * 4]) }).collect();
    for y in (0..high).step_by(GRAIN) { for x in (0..wide).step_by(GRAIN) {
        // the layers that reach this place
        let end = (x + GRAIN).min(wide);
        let first = made.iter().position(|l| end <= l.0 + l.1).unwrap_or(layers - 1);
        let last = made.iter().rposition(|l| l.0 <= x).unwrap_or(0).max(first);
        let (from, w, into) = &mut made[first + dice.roll(last - first + 1)];
        for y in y..(y + GRAIN).min(high) {
            let (at, to) = ((y * wide + x) * 4, (y * *w + x - *from) * 4);
            let long = (end - x) * 4;
            into[to..to + long].copy_from_slice(&pixels[at..at + long]);
        }
    } }
    made
}

impl Dust {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Dust> { Ok(Dust { root: unsafe { composition.CreateVisual()? }, gone: vec![] }) }

    /// What `paint` draws at the places turns into dust there.
    pub fn blow(&mut self, device: &ID2D1Device, composition: &IDCompositionDesktopDevice, places: &[RECT], paint: impl Fn(&ID2D1DeviceContext)) -> Result<()> {
        let (now, layers) = (motion::now(), if places.len() > 3 { 10 } else { 28 });
        let mut dice = Dice::new((now * 1e6) as u64);
        for place in places {
            let (wide, high) = ((place.right - place.left) as u32, (place.bottom - place.top) as u32);
            let pixels = seen(device, *place, &paint)?;
            for (n, (from, w, grains)) in torn(&pixels, wide as usize, layers, &mut dice).into_iter().enumerate() { unsafe {
                let surface = new_surface(composition, w as i32, high as i32)?;
                let mut result = Ok(());
                draw_on(&surface, |context| result = context.CreateBitmap(D2D_SIZE_U { width: w as u32, height: high }, Some(grains.as_ptr() as _), w as u32 * 4, &kind(D2D1_BITMAP_OPTIONS_NONE)).map(|bitmap| {
                    context.DrawBitmap(&bitmap, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                }))?;
                result?;
                let visual = composition.CreateVisual()?;
                visual.SetContent(&surface)?;
                let (x, y) = (place.left as f32 + from as f32, place.top as f32);
                let wait = WAVE * n as f32 / layers as f32;
                let mut chance = |from: f32, to: f32| from + (to - from) * dice.roll(1000) as f32 / 999.0;
                let go = |from: f32, to: f32, time: f32| { let mut way = Glide::still(from); way.go(to, time, wait, 0.0); way.curve(composition) };
                visual.SetOffsetX(&go(x, x + chance(10.0, 70.0), FLY * 1.3)?)?;
                visual.SetOffsetY(&go(y, y - chance(-14.0, 60.0), FLY * 1.3)?)?;
                fade(&visual, &go(1.0, 0.0, FLY * chance(0.7, 1.0))?)?;
                self.root.AddVisual(&visual, false, None)?;
                self.gone.push((visual, now + (wait + FLY) as f64));
            } }
        }
        Ok(())
    }

    /// Takes away what has flown away. True while something still flies.
    pub fn sweep(&mut self) -> Result<bool> {
        let now = motion::now();
        for (visual, _) in self.gone.extract_if(.., |g| g.1 <= now) { unsafe { self.root.RemoveVisual(&visual)?; } }
        Ok(!self.gone.is_empty())
    }
}

fn kind(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, ..Default::default() }
}

/// The pixels of a place of the window.
fn seen(device: &ID2D1Device, place: RECT, paint: impl Fn(&ID2D1DeviceContext)) -> Result<Vec<u8>> {
    unsafe {
        let size = D2D_SIZE_U { width: (place.right - place.left) as u32, height: (place.bottom - place.top) as u32 };
        let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let drawn = context.CreateBitmap(size, None, 0, &kind(D2D1_BITMAP_OPTIONS_TARGET))?;
        context.SetTarget(&drawn);
        context.BeginDraw();
        context.SetTransform(&windows_numerics::Matrix3x2::translation(-place.left as f32, -place.top as f32));
        context.Clear(Some(&D2D1_COLOR_F::default()));
        paint(&context);
        context.EndDraw(None, None)?;
        let copy = context.CreateBitmap(size, None, 0, &kind(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
        copy.CopyFromBitmap(None, &drawn, None)?;
        let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
        let line = size.width as usize * 4;
        let pixels = (0..size.height as usize).flat_map(|y| std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), line)).copied().collect();
        copy.Unmap()?;
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grains_are_the_whole_picture() {
        for (wide, high, layers) in [(101, 7, 28), (640, 61, 10), (5, 3, 28)] {
            let pixels: Vec<u8> = (0..wide * high * 4).map(|n| (n % 251 + 1) as u8).collect();
            let mut sum = vec![0u8; pixels.len()];
            for (from, w, grains) in torn(&pixels, wide, layers, &mut Dice::new(7)) {
                for y in 0..high { for x in 0..w * 4 { let v = grains[y * w * 4 + x]; if v > 0 { let at = (y * wide + from) * 4 + x; assert_eq!(sum[at], 0); sum[at] = v; } } }
            }
            assert!(sum == pixels, "{wide}");
        }
    }
}
