//! The ring around the cover and the stars that move with the music: a thread listens to the sound of this program sixty times a second, the window draws the ring.
use crate::draw::Color;
use crate::listen::{Fourier, RATE, own_sound, read};
use crate::motion::opacity;
use crate::surface::{draw_on, new_surface};
use crate::work::BEAT;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Interface, Result};
use windows_numerics::Vector2;

const BANDS: usize = 9; // over a half of the ring, the other half mirrors it
const WINDOW: usize = 512; // samples that are looked at together: 46 ms
const STEP: Duration = Duration::from_millis(16);
const THIN: f32 = 0.05; // the ring against its radius: in silence, and what the music adds
const THICK: f32 = 0.115;
pub const ROOM: f32 = 0.855; // the cover becomes smaller by this, so that the ring has its place
const OUTER: f32 = 1.01; // the ring against the cover as it was
const SWELL: f32 = 0.022; // how much the bass blows it up
const LIGHT: f32 = 0.2; // how far its light reaches

/// How strong every part of the sound is just now, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beat { pub bands: [f32; BANDS], pub bass: f32, pub turn: f32 }

impl Beat { fn quiet(&self) -> bool { self.bass < 0.004 && self.bands.iter().all(|b| *b < 0.004) } }

/// Follows the sound: every part is measured against its own loudest moments of late, so quiet songs move the ring too.
struct Follower { peaks: [f32; BANDS + 1], beat: Beat }

impl Follower {
    fn new() -> Follower { Follower { peaks: [0.0; BANDS + 1], beat: Beat::default() } }

    fn follow(&mut self, spectrum: &[f32], volume: f32, time: f32) -> Beat {
        let hertz = |h: f32| ((h * WINDOW as f32 / RATE as f32).round() as usize).clamp(1, spectrum.len() - 1);
        let strength = |from: f32, to: f32| { let part = &spectrum[hertz(from)..=hertz(to)]; (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt() / volume.max(1e-4) };
        // from 60 Hz to 4 kHz in equal steps for the ear; the last one is the bass alone
        let edge = |n: usize| 60.0 * (4000.0f32 / 60.0).powf(n as f32 / BANDS as f32);
        for n in 0..=BANDS {
            let now = if n == BANDS { strength(40.0, 130.0) } else { strength(edge(n), edge(n + 1)) };
            let peak = &mut self.peaks[n];
            *peak = now.max(*peak * (-time / 7.0).exp()).max(0.4);
            let to = ((now / *peak - 0.2) / 0.8).max(0.0).powf(1.3);
            let level = if n == BANDS { &mut self.beat.bass } else { &mut self.beat.bands[n] };
            *level += (to - *level) * (1.0 - (-time / if to > *level { 0.028 } else { 0.17 }).exp());
        }
        self.beat.turn = (self.beat.turn + time * 0.16) % TAU;
        self.beat
    }
}

struct Shared { on: bool, volume: f32, over: bool, beat: Beat, told: bool }

/// The thread that listens. It sleeps while nothing plays or nobody looks.
pub struct Pulse { shared: Arc<Mutex<Shared>>, thread: std::thread::Thread }
impl Drop for Pulse { fn drop(&mut self) { self.shared.lock().unwrap().over = true; self.thread.unpark(); } }

impl Pulse {
    pub fn new(window: HWND, demo: bool) -> Option<Pulse> {
        let shared = Arc::new(Mutex::new(Shared { on: false, volume: 1.0, over: false, beat: Beat::default(), told: false }));
        let (mine, window) = (shared.clone(), window.0 as isize);
        let thread = std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            if let Err(error) = listen(&mine, window, demo) { crate::system::log(&format!("the ring cannot hear: {error}")); }
        }).ok()?.thread().clone();
        Some(Pulse { shared, thread })
    }

    pub fn tell(&self, on: bool, volume: f32) {
        let mut shared = self.shared.lock().unwrap();
        shared.volume = volume;
        if !std::mem::replace(&mut shared.on, on) && on { self.thread.unpark(); }
    }

    /// The newest beat; the next one is told again.
    pub fn take(&self) -> Beat { let mut shared = self.shared.lock().unwrap(); shared.told = false; shared.beat }
}

fn listen(shared: &Mutex<Shared>, window: isize, demo: bool) -> Result<()> {
    let (fourier, mut follower, mut sound) = (Fourier::new(WINDOW), Follower::new(), vec![0f32; WINDOW]);
    let mut source = None;
    let (mut before, begin) = (Instant::now(), Instant::now());
    loop {
        let (on, volume, over) = { let s = shared.lock().unwrap(); (s.on, s.volume, s.over) };
        if over { return Ok(()); }
        if !on && follower.beat.quiet() { source = None; std::thread::park(); before = Instant::now(); continue; }
        std::thread::sleep(STEP);
        if !on { sound.fill(0.0); }
        else if demo { let at = begin.elapsed().as_secs_f32(); sound = (0..WINDOW).map(|n| tune(at + n as f32 / RATE as f32)).collect(); }
        else {
            if source.is_none() { source = Some(own_sound()?); }
            if let Some((_, capture)) = &source { read(capture, &mut sound)?; }
            sound.drain(..sound.len() - WINDOW);
        }
        let time = before.elapsed().as_secs_f32().min(0.1);
        before = Instant::now();
        let beat = follower.follow(&fourier.spectrum(&sound), volume, time);
        let mut shared = shared.lock().unwrap();
        shared.beat = beat;
        if !std::mem::replace(&mut shared.told, true) { unsafe { let _ = PostMessageW(Some(HWND(window as _)), BEAT, WPARAM(0), LPARAM(0)); } }
    }
}

/// An invented tune for the demonstration: a drum, a voice, a cymbal.
fn tune(t: f32) -> f32 {
    let (drum, off) = (t % 0.47, (t + 0.235) % 0.47);
    0.7 * (TAU * 62.0 * t).sin() * (-drum * 9.0).exp() + 0.25 * (TAU * [330.0, 440.0, 392.0, 523.0][(t / 0.47) as usize % 4] * t).sin() * (-drum * 3.0).exp() + 0.12 * (TAU * 2900.0 * t).sin() * (-off * 25.0).exp()
}

/// The thickness of the ring at an angle, against its radius.
fn thickness(beat: &Beat, angle: f32) -> f32 {
    let half = ((angle + beat.turn).rem_euclid(TAU) / PI - 1.0).abs() * (BANDS - 1) as f32; // there and back over the bands
    let (n, t) = (half.floor(), half.fract());
    let at = |by: f32| { let i = (n + by).abs(); let last = (BANDS - 1) as f32; beat.bands[if i > last { 2.0 * last - i } else { i } as usize] };
    let (a, b, c, d) = (at(-1.0), at(0.0), at(1.0), at(2.0));
    let smooth = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
    THIN + THICK * smooth.clamp(0.0, 1.0)
}

/// Where the ring is, in pixels, with the radius of the cover as it would be without it, and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub center: (f32, f32), pub radius: f32, pub color: Color }

pub struct Ring { pub root: IDCompositionVisual2, line: IDCompositionVisual2, light: IDCompositionVisual2, surface: Option<IDCompositionSurface>, place: Option<Place>, beat: Beat }

impl Ring {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Ring> {
        unsafe {
            let (root, line, light) = (composition.CreateVisual()?, composition.CreateVisual()?, composition.CreateVisual()?);
            root.AddVisual(&light, false, None)?;
            root.AddVisual(&line, false, None)?;
            opacity(&light, 0.0)?;
            Ok(Ring { root, line, light, surface: None, place: None, beat: Beat::default() })
        }
    }

    pub fn put(&mut self, composition: &IDCompositionDesktopDevice, place: Option<Place>) -> Result<()> {
        if self.place == place { return Ok(()); }
        let same = self.place.zip(place).is_some_and(|(a, b)| (a.radius, a.color) == (b.radius, b.color));
        self.place = place;
        unsafe {
            let Some(place) = place else { self.surface = None; self.line.SetContent(None)?; return self.light.SetContent(None); };
            let outer = place.radius * OUTER;
            let half = (outer * (1.0 + SWELL)).ceil() + 2.0;
            let far = (outer * (1.0 + LIGHT)).ceil();
            for (visual, half) in [(&self.line, half), (&self.light, far)] { visual.SetOffsetX2((place.center.0 - half).round())?; visual.SetOffsetY2((place.center.1 - half).round())?; }
            if same { return Ok(()); }
            let light = new_surface(composition, far as i32 * 2, far as i32 * 2)?;
            let mut result = Ok(());
            draw_on(&light, |context| result = shine(context, far, outer, place.color))?;
            result?;
            self.light.SetContent(&light)?;
            let surface = new_surface(composition, half as i32 * 2, half as i32 * 2)?;
            self.line.SetContent(&surface)?;
            self.surface = Some(surface);
        }
        self.show(self.beat)
    }

    /// Draws the ring as the music is now.
    pub fn show(&mut self, beat: Beat) -> Result<()> {
        self.beat = beat;
        let (Some(surface), Some(place)) = (&self.surface, &self.place) else { return Ok(()) };
        let outer = place.radius * OUTER;
        let half = (outer * (1.0 + SWELL)).ceil() + 2.0;
        let radius = outer * (1.0 + SWELL * beat.bass);
        let mut result: Result<()> = Ok(());
        draw_on(surface, |context| result = (|| unsafe {
            let shape = context.GetFactory()?.CreatePathGeometry()?;
            let pen = shape.Open()?;
            const POINTS: usize = 144;
            let points = |inner: bool| -> Vec<Vector2> { (0..POINTS).map(|n| {
                let angle = n as f32 / POINTS as f32 * TAU;
                let r = if inner { radius * (1.0 - thickness(&beat, angle)) } else { radius };
                Vector2 { X: half + r * angle.sin(), Y: half - r * angle.cos() }
            }).collect() };
            for line in [points(false), points(true)] {
                pen.BeginFigure(line[0], D2D1_FIGURE_BEGIN_FILLED);
                pen.AddLines(&line[1..]);
                pen.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            pen.Close()?;
            let brush = context.CreateSolidColorBrush(&place.color.d2d(), None)?;
            context.FillGeometry(&shape, &brush, None);
            Ok(())
        })())?;
        result?;
        opacity(&self.light, 0.25 + 0.75 * beat.bass)
    }
}

/// The light of the ring: strongest at its outer edge, inwards and outwards it fades.
fn shine(context: &ID2D1DeviceContext, half: f32, outer: f32, color: Color) -> Result<()> {
    unsafe {
        let stops: Vec<D2D1_GRADIENT_STOP> = (0..=24).map(|i| {
            let r = 0.8 * outer + (half - 0.8 * outer) * i as f32 / 24.0;
            let part = if r < outer { (r - 0.8 * outer) / (0.2 * outer) } else { 1.0 - (r - outer) / (half - outer) };
            D2D1_GRADIENT_STOP { position: r / half, color: color.fade(0.55 * part * part).d2d() }
        }).collect();
        let stops = context.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let center = Vector2 { X: half, Y: half };
        let brush = context.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center, radiusX: half, radiusY: half, ..Default::default() }, None, &stops)?;
        context.FillEllipse(&D2D1_ELLIPSE { point: center, radiusX: half, radiusY: half }, &brush);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The beat after every step while the invented tune plays at a volume.
    fn heard(volume: f32) -> Vec<Beat> {
        let (fourier, mut follower) = (Fourier::new(WINDOW), Follower::new());
        (0..300).map(|n| { let sound: Vec<f32> = (0..WINDOW).map(|i| volume * tune(n as f32 * 0.016 + i as f32 / RATE as f32)).collect(); follower.follow(&fourier.spectrum(&sound), volume, 0.016) }).collect()
    }

    #[test]
    fn the_bass_beats_with_the_drum() {
        let bass: Vec<f32> = heard(1.0)[60..].iter().map(|b| b.bass).collect();
        assert!(bass.iter().all(|b| (0.0..=1.0).contains(b)));
        let ups = bass.windows(2).filter(|w| w[0] < 0.5 && w[1] >= 0.5).count();
        assert!((7..=9).contains(&ups), "{ups} beats in 3.84 seconds at 0.47 seconds each");
        // the volume does not change the picture
        assert!(heard(0.05)[60..].iter().zip(&bass).all(|(a, b)| (a.bass - b).abs() < 0.02));
    }

    #[test]
    fn silence_makes_an_even_ring() {
        let mut follower = Follower { beat: Beat { bands: [1.0; BANDS], bass: 1.0, turn: 1.0 }, ..Follower::new() };
        for _ in 0..90 { follower.follow(&[0.0; WINDOW / 2], 1.0, 0.016); }
        assert!(follower.beat.quiet());
        assert!((0..100).all(|n| (thickness(&follower.beat, n as f32) - THIN).abs() < 0.001));
    }

    #[test]
    fn the_ring_is_smooth_and_closed() {
        let beat = Beat { bands: [1.0, 0.0, 0.8, 0.1, 0.6, 1.0, 0.0, 0.3, 0.9], bass: 0.5, turn: 2.0 };
        let all: Vec<f32> = (0..=720).map(|n| thickness(&beat, (n as f32 / 2.0).to_radians())).collect();
        assert!(all.iter().all(|t| (THIN..=THIN + THICK).contains(t)));
        assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() < 0.006) && (all[0] - all[720]).abs() < 1e-3);
    }
}
