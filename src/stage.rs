//! The interface in pieces that can move: the panes of the window, what is left of them for a moment after a change, and the sheets that lie over
//! everything. A pane that changes is drawn anew only once; the old and the new picture are moved by Windows.
use crate::motion::{self, Glide, Swing, ease, fade, opacity};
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

    /// A sheet and the corner where it lies, for what moves on it.
    pub fn lying(&self, n: usize) -> Option<(IDCompositionVisual2, (f32, f32))> { self.sheets[n].as_ref().map(|s| (s.visual.clone(), (s.place.left as f32, s.place.top as f32))) }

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

/// The covers: that of the song in the middle, half of the one before at its left and of the next one at its right. When another song comes, all of them
/// roll on by one place. The middle one sways a little while the music plays, and its light breathes.
pub struct Wheel { pub root: IDCompositionVisual2, pub beats: bool, discs: Vec<Disc>, gone: Vec<(IDCompositionVisual2, f64)>, seat: Seat } // beats: the light moves with the music, drawn over the discs

/// What a disc shows: the address of the song and that of its picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face { pub song: String, pub picture: String }

/// The pictures of a disc: whole, and faded out for its places at the left and at the right; and the light behind it while it is in the middle.
#[derive(Clone)]
pub struct Skin { pub whole: IDCompositionSurface, pub sides: Option<[IDCompositionSurface; 2]>, pub glow: IDCompositionSurface }

/// Where the discs are, in pixels: the middle, how far the others are from it, the radius, the side of the pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seat { pub center: (f32, f32), pub gap: f32, pub radius: f32, pub side: u32, pub alone: bool }

pub const SMALL: f32 = 0.6; // the discs at the sides against the middle one
pub const TILT: f32 = 50.0; // degrees: as far as they have rolled
const ROLL: f32 = 0.75; // seconds
const CALM: f32 = 0.75; // the light behind the middle disc while the music plays; without music it is 1
const DIM: f32 = 0.2; // the same when a light that moves with the music lies over it: a strong one would hide it

struct Disc {
    face: Face, place: i32, side_of: i32, side: u32, outer: IDCompositionVisual2, inner: IDCompositionVisual2, whole: IDCompositionVisual2, sides: Vec<IDCompositionVisual2>, glow: Option<IDCompositionVisual2>,
    x: Glide, y: Glide, seen: Glide, full: Glide, tilt: Swing, size: Swing, light: Swing, beats: bool,
}

impl Seat {
    fn x(&self, place: i32) -> f32 { self.center.0 + self.gap * place as f32 }
    fn seen(&self, place: i32) -> f32 { if place == 0 || place.abs() == 1 && !self.alone { 1.0 } else { 0.0 } }
}

impl Disc {
    /// How strong the light behind the middle disc is.
    fn shine(&self, playing: bool) -> f32 { if !playing { 1.0 } else if self.beats { DIM } else { CALM } }

    /// Sends it to a place; `time` 0 puts it there at once.
    fn go(&mut self, composition: &IDCompositionDesktopDevice, seat: &Seat, place: i32, seen: f32, playing: bool, time: f32) -> Result<()> {
        let middle = place == 0;
        let size = if middle { 1.0 } else { SMALL };
        let time = time.max(1e-3);
        if place != 0 { self.side_of = place; }
        self.place = place;
        self.x.go(seat.x(place), time, 0.0, 0.0);
        self.y.go(seat.center.1, time, 0.0, 0.0);
        self.seen.go(seen, time * if seen > 0.0 { 0.8 } else { 1.0 }, 0.0, 0.0);
        self.full.go(if middle { 1.0 } else { 0.0 }, time, 0.0, 0.0);
        self.size.go(size, time, playing && middle);
        self.tilt.go(TILT * place.clamp(-1, 1) as f32, time, playing && middle);
        self.light.go(if middle { self.shine(playing) } else { 0.0 }, time.max(0.6), playing && middle);
        self.move_on(composition)
    }

    /// The music starts or stops.
    fn play(&mut self, composition: &IDCompositionDesktopDevice, playing: bool) -> Result<()> {
        self.size.go(1.0, 0.6, playing);
        self.tilt.go(0.0, 0.6, playing);
        self.light.go(self.shine(playing), 0.6, playing);
        self.move_on(composition)
    }

    fn move_on(&self, composition: &IDCompositionDesktopDevice) -> Result<()> {
        let half = self.side as f32 / 2.0;
        unsafe {
            for (way, across) in [(&self.x, true), (&self.y, false)] {
                let curve = way.map(|v| v - half, (way.to() - half).round(), 1.0).curve(composition)?;
                if across { self.outer.SetOffsetX(&curve)?; } else { self.outer.SetOffsetY(&curve)?; }
            }
            let (zoom, turn) = (composition.CreateScaleTransform()?, composition.CreateRotateTransform()?);
            (zoom.SetCenterX2(half)?, zoom.SetCenterY2(half)?, turn.SetCenterX2(half)?, turn.SetCenterY2(half)?);
            let size = self.size.curve(composition)?;
            (zoom.SetScaleX(&size)?, zoom.SetScaleY(&size)?, turn.SetAngle(&self.tilt.curve(composition)?)?);
            self.outer.SetTransform(&zoom)?;
            self.inner.SetTransform(&turn)?;
            fade(&self.outer, &self.seen.curve(composition)?)?;
            fade(&self.whole, &self.full.curve(composition)?)?;
            // under the whole picture lies the faded one of the side to which the disc goes or from which it comes; it has a light of its own, so it is not there when the disc is in the middle
            let under = self.full.under(composition)?;
            for (n, side) in self.sides.iter().enumerate() { if (n == 0) == (self.side_of < 0) { fade(side, &under)?; } else { opacity(side, 0.0)?; } }
            if let Some(glow) = &self.glow { fade(glow, &self.light.curve(composition)?)?; }
        }
        Ok(())
    }
}

impl Wheel {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Wheel> { Ok(Wheel { root: unsafe { composition.CreateVisual()? }, beats: false, discs: vec![], gone: vec![], seat: Seat::default() }) }

    /// The part of the window in which the covers may be seen.
    pub fn frame(&self, place: Option<RECT>) -> Result<()> { unsafe { match place { Some(place) => self.root.SetClip2(&area(place)), None => self.root.SetClip(None) } } }

    pub fn has(&self, face: &Face, side: u32) -> bool { self.discs.iter().any(|d| d.face == *face && d.side == side) }

    /// Shows the covers before, of now and after. `toward` 1: they roll to the left, -1: to the right, 0: nothing rolls. `skins` are the pictures of
    /// the ones that are new here.
    pub fn put(&mut self, composition: &IDCompositionDesktopDevice, faces: &[Option<Face>; 3], skins: &mut Vec<(Face, Skin)>, seat: Seat, toward: i32, playing: bool) -> Result<()> {
        let now = motion::now();
        let grown = self.seat.side != seat.side && !self.discs.is_empty(); // the same covers in another view
        let mut old = std::mem::take(&mut self.discs);
        let from = old.iter().find(|d| d.place == 0).map(|d| (d.face.song.clone(), d.x.at(now).0, d.y.at(now).0, d.side as f32 * d.size.at(now) / seat.side as f32));
        let time = if toward != 0 { ROLL } else { 0.35 };
        // the middle one first: it gets the nearest disc if a song is there twice
        for place in [0, -1, 1] {
            let Some(face) = &faces[(place + 1) as usize] else { continue };
            let known = (0..old.len()).filter(|n| old[*n].face == *face && old[*n].side == seat.side).min_by_key(|n| (old[*n].place - toward - place).abs());
            if let Some(n) = known {
                let mut disc = old.remove(n);
                disc.beats = self.beats;
                disc.go(composition, &seat, place, seat.seen(place), playing, time)?;
                self.discs.push(disc);
                continue;
            }
            let Some(n) = skins.iter().position(|s| s.0 == *face) else { continue };
            // the same song twice needs its pictures twice
            let skin = if faces.iter().flatten().filter(|f| *f == face).count() > 1 { skins[n].1.clone() } else { skins.remove(n).1 };
            let mut disc = self.make(composition, face, skin, &seat, place + toward)?;
            if let Some((_, x, y, size)) = from.as_ref().filter(|f| grown && place == 0 && f.0 == face.song) {
                // it goes from its old place in the window to the new one
                (disc.x, disc.y, disc.seen, disc.full) = (Glide::still(*x), Glide::still(*y), Glide::still(1.0), Glide::still(1.0));
                disc.size = Swing::still(*size, BREATH.0, BREATH.1, true);
                disc.go(composition, &seat, 0, 1.0, playing, 0.45)?;
            } else { disc.go(composition, &seat, place, seat.seen(place), playing, time)?; }
            self.discs.push(disc);
        }
        for mut disc in old {
            if grown { unsafe { self.root.RemoveVisual(&disc.outer)?; } continue; }
            let place = disc.place - toward;
            disc.go(composition, &seat, place, 0.0, false, time)?;
            self.gone.push((disc.outer, now + time as f64));
        }
        // the middle one lies over the others
        if let Some(disc) = self.discs.iter().find(|d| d.place == 0) { unsafe { self.root.RemoveVisual(&disc.outer)?; self.root.AddVisual(&disc.outer, false, None)?; } }
        self.seat = seat;
        Ok(())
    }

    fn make(&self, composition: &IDCompositionDesktopDevice, face: &Face, skin: Skin, seat: &Seat, place: i32) -> Result<Disc> {
        unsafe {
            let new = |content: &IDCompositionSurface, into: &IDCompositionVisual2| -> Result<IDCompositionVisual2> {
                let visual = composition.CreateVisual()?;
                visual.SetContent(content)?;
                visual.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                into.AddVisual(&visual, false, None)?;
                Ok(visual)
            };
            let (outer, inner) = (composition.CreateVisual()?, composition.CreateVisual()?);
            let light = new(&skin.glow, &outer)?;
            opacity(&light, 0.0)?;
            outer.AddVisual(&inner, false, None)?;
            let sides = skin.sides.iter().flatten().map(|s| new(s, &inner)).collect::<Result<Vec<_>>>()?;
            let whole = new(&skin.whole, &inner)?;
            for side in &sides { opacity(side, 0.0)?; }
            opacity(&outer, 0.0)?;
            self.root.AddVisual(&outer, false, None)?;
            let middle = place == 0;
            Ok(Disc { face: face.clone(), place, side_of: place, beats: self.beats, side: seat.side, outer, inner, whole, sides, glow: Some(light),
                x: Glide::still(seat.x(place)), y: Glide::still(seat.center.1), seen: Glide::still(0.0), full: Glide::still(if middle { 1.0 } else { 0.0 }),
                tilt: Swing::still(TILT * place.clamp(-1, 1) as f32, 2.2, 9.0, false), size: Swing::still(if middle { 1.0 } else { SMALL }, BREATH.0, BREATH.1, true), light: Swing::still(0.0, 0.1, BREATH.1, true) })
        }
    }

    /// The window has another size, or the music starts or stops. True if the discs were moved.
    pub fn keep(&mut self, composition: &IDCompositionDesktopDevice, seat: Seat, playing: bool) -> Result<bool> {
        let moved = self.seat != seat;
        self.seat = seat;
        for disc in &mut self.discs {
            if moved { let place = disc.place; disc.go(composition, &seat, place, seat.seen(place), playing, 0.0)?; }
            else if disc.place == 0 && (disc.size.on() != playing || disc.beats != self.beats) { disc.beats = self.beats; disc.play(composition, playing)?; }
        }
        Ok(moved)
    }

    pub fn sweep(&mut self) -> Result<bool> {
        let now = motion::now();
        for (visual, _) in self.gone.extract_if(.., |g| g.1 <= now) { unsafe { self.root.RemoveVisual(&visual)?; } }
        Ok(!self.gone.is_empty())
    }
}

pub const BREATH: (f32, f32) = (0.008, 4.5); // how much the cover grows with every breath, and how long one takes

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
