//! The interface in pieces that can move: the panes of the window, what is left of them for a moment after a change, and the sheets that lie over
//! everything. A pane that changes is drawn anew only once; the old and the new picture are moved by Windows.
use crate::motion::{self, Glide, ease, fade, opacity};
use crate::window::{draw_in, draw_on, new_surface};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectComposition::*;
use windows::core::Result;

/// How a pane changes: the old picture goes by `out` pixels and fades, the new one comes from `into`. `still`: the new one is there at once and only the old one fades over it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shift { pub out: (f32, f32), pub into: (f32, f32), pub time: f32, pub still: bool }

struct Pane { place: RECT, inner: IDCompositionVisual2 }

struct Sheet { visual: IDCompositionVisual2, surface: IDCompositionSurface, place: RECT, shade: Option<IDCompositionVisual2> }

pub struct Stage {
    pub root: IDCompositionVisual2, pub over: IDCompositionVisual2, // the panes, and the sheets
    ghosts: IDCompositionVisual2, panes: IDCompositionVisual2, veils: IDCompositionVisual2,
    list: Vec<Pane>, surface: Option<(IDCompositionSurface, (i32, i32))>, sheets: Vec<Option<Sheet>>,
    gone: Vec<(IDCompositionVisual2, IDCompositionVisual2, f64)>, // whose child, what, and until when
}

fn area(r: RECT) -> D2D_RECT_F { D2D_RECT_F { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 } }

/// A part of a picture that can move inside of its place.
fn framed(composition: &IDCompositionDesktopDevice, surface: &IDCompositionSurface, place: RECT) -> Result<(IDCompositionVisual2, IDCompositionVisual2)> {
    unsafe {
        let (frame, inner) = (composition.CreateVisual()?, composition.CreateVisual()?);
        inner.SetContent(surface)?;
        inner.SetClip2(&area(place))?;
        frame.SetClip2(&area(place))?;
        frame.AddVisual(&inner, false, None)?;
        Ok((frame, inner))
    }
}

fn slide(composition: &IDCompositionDesktopDevice, visual: &IDCompositionVisual2, from: (f32, f32), to: (f32, f32), time: f32, push: f32) -> Result<()> {
    unsafe {
        if from.0 != to.0 { visual.SetOffsetX(&ease(composition, from.0, to.0, time, push)?)?; } else { visual.SetOffsetX2(to.0)?; }
        if from.1 != to.1 { visual.SetOffsetY(&ease(composition, from.1, to.1, time, push)?) } else { visual.SetOffsetY2(to.1) }
    }
}

/// Grows or shrinks around a place while it comes or goes.
fn zoom(composition: &IDCompositionDesktopDevice, visual: &IDCompositionVisual2, center: (f32, f32), from: f32, to: f32, time: f32) -> Result<()> {
    unsafe {
        let scale = composition.CreateScaleTransform()?;
        scale.SetCenterX2(center.0)?;
        scale.SetCenterY2(center.1)?;
        let way = ease(composition, from, to, time, 1.0)?;
        scale.SetScaleX(&way)?;
        scale.SetScaleY(&way)?;
        visual.SetTransform(&scale)
    }
}

impl Stage {
    pub fn create(composition: &IDCompositionDesktopDevice, sheets: usize) -> Result<Stage> {
        unsafe {
            let visual = || composition.CreateVisual();
            let (root, over, ghosts, panes, veils) = (visual()?, visual()?, visual()?, visual()?, visual()?);
            for part in [&ghosts, &panes, &veils] { root.AddVisual(part, false, None)?; }
            Ok(Stage { root, over, ghosts, panes, veils, list: vec![], surface: None, sheets: (0..sheets).map(|_| None).collect(), gone: vec![] })
        }
    }

    /// Draws the whole interface. `places` are the panes, `shifts` say which of them change and how.
    pub fn draw(&mut self, composition: &IDCompositionDesktopDevice, size: (i32, i32), places: &[RECT], shifts: &[(usize, Shift)], paint: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
        if size.0 <= 0 || size.1 <= 0 { return Ok(()); }
        let same = self.surface.as_ref().is_some_and(|s| s.1 == size);
        let old = if same && !shifts.is_empty() { self.surface.take() } else { None };
        if !same || old.is_some() { self.surface = Some((new_surface(composition, size.0, size.1)?, size)); }
        let surface = self.surface.as_ref().unwrap().0.clone();
        draw_on(&surface, paint)?;
        // another view: all of the old picture goes, all of the new one comes
        let other = self.list.iter().map(|p| p.place).ne(places.iter().copied());
        if let Some((old, _)) = &old {
            for (n, shift) in shifts {
                let place = if other { RECT { left: 0, top: 0, right: size.0, bottom: size.1 } } else { match self.list.get(*n) { Some(p) => p.place, None => continue } };
                let (frame, inner) = framed(composition, old, place)?;
                let parent = if shift.still { &self.veils } else { &self.ghosts };
                unsafe { parent.AddVisual(&frame, false, None)?; }
                slide(composition, &inner, (0.0, 0.0), shift.out, shift.time, 0.5)?;
                fade(&inner, &ease(composition, 1.0, 0.0, shift.time * if shift.still { 1.0 } else { 0.7 }, 0.6)?)?;
                self.gone.push((parent.clone(), frame, motion::now() + shift.time as f64));
                if other { break; }
            }
        }
        if other {
            unsafe { self.panes.RemoveAllVisuals()?; }
            self.list.clear();
            for place in places {
                let (frame, inner) = framed(composition, &surface, *place)?;
                unsafe { self.panes.AddVisual(&frame, false, None)?; }
                self.list.push(Pane { place: *place, inner });
            }
        } else if !same || old.is_some() { for pane in &self.list { unsafe { pane.inner.SetContent(&surface)?; } } }
        if old.is_some() {
            for (n, pane) in self.list.iter().enumerate() {
                let Some((_, shift)) = (if other { shifts.first() } else { shifts.iter().find(|s| s.0 == n) }) else { continue };
                if shift.still { continue; }
                slide(composition, &pane.inner, shift.into, (0.0, 0.0), shift.time, 0.75)?;
                fade(&pane.inner, &ease(composition, 0.0, 1.0, shift.time * 0.85, 0.3)?)?;
            }
        }
        Ok(())
    }

    /// Draws a small part of the interface anew; `part` in pixels.
    pub fn draw_part(&self, part: RECT, paint: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
        let Some((surface, size)) = &self.surface else { return Ok(()) };
        let part = RECT { left: part.left.max(0), top: part.top.max(0), right: part.right.min(size.0), bottom: part.bottom.min(size.1) };
        if part.left >= part.right || part.top >= part.bottom { return Ok(()); }
        draw_in(surface, part, false, paint)
    }

    /// A sheet over the interface: a menu, a window, a message. `None` takes it away. `from` is the place it grows from, `shade` darkens everything behind it.
    pub fn sheet(&mut self, composition: &IDCompositionDesktopDevice, n: usize, place: Option<RECT>, from: (f32, f32), shade: Option<(i32, i32)>, paint: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
        let Some(place) = place else {
            let Some(old) = self.sheets[n].take() else { return Ok(()) };
            let center = ((old.place.right - old.place.left) as f32 / 2.0, (old.place.bottom - old.place.top) as f32 / 2.0);
            zoom(composition, &old.visual, center, 1.0, 0.97, 0.14)?;
            for (visual, full) in std::iter::once((old.visual, 1.0)).chain(old.shade.map(|s| (s, 0.6))) {
                fade(&visual, &ease(composition, full, 0.0, 0.14, 0.4)?)?;
                self.gone.push((self.over.clone(), visual, motion::now() + 0.16));
            }
            return Ok(());
        };
        if self.sheets[n].as_ref().is_some_and(|s| s.place != place) {
            let old = self.sheets[n].take().unwrap(); // it stands elsewhere now: without a show
            for visual in std::iter::once(old.visual).chain(old.shade) { unsafe { self.over.RemoveVisual(&visual)?; } }
            return self.put(composition, n, place, from, shade, false, paint);
        }
        match &self.sheets[n] { Some(sheet) => draw_in(&sheet.surface, place, true, paint), None => self.put(composition, n, place, from, shade, true, paint) }
    }

    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, composition: &IDCompositionDesktopDevice, n: usize, place: RECT, from: (f32, f32), shade: Option<(i32, i32)>, show: bool, paint: impl FnOnce(&ID2D1DeviceContext)) -> Result<()> {
        let surface = new_surface(composition, place.right - place.left, place.bottom - place.top)?;
        draw_in(&surface, place, true, paint)?;
        unsafe {
            let shade = match shade {
                Some(size) => {
                    let (dark, black) = (composition.CreateVisual()?, new_surface(composition, 1, 1)?);
                    draw_on(&black, |context| context.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 })))?;
                    dark.SetContent(&black)?;
                    dark.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
                    dark.SetTransform2(&windows_numerics::Matrix3x2::scale(size.0 as f32, size.1 as f32))?;
                    self.over.AddVisual(&dark, false, None)?;
                    if show { fade(&dark, &ease(composition, 0.0, 0.6, 0.2, 0.4)?)?; } else { opacity(&dark, 0.6)?; }
                    Some(dark)
                }
                None => None,
            };
            let visual = composition.CreateVisual()?;
            visual.SetContent(&surface)?;
            visual.SetOffsetX2(place.left as f32)?;
            visual.SetOffsetY2(place.top as f32)?;
            visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            self.over.AddVisual(&visual, false, None)?;
            if show {
                zoom(composition, &visual, (from.0 - place.left as f32, from.1 - place.top as f32), 0.92, 1.0, 0.22)?;
                fade(&visual, &ease(composition, 0.0, 1.0, 0.16, 0.6)?)?;
            }
            self.sheets[n] = Some(Sheet { visual, surface, place, shade });
        }
        Ok(())
    }

    /// Takes away what has finished its way. True while something is still on it.
    pub fn sweep(&mut self) -> Result<bool> {
        let now = motion::now();
        for (parent, visual, _) in self.gone.extract_if(.., |g| g.2 <= now) { unsafe { parent.RemoveVisual(&visual)?; } }
        Ok(!self.gone.is_empty())
    }
}

/// The round cover: it turns while the music plays, and rolls away when another song comes.
pub struct Wheel { pub root: IDCompositionVisual2, disc: Option<Disc>, gone: Vec<(IDCompositionVisual2, f64)> }

struct Disc { outer: IDCompositionVisual2, inner: IDCompositionVisual2, song: String, size: u32, center: (f32, f32), angle: f32, speed: f32, since: f64, roll: Option<(Glide, f32)> }

pub const TURN: f32 = 360.0 / 25.0; // degrees a second
const ROLL: f32 = 0.75; // seconds

impl Disc {
    /// The angle now and how fast it grows.
    fn angle(&self, now: f64) -> f32 {
        self.angle + self.speed * (now - self.since) as f32 + self.roll.map_or(0.0, |(way, radius)| (way.at(now).0 - way.to()) / radius * 180.0 / std::f32::consts::PI)
    }

    /// Rolls along `way` (pixels from its place) and keeps turning.
    fn turn(&mut self, composition: &IDCompositionDesktopDevice) -> Result<()> {
        unsafe {
            let turn = composition.CreateRotateTransform()?;
            let half = self.size as f32 / 2.0;
            turn.SetCenterX2(half)?;
            turn.SetCenterY2(half)?;
            let now = motion::now();
            let mut pieces = Vec::new();
            if let Some((way, radius)) = self.roll.filter(|r| r.0.ends() > now) {
                // the way is a cubic, so the turning on it is one too
                let degrees = 180.0 / std::f32::consts::PI / radius;
                let mut p = way.piece(now);
                p.value = self.angle(now);
                p.speed = p.speed * degrees + self.speed;
                (p.b, p.c) = (p.b * degrees, p.c * degrees);
                pieces.push(p);
                pieces.push(motion::Piece { at: (way.ends() - now) as f32, value: self.angle + self.speed * (way.ends() - self.since) as f32, speed: self.speed, ..Default::default() });
            } else { pieces.push(motion::Piece { value: self.angle(now) % 360.0, speed: self.speed, ..Default::default() }); }
            if self.speed == 0.0 && pieces.len() == 1 { turn.SetAngle2(pieces[0].value)?; }
            else { turn.SetAngle(&motion::endless(composition, now, &pieces)?)?; }
            self.inner.SetTransform(&turn)
        }
    }
}

impl Wheel {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Wheel> { Ok(Wheel { root: unsafe { composition.CreateVisual()? }, disc: None, gone: vec![] }) }


    /// The part of the window in which the cover may be seen.
    pub fn frame(&self, place: Option<RECT>) -> Result<()> { unsafe { match place { Some(place) => self.root.SetClip2(&area(place)), None => self.root.SetClip(None) } } }

    /// Another cover. `toward` 1: the old one rolls away to the left and the new one comes from the right; -1: the other way; 0: at once.
    /// `reach` is how many pixels they roll; `size` the side of the picture with its ring, `radius` that of the disc itself.
    #[allow(clippy::too_many_arguments)]
    pub fn put(&mut self, composition: &IDCompositionDesktopDevice, song: &str, surface: Option<&IDCompositionSurface>, size: u32, radius: f32, center: (f32, f32), toward: f32, reach: f32, playing: bool, show: bool) -> Result<()> {
        let now = motion::now();
        let old = self.disc.take();
        let mut angle = 0.0;
        let mut grown = None;
        if let Some(mut old) = old {
            if old.song == song { angle = old.angle(now) % 360.0; grown = Some((old.size as f32 / size as f32, old.center)); }
            if toward != 0.0 {
                let mut way = Glide::still(old.roll.map_or(0.0, |r| r.0.at(now).0 - r.0.to()));
                (old.angle, old.since) = (old.angle(now), now);
                way.go(-toward * reach, ROLL, 0.0, 0.0);
                old.angle += way.to() / radius * 180.0 / std::f32::consts::PI;
                old.roll = Some((way, radius));
                old.turn(composition)?;
                unsafe { old.outer.SetOffsetX(&way.map(|v| v + old.center.0 - old.size as f32 / 2.0, way.to() + old.center.0 - old.size as f32 / 2.0, 1.0).curve(composition)?)?; }
                fade(&old.outer, &ease(composition, 1.0, 0.0, ROLL, 0.0)?)?;
                self.gone.push((old.outer, now + ROLL as f64));
            } else if grown.is_none() && surface.is_some() {
                fade(&old.outer, &ease(composition, 1.0, 0.0, 0.3, 0.3)?)?;
                self.gone.push((old.outer, now + 0.3));
            } else { unsafe { self.root.RemoveVisual(&old.outer)?; } }
        }
        let Some(surface) = surface else { return Ok(()) };
        unsafe {
            let (outer, inner) = (composition.CreateVisual()?, composition.CreateVisual()?);
            outer.AddVisual(&inner, false, None)?;
            inner.SetContent(surface)?;
            inner.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            self.root.AddVisual(&outer, false, None)?;
            let half = size as f32 / 2.0;
            let (left, top) = ((center.0 - half).round(), (center.1 - half).round());
            let mut roll = None;
            outer.SetOffsetY2(top)?;
            if toward != 0.0 {
                let mut way = Glide::still(toward * reach);
                way.go(0.0, ROLL, 0.0, 0.0);
                outer.SetOffsetX(&way.map(|v| v + left, left, 1.0).curve(composition)?)?;
                fade(&outer, &ease(composition, 0.0, 1.0, ROLL * 0.8, 0.0)?)?;
                roll = Some((way, radius));
            } else { outer.SetOffsetX2(left)?; }
            if let Some((scale, from)) = grown.filter(|_| show) {
                // the same cover in another view goes from its old place to the new one
                let time = 0.45;
                let zoom = composition.CreateScaleTransform()?;
                (zoom.SetCenterX2(half)?, zoom.SetCenterY2(half)?);
                let way = ease(composition, scale, 1.0, time, 0.5)?;
                (zoom.SetScaleX(&way)?, zoom.SetScaleY(&way)?);
                outer.SetTransform(&zoom)?;
                slide(composition, &outer, ((from.0 - half).round(), (from.1 - half).round()), (left, top), time, 0.5)?;
            }
            let mut disc = Disc { outer, inner, song: song.into(), size, center, angle, speed: if playing { TURN } else { 0.0 }, since: now, roll };
            disc.turn(composition)?;
            self.disc = Some(disc);
        }
        Ok(())
    }

    /// The window has another size, or the music starts or stops.
    pub fn keep(&mut self, composition: &IDCompositionDesktopDevice, center: (f32, f32), playing: bool) -> Result<()> {
        let Some(disc) = &mut self.disc else { return Ok(()) };
        if disc.center != center {
            let half = disc.size as f32 / 2.0;
            unsafe { disc.outer.SetOffsetX2((center.0 - half).round())?; disc.outer.SetOffsetY2((center.1 - half).round())?; }
            opacity(&disc.outer, 1.0)?;
            disc.center = center;
        }
        let speed = if playing { TURN } else { 0.0 };
        if disc.speed == speed { return Ok(()); }
        let now = motion::now();
        disc.angle += disc.speed * (now - disc.since) as f32;
        (disc.since, disc.speed) = (now, speed);
        disc.turn(composition)
    }

    pub fn sweep(&mut self) -> Result<bool> {
        let now = motion::now();
        for (visual, _) in self.gone.extract_if(.., |g| g.1 <= now) { unsafe { self.root.RemoveVisual(&visual)?; } }
        Ok(!self.gone.is_empty())
    }
}

/// The green columns that jump next to the track that plays.
pub struct Jumpers { pub root: IDCompositionVisual2, shown: Option<((f32, f32), RECT, f32)> }

impl Jumpers {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Jumpers> { Ok(Jumpers { root: unsafe { composition.CreateVisual()? }, shown: None }) }

    /// `center` in pixels, `seen` the part of the window they may be in.
    pub fn show(&mut self, composition: &IDCompositionDesktopDevice, at: Option<((f32, f32), RECT)>, scale: f32) -> Result<()> {
        let at = at.map(|(center, seen)| (center, seen, scale));
        if self.shown == at { return Ok(()); }
        let new = self.shown.is_none() || self.shown.map(|s| s.2) != at.map(|a| a.2);
        self.shown = at;
        unsafe {
            let Some((center, seen, _)) = at else { return self.root.RemoveAllVisuals() };
            let (left, top) = ((center.0 - 7.0 * scale).round(), (center.1 - 6.0 * scale).round());
            self.root.SetOffsetX2(left)?;
            self.root.SetOffsetY2(top)?;
            self.root.SetClip2(&D2D_RECT_F { left: seen.left as f32 - left, top: seen.top as f32 - top, right: seen.right as f32 - left, bottom: seen.bottom as f32 - top })?;
            if !new { return Ok(()); }
            self.root.RemoveAllVisuals()?;
            let (wide, high) = ((2.7 * scale).round().max(1.0), (12.0 * scale).round());
            let surface = new_surface(composition, wide as i32, high as i32)?;
            draw_on(&surface, |context| context.Clear(Some(&D2D1_COLOR_F { r: 0x1e as f32 / 255.0, g: 0xd7 as f32 / 255.0, b: 0x60 as f32 / 255.0, a: 1.0 })))?;
            for i in 0..4 {
                let (bar, clip, jump) = (composition.CreateVisual()?, composition.CreateRectangleClip()?, composition.CreateAnimation()?);
                bar.SetContent(&surface)?;
                bar.SetOffsetX2((3.7 * scale * i as f32).round())?;
                jump.AddSinusoidal(0.0, 0.375 * high, 0.375 * high, 1000.0 / (std::f32::consts::TAU * (170.0 + 37.0 * i as f32)), 109.0 * i as f32)?;
                (clip.SetLeft2(0.0)?, clip.SetRight2(wide)?, clip.SetBottom2(high)?, clip.SetTop(&jump)?);
                bar.SetClip(&clip)?;
                self.root.AddVisual(&bar, false, None)?;
            }
            fade(&self.root, &ease(composition, 0.0, 1.0, 0.3, 0.0)?)
        }
    }
}
