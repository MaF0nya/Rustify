//! The ring around the cover and the stars that move with the music: a thread listens to the sound of this program sixty times a second, the window draws the ring.
use crate::draw::{AURA, BLACK, Color, Draw, WHITE};
use crate::listen::{Fourier, RATE, own_sound, read};
use crate::model::Around;
use crate::motion::{ease, fade, opacity};
use crate::theme::Theme;
use crate::surface::{draw_on, new_surface};
use crate::work::BEAT;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::{Common::*, *};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Interface, Result};
use windows_numerics::Vector2;

const BANDS: usize = 9; // over a half of the ring, the other half mirrors it
const WINDOW: usize = 512; // samples that are looked at together: 46 ms
const STEP: Duration = Duration::from_millis(16);
const LATE: f32 = 1.0; // seconds
const GROW: f32 = 0.22; // seconds in which what moves comes near to the size that a new volume gives it
const THIN: f32 = 0.05; // the ring against its radius: in silence, and what the music adds
const THICK: f32 = 0.115;
const OUTER: f32 = 1.01; // the ring against the cover as it was
const SWELL: f32 = 0.022; // how much the bass blows it up
const LIGHT: f32 = 0.2; // how far the light of the ring reaches; that of the disc reaches as far as its `AURA`
const REACH: f32 = 0.45; // how far the light goes out from the edge of the disc, against its radius

/// How much smaller the cover becomes, so that there is a place for what moves around it.
pub fn room(around: Around) -> f32 { match around { Around::None => 1.0, Around::Ring => 0.855, Around::Glow => 0.9 } }

/// How strong every part of the sound is just now, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beat { pub bands: [f32; BANDS], pub bass: f32, pub turn: f32, pub size: f32 } // size: what the volume makes of it around the cover, 0 to 1

impl Beat {
    fn quiet(&self) -> bool { self.bass < 0.004 && self.bands.iter().all(|b| *b < 0.004) }
    /// As large as the volume makes it.
    fn sized(&self) -> Beat { Beat { bands: self.bands.map(|b| b * self.size), bass: self.bass * self.size, ..*self } }
}

/// Follows the sound: every part is measured against its own loudest moments of late, so quiet songs move the ring too.
struct Follower { peaks: [f32; BANDS + 1], beat: Beat, volume: f32, late: f32 } // late: for how many seconds the sound may still be louder than the volume says

impl Follower {
    fn new() -> Follower { Follower { peaks: [0.0; BANDS + 1], beat: Beat::default(), volume: 0.0, late: 0.0 } }

    /// The louder, the larger; a little more than in proportion, so that a low volume can be seen too. `part` is the volume as the slider shows it, 0 to 1.
    fn grow(&mut self, part: f32, time: f32) { self.beat.size += (part.powf(0.7) - self.beat.size) * (1.0 - (-time / GROW).exp()); }

    fn follow(&mut self, spectrum: &[f32], volume: f32, time: f32) -> Beat {
        let hertz = |h: f32| ((h * WINDOW as f32 / RATE as f32).round() as usize).clamp(1, spectrum.len() - 1);
        let strength = |from: f32, to: f32| { let part = &spectrum[hertz(from)..=hertz(to)]; (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt() / volume.max(1e-4) };
        // the sound becomes quieter a moment after the volume: measured against the new one it would be a peak that hides the music for a minute
        self.late = if volume < self.volume { LATE } else { (self.late - time).max(0.0) };
        self.volume = volume;
        let silent = volume < 1e-4;
        // from 60 Hz to 4 kHz in equal steps for the ear; the last one is the bass alone
        let edge = |n: usize| 60.0 * (4000.0f32 / 60.0).powf(n as f32 / BANDS as f32);
        for n in 0..=BANDS {
            let now = if n == BANDS { strength(40.0, 130.0) } else { strength(edge(n), edge(n + 1)) };
            let peak = &mut self.peaks[n];
            if !silent { *peak = (*peak * (-time / 7.0).exp()).max(if self.late > 0.0 { 0.0 } else { now }).max(0.4); }
            let to = if silent { 0.0 } else { ((now / *peak - 0.2) / 0.8).clamp(0.0, 1.0).powf(1.3) };
            let level = if n == BANDS { &mut self.beat.bass } else { &mut self.beat.bands[n] };
            *level += (to - *level) * (1.0 - (-time / if to > *level { 0.028 } else { 0.17 }).exp());
        }
        self.beat.turn = (self.beat.turn + time * 0.16) % TAU;
        self.beat
    }
}

struct Shared { on: bool, volume: f32, part: f32, over: bool, beat: Beat, told: bool }

/// The thread that listens. It sleeps while nothing plays or nobody looks.
pub struct Pulse { shared: Arc<Mutex<Shared>>, thread: std::thread::Thread }
impl Drop for Pulse { fn drop(&mut self) { self.shared.lock().unwrap().over = true; self.thread.unpark(); } }

impl Pulse {
    pub fn new(window: HWND, demo: bool) -> Option<Pulse> {
        let shared = Arc::new(Mutex::new(Shared { on: false, volume: 1.0, part: 1.0, over: false, beat: Beat::default(), told: false }));
        let (mine, window) = (shared.clone(), window.0 as isize);
        let thread = std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
            if let Err(error) = listen(&mine, window, demo) { crate::system::log(&format!("the ring cannot hear: {error}")); }
        }).ok()?.thread().clone();
        Some(Pulse { shared, thread })
    }

    /// `volume` is how loud the sound is against the full one, `part` where the slider stands.
    pub fn tell(&self, on: bool, volume: f32, part: f32) {
        let mut shared = self.shared.lock().unwrap();
        (shared.volume, shared.part) = (volume, part);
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
        let (on, volume, part, over) = { let s = shared.lock().unwrap(); (s.on, s.volume, s.part, s.over) };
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
        follower.grow(part, time);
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

/// How strong the sound is at an angle, 0 to 1: the parts of the sound go around one half of the circle and back over the other.
fn strength(beat: &Beat, angle: f32) -> f32 {
    let half = ((angle + beat.turn).rem_euclid(TAU) / PI - 1.0).abs() * (BANDS - 1) as f32;
    let (n, t) = (half.floor(), half.fract());
    let at = |by: f32| { let i = (n + by).abs(); let last = (BANDS - 1) as f32; beat.bands[if i > last { 2.0 * last - i } else { i } as usize] };
    let (a, b, c, d) = (at(-1.0), at(0.0), at(1.0), at(2.0));
    (b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))).clamp(0.0, 1.0)
}

/// How far the line at an angle is from the middle: of the ring the inner one, of the light the outer one.
fn line(around: Around, beat: &Beat, radius: f32, angle: f32) -> f32 {
    if around == Around::Ring { radius * (1.0 - THIN - THICK * strength(beat, angle)) } else { radius * (1.0 + REACH * (0.12 * beat.bass + 0.88 * strength(beat, angle))) }
}

/// Where the ring is, in pixels, with the radius of the cover as it would be without it, and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub center: (f32, f32), pub radius: f32, pub color: Color, pub around: Around }
impl Place {
    /// The circle that stands still: the outer line of the ring, the edge of the disc under the light when its breath makes it largest.
    fn still(&self) -> f32 { self.radius * if self.around == Around::Ring { OUTER } else { room(Around::Glow) * (1.0 + 2.0 * crate::stage::BREATH.0) } }
    /// Half the side of the picture with the line.
    fn half(&self) -> f32 { (self.still() * (1.0 + if self.around == Around::Ring { SWELL } else { REACH })).ceil() + 2.0 }
}

pub struct Ring { pub root: IDCompositionVisual2, line: IDCompositionVisual2, light: IDCompositionVisual2, chain: Option<Chain>, place: Option<Place>, beat: Beat }

/// What `glow.hlsl` is told.
#[repr(C)]
struct Look { color: [f32; 4], middle: f32, edge: f32, low: f32, high: f32, turn: f32, ring: u32, unused: [f32; 2], bands: [f32; 12] }

impl Look {
    fn new(place: &Place, beat: &Beat) -> Look {
        let (color, ring) = (place.color.d2d(), place.around == Around::Ring);
        let still = place.still() * if ring { 1.0 + SWELL * beat.bass } else { 1.0 };
        let edge = if ring { still } else { place.radius * room(place.around) };
        // the moving line goes in proportion with the strength of the sound: from where it is in silence
        let (low, high) = if ring { (still * (1.0 - THIN), -still * THICK) } else { (still * (1.0 + REACH * 0.12 * beat.bass) - edge, still * REACH * 0.88) };
        let mut bands = [0.0; 12];
        bands[..BANDS].copy_from_slice(&beat.bands);
        Look { color: [color.r, color.g, color.b, color.a], middle: place.half(), edge, low, high, turn: beat.turn, ring: ring as u32, unused: [0.0; 2], bands }
    }
}

/// The picture that moves goes to the screen by itself: drawn on a surface of the composition it would cost almost twice as much.
struct Chain { chain: IDXGISwapChain1, context: ID3D11DeviceContext, view: Option<ID3D11RenderTargetView>, vertex: Option<ID3D11VertexShader>, pixel: Option<ID3D11PixelShader>, look: Option<ID3D11Buffer>, side: u32 }

impl Chain {
    fn new(dxgi: &IDXGIDevice3, side: u32) -> Result<Chain> {
        unsafe {
            let device: ID3D11Device = dxgi.cast()?;
            let chain = dxgi.GetAdapter()?.GetParent::<IDXGIFactory2>()?.CreateSwapChainForComposition(&device, &DXGI_SWAP_CHAIN_DESC1 {
                Width: side, Height: side, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default()
            }, None)?;
            let (mut view, mut vertex, mut pixel, mut look) = (None, None, None, None);
            device.CreateRenderTargetView(&chain.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut view))?;
            device.CreateVertexShader(include_bytes!("../assets/glow_vs.cso"), None, Some(&mut vertex))?;
            device.CreatePixelShader(include_bytes!("../assets/glow_ps.cso"), None, Some(&mut pixel))?;
            device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: size_of::<Look>() as u32, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut look))?;
            Ok(Chain { chain, context: device.GetImmediateContext()?, view, vertex, pixel, look, side })
        }
    }

    /// Everything is set anew each time: the interface is drawn with the same device in between.
    fn show(&self, look: &Look) -> Result<()> {
        unsafe {
            let c = &self.context;
            c.UpdateSubresource(self.look.as_ref().unwrap(), 0, None, look as *const _ as _, 0, 0);
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(self.vertex.as_ref(), None);
            c.PSSetShader(self.pixel.as_ref(), None);
            c.PSSetConstantBuffers(0, Some(&[self.look.clone()]));
            c.RSSetState(None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: self.side as f32, Height: self.side as f32, MaxDepth: 1.0, ..Default::default() }]));
            c.OMSetBlendState(None, None, u32::MAX);
            c.OMSetDepthStencilState(None, 0);
            c.OMSetRenderTargets(Some(&[self.view.clone()]), None);
            c.Draw(3, 0);
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

impl Ring {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Ring> {
        unsafe {
            let (root, line, light) = (composition.CreateVisual()?, composition.CreateVisual()?, composition.CreateVisual()?);
            root.AddVisual(&light, false, None)?;
            root.AddVisual(&line, false, None)?;
            opacity(&light, 0.0)?;
            Ok(Ring { root, line, light, chain: None, place: None, beat: Beat::default() })
        }
    }

    pub fn put(&mut self, composition: &IDCompositionDesktopDevice, dxgi: &IDXGIDevice3, place: Option<Place>) -> Result<()> {
        if self.place == place { return Ok(()); }
        let same = self.place.zip(place).is_some_and(|(a, b)| (a.radius, a.color, a.around) == (b.radius, b.color, b.around));
        let other = self.place.zip(place).is_some_and(|(a, b)| a.color != b.color);
        self.place = place;
        // the light of another cover comes while that cover rolls to its place
        if other { fade(&self.root, &ease(composition, 0.0, 1.0, 0.75, 0.0)?)?; }
        unsafe {
            let Some(place) = place else { self.chain = None; self.line.SetContent(None)?; return self.light.SetContent(None); };
            let (outer, half) = (place.still(), place.half());
            let far = (outer * (1.0 + if place.around == Around::Ring { LIGHT } else { AURA })).ceil();
            for (visual, half) in [(&self.line, half), (&self.light, far)] { visual.SetOffsetX2((place.center.0 - half).round())?; visual.SetOffsetY2((place.center.1 - half).round())?; }
            if same { return Ok(()); }
            let light = new_surface(composition, far as i32 * 2, far as i32 * 2)?;
            let mut result = Ok(());
            draw_on(&light, |context| result = shine(context, far, outer, place.color, if place.around == Around::Ring { 0.95 } else { 1.0 }))?;
            result?;
            self.light.SetContent(&light)?;
            let chain = Chain::new(dxgi, half as u32 * 2)?;
            self.line.SetContent(&chain.chain)?;
            self.chain = Some(chain);
        }
        self.show(self.beat)
    }

    /// Draws the ring as the music is now.
    pub fn show(&mut self, beat: Beat) -> Result<()> {
        self.beat = beat;
        let beat = beat.sized();
        let (Some(chain), Some(place)) = (&self.chain, &self.place) else { return Ok(()) };
        chain.show(&Look::new(place, &beat))?;
        opacity(&self.light, if place.around == Around::Ring { 0.25 + 0.75 * beat.bass } else { beat.bass })
    }
}

/// Draws what moves around the cover, with its middle at a point: for the settings, where it stands still. `glow.hlsl` does the same.
fn paint(context: &ID2D1DeviceContext, place: &Place, beat: &Beat, center: (f32, f32)) -> Result<()> {
    if place.around == Around::Ring { return band(context, place, beat, center); }
    const PARTS: usize = 72; // around the disc: with fewer of them corners are seen
    // from the disc to the moving line, and how dense the light is there; it begins softly at the edge of the disc when its breath makes it smallest, so that nothing is seen between them
    const STEPS: [(f32, f32); 5] = [(-1.0, 0.0), (0.0, 0.95), (0.33, 0.68), (0.67, 0.28), (1.0, 0.0)];
    let (still, edge) = (place.still(), place.radius * room(place.around));
    let ways: [(f32, f32, f32); PARTS] = std::array::from_fn(|n| { let angle = n as f32 / PARTS as f32 * TAU; let (x, y) = angle.sin_cos(); (x, y, line(place.around, beat, still, angle) - edge) });
    let rows = STEPS.map(|(step, _)| ways.map(|(x, y, far)| { let r = if step < 0.0 { edge - 1.0 } else { edge + far * step }; (center.0 + r * x, center.1 - r * y) }));
    let color = STEPS.map(|(_, light)| place.color.fade(light).d2d());
    let mut patches = Vec::with_capacity(PARTS * (STEPS.len() - 1));
    for n in 1..STEPS.len() {
        for part in 0..PARTS {
            let next = (part + 1) % PARTS;
            let (a, b, c, d) = (rows[n - 1][part], rows[n - 1][next], rows[n][part], rows[n][next]);
            let at = |out: f32, along: f32| { let mix = |a: f32, b: f32, c: f32, d: f32| { let (near, far) = (a + (b - a) * along / 3.0, c + (d - c) * along / 3.0); near + (far - near) * out / 3.0 }; Vector2 { X: mix(a.0, b.0, c.0, d.0), Y: mix(a.1, b.1, c.1, d.1) } };
            let edge = D2D1_PATCH_EDGE_MODE_ALIASED;
            patches.push(D2D1_GRADIENT_MESH_PATCH {
                point00: at(0.0, 0.0), point01: at(0.0, 1.0), point02: at(0.0, 2.0), point03: at(0.0, 3.0), point10: at(1.0, 0.0), point11: at(1.0, 1.0), point12: at(1.0, 2.0), point13: at(1.0, 3.0),
                point20: at(2.0, 0.0), point21: at(2.0, 1.0), point22: at(2.0, 2.0), point23: at(2.0, 3.0), point30: at(3.0, 0.0), point31: at(3.0, 1.0), point32: at(3.0, 2.0), point33: at(3.0, 3.0),
                color00: color[n - 1], color03: color[n - 1], color30: color[n], color33: color[n],
                topEdgeMode: edge, leftEdgeMode: edge, bottomEdgeMode: edge, rightEdgeMode: edge,
            });
        }
    }
    unsafe { let context: ID2D1DeviceContext2 = context.cast()?; context.DrawGradientMesh(&context.CreateGradientMesh(&patches)?); }
    Ok(())
}

/// The ring: what is between a circle and the moving line.
fn band(context: &ID2D1DeviceContext, place: &Place, beat: &Beat, center: (f32, f32)) -> Result<()> {
    const POINTS: usize = 144;
    let still = place.still() * (1.0 + SWELL * beat.bass);
    unsafe {
        let shape: ID2D1PathGeometry = context.GetFactory()?.CreatePathGeometry()?.cast()?;
        let pen = shape.Open()?;
        for moving in [false, true] {
            let points: [Vector2; POINTS] = std::array::from_fn(|n| {
                let angle = n as f32 / POINTS as f32 * TAU;
                let r = if moving { line(place.around, beat, still, angle) } else { still };
                Vector2 { X: center.0 + r * angle.sin(), Y: center.1 - r * angle.cos() }
            });
            pen.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            pen.AddLines(&points[1..]);
            pen.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        pen.Close()?;
        context.FillGeometry(&shape, &context.CreateSolidColorBrush(&place.color.d2d(), None)?, None);
    }
    Ok(())
}

/// The light behind it: strongest at the circle that stands still, from there outwards it fades, and inwards down to `inner` of it.
fn shine(context: &ID2D1DeviceContext, half: f32, outer: f32, color: Color, inner: f32) -> Result<()> {
    unsafe {
        let from = (inner * outer).min(outer - 1.0);
        let stops: Vec<D2D1_GRADIENT_STOP> = [(0.0, 0.0), (from, 0.0)].into_iter().chain((0..=16).map(|i| { let t = i as f32 / 16.0; (outer + (half - outer) * t, 0.55 * (1.0 - t) * (1.0 - t)) }))
            .map(|(r, a)| D2D1_GRADIENT_STOP { position: r / half, color: color.fade(a).d2d() }).collect();
        let stops = context.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let center = Vector2 { X: half, Y: half };
        let brush = context.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center, radiusX: half, radiusY: half, ..Default::default() }, None, &stops)?;
        context.FillEllipse(&D2D1_ELLIPSE { point: center, radiusX: half, radiusY: half }, &brush);
        Ok(())
    }
}

/// A small picture of a style for the settings, in units.
pub fn sample(d: &Draw, center: (f32, f32), radius: f32, around: Around, theme: &Theme) {
    let beat = Beat { bands: [0.9, 0.5, 0.75, 0.25, 0.6, 0.2, 0.7, 0.35, 0.8], bass: 0.6, turn: 0.5, size: 1.0 };
    let disc = radius * room(around);
    if around != Around::Ring { d.halo(center, disc, WHITE.fade(0.5)); }
    d.circle(center, disc, Color(theme.card, 1.0).mix(BLACK, 0.25));
    d.icon("note24", center, 24.0, theme.subtext.into());
    if around != Around::None { let place = Place { center, radius, color: color(around, false, theme), around }; let _ = paint(d.context, &place, &beat, center); }
}

/// The ring has the colour of the buttons. The light has the one of the cover; this one is for a song without a cover.
pub fn color(around: Around, large: bool, theme: &Theme) -> Color { if large { WHITE } else if around == Around::Ring { theme.button.into() } else { theme.text.into() } }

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
    fn the_picture_is_back_as_soon_as_the_volume_is() {
        // the sound follows the volume a fifth of a second later
        let play = |low: f32| -> Vec<Beat> {
            let (fourier, mut follower) = (Fourier::new(WINDOW), Follower::new());
            let volume = |n: usize| if (100..160).contains(&n) { low } else { 1.0 };
            (0..300usize).map(|n| { let sound: Vec<f32> = (0..WINDOW).map(|i| volume(n.saturating_sub(12)) * tune(n as f32 * 0.016 + i as f32 / RATE as f32)).collect(); follower.follow(&fourier.spectrum(&sound), volume(n), 0.016) }).collect()
        };
        let steady = play(1.0);
        for low in [0.0, 0.0003, 0.01, 0.3] {
            for (n, (a, b)) in play(low).iter().zip(&steady).enumerate().skip(200) {
                assert!((a.bass - b.bass).abs() < 0.1 && a.bands.iter().zip(&b.bands).all(|(a, b)| (a - b).abs() < 0.1), "{low} at {n}: {a:?} instead of {b:?}");
            }
        }
        assert!(play(0.0)[159].quiet(), "nothing moves without sound");
    }

    #[test]
    fn it_grows_smoothly_with_the_volume() {
        let mut follower = Follower::new();
        follower.beat.bass = 1.0;
        let mut go = |part: f32| -> Vec<f32> { (0..120).map(|_| { follower.grow(part, 0.016); follower.beat.sized().bass }).collect() };
        let (up, half, down) = (go(1.0), go(0.5), go(0.0));
        assert!(up.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.08) && up[0] < 0.08, "no jump: {up:?}");
        assert!(half.iter().chain(&down).zip(half.iter().chain(&down).skip(1)).all(|(a, b)| b <= a));
        assert!(up[119] > 0.99 && (0.55..0.7).contains(&half[119]) && down[119] < 0.01, "{} {} {}", up[119], half[119], down[119]);
    }

    #[test]
    fn silence_makes_an_even_ring() {
        let mut follower = Follower { beat: Beat { bands: [1.0; BANDS], bass: 1.0, turn: 1.0, size: 1.0 }, ..Follower::new() };
        for _ in 0..90 { follower.follow(&[0.0; WINDOW / 2], 1.0, 0.016); }
        assert!(follower.beat.quiet());
        assert!((0..100).all(|n| strength(&follower.beat, n as f32) < 0.005));
        assert!((line(Around::Glow, &follower.beat, 100.0, 1.0) - 100.0).abs() < 0.2, "in silence nothing sticks out of the disc");
    }

    #[test]
    fn the_ring_is_smooth_and_closed() {
        let beat = Beat { bands: [1.0, 0.0, 0.8, 0.1, 0.6, 1.0, 0.0, 0.3, 0.9], bass: 0.5, turn: 2.0, size: 1.0 };
        let all: Vec<f32> = (0..=720).map(|n| strength(&beat, (n as f32 / 2.0).to_radians())).collect();
        assert!(all.iter().all(|t| (0.0..=1.0).contains(t)));
        assert!(all.windows(2).all(|w| (w[0] - w[1]).abs() < 0.05) && (all[0] - all[720]).abs() < 1e-3);
    }
}
