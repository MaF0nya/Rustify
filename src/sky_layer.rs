//! The sky behind everything. The stars that stay, the four groups of glows and the six shooting stars
//! are pictures that Windows itself moves and fades on every frame of the monitor; this program only
//! tells it, about twice a minute, what happens in the next minute.
use crate::motion::{ease, fade, now};
use crate::surface::{draw_on, new_surface};
use sky::{PERIODS, TWINKLES};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Performance::*;
use windows::core::{Interface, Result};

pub const RENEW: u32 = 30_000; // milliseconds between two calls of `fly`
const PLANNED: f64 = 75.0; // seconds that are told in advance
const HEAD: i32 = 22; // pixels around the head of a shooting star
const TAIL: i32 = 236; // pixels that the tail goes up and to the right
pub const CHANGE: f32 = 0.7; // seconds from one theme to another

use crate::theme::Rgb;

pub struct SkyLayer {
    pub root: IDCompositionVisual2,
    gradient: IDCompositionVisual2,
    before: IDCompositionVisual2, // the colours of the last theme: they fade over the new ones
    pub stars: IDCompositionVisual2, // moves with the monitor, not with the window; the sky over Discord takes only this
    glows: Vec<IDCompositionVisual2>,
    flyers: Vec<IDCompositionVisual2>,
    beats: Vec<IDCompositionVisual2>, // the stars and two groups of glows once more: they light up with the bass
    painted: Option<(i32, i32)>,
    monitor: RECT,
    colors: Option<(Rgb, Rgb, i32)>,
    picture: Option<IDCompositionSurface>, // of these colours
    starry: Option<bool>,
    until: f64, // when stars that go are gone
}

// the head of a shooting star: a point with three rings; the same as in sky.hlsl over Discord
fn head(r: f32) -> f32 {
    let step = |from: f32, to: f32, a: f32, b: f32| a + (b - a) * ((r - from) / (to - from)).clamp(0.0, 1.0);
    if r < 2.5 { step(1.5, 2.5, 1.0, 0.2) } else if r < 6.5 { step(6.0, 6.5, 0.2, 0.1) } else if r < 10.5 { step(10.0, 10.5, 0.1, 0.04) } else { step(10.5, 22.0, 0.04, 0.0) }
}

/// How bright a shooting star is at a point next to its head.
pub fn flyer(x: f32, y: f32) -> f32 {
    let (along, across) = ((x - y) * std::f32::consts::FRAC_1_SQRT_2, (x + y) * std::f32::consts::FRAC_1_SQRT_2); // it flies down to the left
    let tail = if along > 0.0 && along < 300.0 { (1.0 - along / 300.0) * (1.0 - (across - 0.5).abs()).clamp(0.0, 1.0) } else { 0.0 };
    1.0 - (1.0 - head(x.hypot(y))) * (1.0 - tail)
}

fn ticks() -> (i64, f64) {
    let (mut now, mut second) = (0, 0);
    unsafe { let _ = QueryPerformanceCounter(&mut now); let _ = QueryPerformanceFrequency(&mut second); }
    (now, second as f64)
}

impl SkyLayer {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<SkyLayer> {
        unsafe {
            let visual = || composition.CreateVisual();
            let (root, gradient, before, stars) = (visual()?, visual()?, visual()?, visual()?);
            for part in [&gradient, &before, &stars] { root.AddVisual(part, false, None)?; }
            let (mut glows, mut flyers) = (Vec::new(), Vec::new());
            for _ in TWINKLES { glows.push(visual()?); }
            for _ in PERIODS { flyers.push(visual()?); }
            let beats = vec![visual()?, visual()?, visual()?];
            for part in &beats { crate::motion::opacity(part, 0.0)?; }
            for part in glows.iter().chain(&beats).chain(&flyers) { stars.AddVisual(part, false, None)?; }
            let picture = new_surface(composition, HEAD + TAIL, HEAD + TAIL)?;
            let light: Vec<u8> = (0..(HEAD + TAIL).pow(2)).map(|i| {
                let (x, y) = (i % (HEAD + TAIL) - HEAD, i / (HEAD + TAIL) - TAIL);
                (flyer(x as f32 + 0.5, y as f32 + 0.5) * 255.0).round() as u8
            }).collect();
            put_light(&picture, HEAD + TAIL, HEAD + TAIL, &light)?;
            for part in &flyers {
                part.SetContent(&picture)?;
                part.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            }
            Ok(SkyLayer { root, gradient, before, stars, glows, flyers, beats, painted: None, monitor: RECT::default(), colors: None, picture: None, starry: None, until: 0.0 })
        }
    }

    /// Fits the sky to the place of the window.
    pub fn place(&mut self, composition: &IDCompositionDesktopDevice, window: HWND, top: Rgb, bottom: Rgb, stars: bool) -> Result<()> {
        unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info);
            let monitor = info.rcMonitor;
            let (width, height) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
            let (mut at, size) = (POINT::default(), crate::surface::client_size(window));
            let _ = ClientToScreen(window, &mut at);
            if self.painted != Some((width, height)) {
                let (still, glows) = sky::paint(width as usize, height as usize);
                let surface = new_surface(composition, width, height)?;
                put_light(&surface, width, height, &still)?;
                self.stars.SetContent(&surface)?;
                self.beats[0].SetContent(&surface)?;
                // the glows are blurred: a picture of half the size looks the same and takes a quarter of the memory
                let (w, h) = ((width + 1) / 2, (height + 1) / 2);
                let light = |x: i32, y: i32, group: i32| if x < width && y < height { glows[((y * width + x) * 4 + group) as usize] as u32 } else { 0 };
                for (group, glow) in self.glows.iter().enumerate() {
                    let half: Vec<u8> = (0..w * h).map(|i| {
                        let (x, y, g) = (i % w * 2, i / w * 2, group as i32);
                        ((light(x, y, g) + light(x + 1, y, g) + light(x, y + 1, g) + light(x + 1, y + 1, g) + 2) / 4) as u8
                    }).collect();
                    let surface = new_surface(composition, w, h)?;
                    put_light(&surface, w, h, &half)?;
                    for glow in [Some(glow), self.beats.get(1 + group / 2).filter(|_| group % 2 == 0)].into_iter().flatten() {
                        glow.SetContent(&surface)?;
                        glow.SetTransform2(&windows_numerics::Matrix3x2::scale(2.0, 2.0))?;
                        glow.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                    }
                }
                self.painted = Some((width, height));
            }
            if self.monitor != monitor { self.monitor = monitor; self.fly(composition)?; }
            if size.1 > 0 && self.colors != Some((top, bottom, size.1)) {
                let surface = new_surface(composition, 1, size.1)?;
                let mix = |y: i32, i: usize| (top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * (y as f32 + 0.5) / size.1 as f32).round() as u8;
                let pixels: Vec<u8> = (0..size.1).flat_map(|y| [mix(y, 2), mix(y, 1), mix(y, 0), 255]).collect();
                put(&surface, 1, size.1, &pixels)?;
                self.gradient.SetContent(&surface)?;
                self.gradient.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
                // another theme, not another size
                if let Some(old) = self.picture.replace(surface).filter(|_| self.colors.is_some_and(|c| c.2 == size.1)) {
                    self.before.SetContent(&old)?;
                    self.before.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
                    fade(&self.before, &ease(composition, 1.0, 0.0, CHANGE, 0.5)?)?;
                }
                self.colors = Some((top, bottom, size.1));
            }
            for part in [&self.gradient, &self.before] { part.SetTransform2(&windows_numerics::Matrix3x2::scale(size.0.max(1) as f32, 1.0))?; }
            self.stars.SetOffsetX2((monitor.left - at.x) as f32)?;
            self.stars.SetOffsetY2((monitor.top - at.y) as f32)?;
            match self.starry.replace(stars) {
                None => self.stars.cast::<IDCompositionVisual3>()?.SetVisible(stars)?,
                Some(old) if old != stars => {
                    self.stars.cast::<IDCompositionVisual3>()?.SetVisible(true)?;
                    fade(&self.stars, &ease(composition, old as u8 as f32, stars as u8 as f32, CHANGE, 0.5)?)?;
                    self.until = now() + CHANGE as f64;
                }
                _ => {}
            }
            Ok(())
        }
    }

    /// Stars that have faded away cost nothing any more. True while they still fade.
    pub fn sweep(&mut self) -> Result<bool> {
        if self.until == 0.0 { return Ok(false); }
        if now() < self.until { return Ok(true); }
        self.until = 0.0;
        unsafe { self.stars.cast::<IDCompositionVisual3>()?.SetVisible(self.starry == Some(true))?; }
        Ok(false)
    }

    /// Lets the stars light up with the bass, 0 to 1.
    pub fn beat(&self, bass: f32) -> Result<()> { for part in &self.beats { crate::motion::opacity(part, 0.7 * bass)?; } Ok(()) }

    /// Tells Windows the flights and the twinkling of the next minute, by the clock.
    pub fn fly(&self, composition: &IDCompositionDesktopDevice) -> Result<()> {
        let (width, height) = ((self.monitor.right - self.monitor.left) as f64, (self.monitor.bottom - self.monitor.top) as f64);
        if height <= 0.0 { return Ok(()); }
        let ((now, second), time) = (ticks(), sky::now_ms());
        let begin = time.floor();
        let start = now - ((time - begin) / 1000.0 * second) as i64;
        unsafe {
            let animation = || -> Result<IDCompositionAnimation> { let a = composition.CreateAnimation()?; a.SetAbsoluteBeginTime(start)?; Ok(a) };
            for (i, part) in self.flyers.iter().enumerate() {
                let (x, y, light) = (animation()?, animation()?, animation()?);
                let period = PERIODS[i] as f64 / 1000.0;
                let mut n = ((begin + i as f64 * 700.0) / PERIODS[i] as f64).floor() as i64;
                loop {
                    let from = ((n * PERIODS[i] - i as i64 * 700) as f64 - begin) / 1000.0; // when this flight starts
                    if from > PLANNED { break; }
                    let (sx, sy) = sky::start(i, n, width, height);
                    let (at, speed) = (from.max(0.0), height / period);
                    let gone = (at - from) * speed;
                    x.AddCubic(at, (sx - gone) as f32 - HEAD as f32, -speed as f32, 0.0, 0.0)?;
                    y.AddCubic(at, (sy + gone) as f32 - TAIL as f32, speed as f32, 0.0, 0.0)?;
                    let fade = from + period * 0.85;
                    if fade > at { light.AddCubic(at, 1.0, 0.0, 0.0, 0.0)?; }
                    let dim = fade.max(at);
                    light.AddCubic(dim, (1.0 - (dim - fade) / (period * 0.15)) as f32, (-1.0 / (period * 0.15)) as f32, 0.0, 0.0)?;
                    n += 1;
                }
                part.SetOffsetX(&x)?;
                part.SetOffsetY(&y)?;
                part.cast::<IDCompositionVisual3>()?.SetOpacity(&light)?;
            }
            for (pattern, part) in TWINKLES.iter().zip(&self.glows) {
                let light = animation()?;
                let phase = begin % 5000.0 / 1000.0;
                let mut step = phase.floor() as i64;
                while (step as f64) - phase < PLANNED {
                    let (from, k) = (step as f64 - phase, (step % 5) as usize);
                    let (at, slope) = (from.max(0.0), pattern[k + 1] - pattern[k]);
                    light.AddCubic(at, (pattern[k] + slope * (at - from)) as f32, slope as f32, 0.0, 0.0)?;
                    step += 1;
                }
                part.cast::<IDCompositionVisual3>()?.SetOpacity(&light)?;
            }
        }
        Ok(())
    }
}

// white light with this strength in every pixel
fn put_light(surface: &IDCompositionSurface, width: i32, height: i32, light: &[u8]) -> Result<()> {
    put(surface, width, height, &light.iter().flat_map(|l| [*l; 4]).collect::<Vec<_>>())
}

pub fn put(surface: &IDCompositionSurface, width: i32, height: i32, pixels: &[u8]) -> Result<()> {
    let mut result = Ok(());
    draw_on(surface, |context| unsafe {
        let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
        let bitmap = context.CreateBitmap(D2D_SIZE_U { width: width as u32, height: height as u32 }, Some(pixels.as_ptr() as _), width as u32 * 4,
            &D2D1_BITMAP_PROPERTIES1 { pixelFormat: format, dpiX: 96.0, dpiY: 96.0, ..Default::default() });
        match bitmap {
            Ok(bitmap) => context.DrawBitmap(&bitmap, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None),
            Err(error) => result = Err(error),
        }
    })?;
    result
}
