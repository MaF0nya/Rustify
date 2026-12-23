//! How far the song is: the filled part of its bar, the bright part of its picture in the window of a cut, and the seconds that roll on.
//! Everything is drawn once; Windows moves it by the clock of the sound.
use crate::assets::Assets;
use crate::draw::{Align, Color, Draw, WHITE, rect};
use crate::motion::{self, Glide, Piece, curve, fade, opacity};
use crate::ui::SMALL;
use crate::verses::Clock;
use crate::window::{draw_in, draw_on, new_surface};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectComposition::*;
use windows::core::Result;

/// A way that goes from where something is to where the song is, and on with the song.
#[derive(Clone, Debug, Default, PartialEq)]
struct Way { start: f64, pieces: Vec<Piece>, end: (f32, f32) }

impl Way {
    /// `at` is where the song is now, `speed` how fast it goes, `last` where it stops. `from`: where this was, with its speed, and the time to catch up.
    fn new(now: f64, at: f32, speed: f32, last: f32, from: Option<((f32, f32), f32)>) -> Way {
        let mut pieces = vec![];
        let mut begin = 0.0;
        if let Some(((x, v), time)) = from {
            let way = (at + speed * time).min(last.max(at)) - x;
            pieces.push(Piece { at: 0.0, value: x, speed: v, b: (3.0 * way - (2.0 * v + speed) * time) / (time * time), c: ((v + speed) * time - 2.0 * way) / (time * time * time) });
            begin = time;
        }
        let here = at + speed * begin;
        if speed <= 0.0 || here >= last { return Way { start: now, pieces, end: (begin.max(1e-3), if speed > 0.0 { last.max(at) } else { at }) }; }
        pieces.push(Piece { at: begin, value: here, speed, b: 0.0, c: 0.0 });
        Way { start: now, pieces, end: (begin + (last - here) / speed, last) }
    }

    fn at(&self, now: f64) -> (f32, f32) {
        let t = (now - self.start) as f32;
        if t >= self.end.0 { return (self.end.1, 0.0); }
        let Some(p) = self.pieces.iter().rfind(|p| p.at <= t).or(self.pieces.first()) else { return (self.end.1, 0.0) };
        let t = (t - p.at).max(0.0);
        (p.value + t * (p.speed + t * (p.b + t * p.c)), p.speed + t * (2.0 * p.b + 3.0 * t * p.c))
    }
}

/// The part of a picture up to where the song is, and the head at its end.
pub struct Course<K> {
    pub root: IDCompositionVisual2, full: IDCompositionVisual2, clip: IDCompositionRectangleClip, head: IDCompositionVisual2,
    picture: Option<(IDCompositionSurface, (i32, i32))>, top: Option<(IDCompositionSurface, (i32, i32))>, look: Option<K>,
    way: Way, clock: Option<Clock>, span: (f32, f32, f32, f32),
}

fn surface(composition: &IDCompositionDesktopDevice, slot: &mut Option<(IDCompositionSurface, (i32, i32))>, visual: &IDCompositionVisual2, size: (i32, i32)) -> Result<IDCompositionSurface> {
    if slot.as_ref().is_none_or(|s| s.1 != size) {
        let new = new_surface(composition, size.0, size.1)?;
        unsafe { visual.SetContent(&new)?; }
        *slot = Some((new, size));
    }
    Ok(slot.as_ref().unwrap().0.clone())
}

impl<K: PartialEq> Course<K> {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Course<K>> {
        unsafe {
            let (root, full, head, clip) = (composition.CreateVisual()?, composition.CreateVisual()?, composition.CreateVisual()?, composition.CreateRectangleClip()?);
            full.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?; // its end lies between two pixels most of the time
            head.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            head.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            full.SetClip(&clip)?;
            for part in [&full, &head] { root.AddVisual(part, false, None)?; }
            Ok(Course { root, full, clip, head, picture: None, top: None, look: None, way: Way::default(), clock: None, span: Default::default() })
        }
    }

    pub fn hide(&mut self) -> Result<()> { if self.look.take().is_some() { self.clock = None; opacity(&self.root, 0.0)?; } Ok(()) }

    /// Draws the filled picture if it looks different from before. `place` is where the picture is, in pixels, `bar` the part of it that fills up with corners of
    /// `round`, `head` the size of the head. True if it was not to be seen before.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, composition: &IDCompositionDesktopDevice, look: K, place: RECT, bar: (f32, f32, f32), head: (i32, i32), from: (f32, f32), full: impl FnOnce(&ID2D1DeviceContext), top: impl FnOnce(&ID2D1DeviceContext)) -> Result<bool> {
        if self.look.as_ref() == Some(&look) { return Ok(false); }
        let new = self.look.replace(look).is_none();
        let picture = surface(composition, &mut self.picture, &self.full, (place.right - place.left, place.bottom - place.top))?;
        draw_in(&picture, place, true, full)?;
        draw_on(&surface(composition, &mut self.top, &self.head, head)?, top)?;
        unsafe {
            self.full.SetOffsetX2(place.left as f32 - from.0)?;
            self.full.SetOffsetY2(place.top as f32 - from.1)?;
            self.head.SetOffsetY2((bar.0 + bar.1) / 2.0 - head.1 as f32 / 2.0 - from.1)?;
            (self.clip.SetLeft2(-1e6)?, self.clip.SetTop2(bar.0 - place.top as f32)?, self.clip.SetBottom2(bar.1 - place.top as f32)?);
            for set in [self.clip.SetTopRightRadiusX2(bar.2), self.clip.SetTopRightRadiusY2(bar.2), self.clip.SetBottomRightRadiusX2(bar.2), self.clip.SetBottomRightRadiusY2(bar.2)] { set?; }
        }
        if new { opacity(&self.root, 1.0)?; self.clock = None; }
        Ok(new)
    }

    /// Lets it run: the moments `span` (milliseconds) lie at the pixels `line`, the song ends after `length`; `left` is where the picture begins, `from` the corner of its parent. It takes
    /// `time` to get where the song is.
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, composition: &IDCompositionDesktopDevice, clock: Clock, span: (f32, f32), line: (f32, f32), length: f32, left: f32, from: f32, time: f32) -> Result<bool> {
        let near = match (self.clock, clock) { (Some(Clock::Runs { zero: a }), Clock::Runs { zero: b }) => (a - b).abs() < 0.04, (a, b) => a == Some(b) };
        let (here, same) = ((span.0, span.1, line.0, line.1), (span.0, span.1, line.0, line.1) == self.span);
        if near && same { return Ok(false); }
        let now = motion::now();
        // another size of the window: it is there at once
        let old = Some(self.way.at(now)).filter(|_| time > 0.0 && self.clock.is_some() && self.span.2 == line.0 && self.span.3 == line.1);
        (self.clock, self.span) = (Some(clock), here);
        let per = (line.1 - line.0) / (span.1 - span.0).max(1.0);
        let at = line.0 + (clock.ms() as f32 - span.0) * per;
        let speed = if let Clock::Runs { .. } = clock { per * 1000.0 } else { 0.0 };
self.way = Way::new(now, at, speed, line.0 + (length - span.0) * per, old.map(|o| (o, time)));
        let moved = |by: f32| { let pieces: Vec<Piece> = self.way.pieces.iter().map(|p| Piece { value: p.value - by, ..*p }).collect(); curve(composition, self.way.start, &pieces, (self.way.end.0, self.way.end.1 - by)) };
        let head = self.top.as_ref().map_or(0.0, |t| t.1.0 as f32 / 2.0);
        unsafe {
            self.clip.SetRight(&moved(left)?)?;
            self.head.SetOffsetX(&moved(from + head)?)?;
        }
        Ok(true)
    }
}

// ---------- the seconds ----------

const SIGNS: [&str; 11] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", ":"];
const ROLL: f32 = 0.32; // seconds that a digit takes

/// One sign of the clock: the old digit and the new one, both windows on a strip with all of them.
struct Sign { parts: [IDCompositionVisual2; 2], front: usize, shown: usize }

/// The time at the left of the bar.
pub struct Digits { pub root: IDCompositionVisual2, signs: Vec<Sign>, words: String, look: Option<(usize, Color, f32, f32, f32)>, high: f32 }

impl Digits {
    pub fn create(composition: &IDCompositionDesktopDevice) -> Result<Digits> { Ok(Digits { root: unsafe { composition.CreateVisual()? }, signs: vec![], words: String::new(), look: None, high: 0.0 }) }

    pub fn hide(&mut self) -> Result<()> { if self.look.take().is_some() { self.signs.clear(); self.words.clear(); unsafe { self.root.RemoveAllVisuals()?; } } Ok(()) }

    /// Shows `words`, whose right end is at `right` and whose line begins at `top` (units). What changes rolls, after `wait` seconds; without `rolls` it is there at once.
    #[allow(clippy::too_many_arguments)]
    pub fn show(&mut self, composition: &IDCompositionDesktopDevice, assets: &Assets, words: &str, right: f32, top: f32, color: Color, scale: f32, wait: f32, rolls: bool) -> Result<bool> {
        let look = Some((words.len(), color, right, top, scale));
        if self.look != look {
            self.look = look;
            return self.build(composition, assets, words, right, top, color, scale).map(|_| true);
        }
        if self.words == words { return Ok(false); }
        let way = if words > self.words.as_str() { 1.0 } else { -1.0 };
        self.words = words.into();
        for (sign, new) in self.signs.iter_mut().zip(words.chars()) {
            let new = new.to_digit(10).unwrap_or(10) as usize;
            if std::mem::replace(&mut sign.shown, new) == new { continue; }
            sign.front ^= 1;
            let (comes, goes) = (&sign.parts[sign.front], &sign.parts[sign.front ^ 1]);
            let far = 0.6 * self.high * way;
            window_on(comes, new, self.high)?;
            if !rolls { place(comes, new, self.high, 0.0)?; opacity(comes, 1.0)?; opacity(goes, 0.0)?; continue; }
            let glide = |from: f32, to: f32, time: f32| { let mut g = Glide::still(from); g.go(to, time, wait, 0.0); g.curve(composition) };
            let base = -(new as f32) * self.high;
            unsafe { comes.SetOffsetY(&glide(base + far, base, ROLL)?)?; }
            fade(comes, &glide(0.0, 1.0, ROLL)?)?;
            fade(goes, &glide(1.0, 0.0, ROLL * 0.8)?)?;
        }
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn build(&mut self, composition: &IDCompositionDesktopDevice, assets: &Assets, words: &str, right: f32, top: f32, color: Color, scale: f32) -> Result<()> {
        self.signs.clear();
        self.words = words.into();
        self.high = (18.0 * scale).ceil();
        let wide = |c: char| assets.width(&c.to_string(), SMALL.even());
        let mut x = right - words.chars().map(wide).sum::<f32>();
        let line = (top * scale).floor();
        unsafe {
            self.root.RemoveAllVisuals()?;
            for c in words.chars() {
                let (left, w) = ((x * scale).floor() - 1.0, wide(c));
                // every place has its own strip: the letters lie between the pixels just as in a line of text
                let strip = new_surface(composition, (w * scale).ceil() as i32 + 3, self.high as i32 * SIGNS.len() as i32)?;
                draw_on(&strip, |context| if let Ok(d) = Draw::new(context, assets, scale) {
                    for (n, sign) in SIGNS.iter().enumerate() { d.text_at(sign, SMALL.even(), rect(x - left / scale, (n as f32 * self.high + top * scale - line) / scale, w + 1.0, 18.0), color, Align::Left); }
                    d.finish();
                })?;
                let cell = composition.CreateVisual()?;
                cell.SetOffsetX2(left)?;
                cell.SetOffsetY2(line)?;
                cell.SetClip2(&D2D_RECT_F { left: 0.0, top: 0.0, right: (w * scale).ceil() + 3.0, bottom: self.high })?;
                let shown = c.to_digit(10).unwrap_or(10) as usize;
                let parts = [composition.CreateVisual()?, composition.CreateVisual()?];
                for (n, part) in parts.iter().enumerate() {
                    part.SetContent(&strip)?;
                    part.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
                    window_on(part, shown, self.high)?;
                    place(part, shown, self.high, 0.0)?;
                    opacity(part, if n == 0 { 1.0 } else { 0.0 })?;
                    cell.AddVisual(part, false, None)?;
                }
                self.root.AddVisual(&cell, false, None)?;
                self.signs.push(Sign { parts, front: 0, shown });
                x += w;
            }
        }
        Ok(())
    }
}

/// Only one sign of the strip is seen.
fn window_on(visual: &IDCompositionVisual2, n: usize, high: f32) -> Result<()> { unsafe { visual.SetClip2(&D2D_RECT_F { left: 0.0, top: n as f32 * high, right: 1000.0, bottom: (n + 1) as f32 * high }) } }
fn place(visual: &IDCompositionVisual2, n: usize, high: f32, by: f32) -> Result<()> { unsafe { visual.SetOffsetY2(by - n as f32 * high) } }

/// The round head on the bar.
pub fn knob(d: &Draw, side: f32, on: f32) { d.circle((side / 2.0, side / 2.0), 6.0 * on, WHITE); }
/// The line on the picture of a song.
pub fn needle(d: &Draw, wide: f32, high: f32) { d.fill(rect(wide / 2.0 - 0.75, 0.0, 1.5, high), 0.0, WHITE); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_catches_up_and_goes_on_with_the_song() {
        let way = Way::new(10.0, 100.0, 5.0, 200.0, Some(((20.0, 0.0), 0.5)));
        let at = |t: f64| way.at(t).0;
        assert_eq!((at(10.0), at(10.5), at(12.0), at(99.0)), (20.0, 102.5, 110.0, 200.0));
        assert!((way.at(10.4999).1 - 5.0).abs() < 0.5 && (0..50).all(|i| at(10.0 + i as f64 / 100.0) <= at(10.01 + i as f64 / 100.0)));
        assert_eq!(Way::new(1.0, 7.0, 0.0, 200.0, None).at(5.0), (7.0, 0.0));
        assert_eq!(Way::new(1.0, 199.0, 5.0, 200.0, Some(((20.0, 0.0), 0.5))).at(5.0).0, 200.0);
    }
}
