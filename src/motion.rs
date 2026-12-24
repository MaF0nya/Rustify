//! Movements that Windows plays by itself on every frame of the monitor: this program only says once where something goes and how long it takes.
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::System::Performance::*;
use windows::core::{Interface, Result};

fn frequency() -> f64 {
    static ONCE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *ONCE.get_or_init(|| { let mut second = 0; unsafe { let _ = QueryPerformanceFrequency(&mut second); } second as f64 })
}

/// The clock of the movements, in seconds.
pub fn now() -> f64 {
    let mut now = 0;
    unsafe { let _ = QueryPerformanceCounter(&mut now); }
    now as f64 / frequency()
}

/// A value on its way: it starts with a speed, slows down and stands at the end. A new goal on the way takes over the speed, so nothing jerks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide { from: f32, speed: f32, to: f32, start: f64, time: f32 }

impl Glide {
    pub fn still(value: f32) -> Glide { Glide { from: value, speed: 0.0, to: value, start: 0.0, time: 0.0 } }
    pub fn to(&self) -> f32 { self.to }
    pub fn ends(&self) -> f64 { self.start + self.time as f64 }

    /// `x = from + speed·t + b·t² + c·t³` comes to `to` after `time` with no speed left.
    fn shape(&self) -> (f32, f32) {
        let (way, t) = (self.to - self.from, self.time.max(1e-3));
        ((3.0 * way - 2.0 * self.speed * t) / (t * t), (self.speed * t - 2.0 * way) / (t * t * t))
    }

    /// The value at a moment and its speed.
    pub fn at(&self, now: f64) -> (f32, f32) {
        let t = (now - self.start) as f32;
        if t >= self.time { return (self.to, 0.0); }
        if t <= 0.0 { return (self.from, 0.0); }
        let (b, c) = self.shape();
        (self.from + t * (self.speed + t * (b + t * c)), self.speed + t * (2.0 * b + 3.0 * t * c))
    }

    /// Sends it to another place. `push` makes it start at once and only slow down (1), or first gather speed (0). What moves already does not wait for `delay`.
    pub fn go(&mut self, to: f32, time: f32, delay: f32, push: f32) {
        let now = now();
        let (from, speed) = self.at(now);
        let own = push * 3.0 * (to - from) / time;
        let speed = if speed.abs() > own.abs() || speed * (to - from) < 0.0 { speed.clamp(-3.0 * (to - from).abs().max(20.0) / time, 3.0 * (to - from).abs().max(20.0) / time) } else { own };
        *self = Glide { from, speed, to, start: now + if speed == 0.0 { delay as f64 } else { 0.0 }, time };
    }

    /// The same way in other units; it ends exactly at `to`.
    pub fn map(&self, place: impl Fn(f32) -> f32, to: f32, scale: f32) -> Glide { Glide { from: place(self.from), speed: self.speed * scale, to, ..*self } }

    pub fn curve(&self, composition: &IDCompositionDesktopDevice) -> Result<IDCompositionAnimation> {
        let (b, c) = self.shape();
        curve(composition, self.start, &[Piece { at: 0.0, value: self.from, speed: self.speed, b, c }], (self.time.max(1e-3), self.to))
    }

    /// The opacity of what lies under a picture that comes (to 1) or goes (to 0) on this way: it is there while the picture is not whole, and leaves or comes in the half of
    /// the way in which the picture still covers it.
    pub fn under(&self, composition: &IDCompositionDesktopDevice) -> Result<IDCompositionAnimation> {
        let (time, half) = (self.time.max(1e-3), self.time.max(1e-3) / 2.0);
        let flat = |at: f32, value: f32| Piece { at, value, ..Default::default() };
        let bend = |at: f32, value: f32, way: f32| Piece { at, value, speed: 0.0, b: 3.0 * way / (half * half), c: -2.0 * way / (half * half * half) };
        let whole = self.from > 0.99;
        let pieces = if self.to > 0.5 { if whole { vec![flat(0.0, 0.0)] } else { vec![flat(0.0, 1.0), bend(half, 1.0, -1.0)] } }
            else if whole { vec![bend(0.0, 0.0, 1.0), flat(half, 1.0)] } else { vec![flat(0.0, 1.0)] };
        curve(composition, self.start, &pieces, (time, 1.0 - self.to))
    }
}

/// A value that goes somewhere and, when `on`, swings there for ever: around its goal, or only above it (`up`), like breathing.
#[derive(Clone, Copy, Debug)]
pub struct Swing { way: Glide, begin: f64, on: bool, wide: f32, period: f32, up: bool }

impl Swing {
    pub fn still(value: f32, wide: f32, period: f32, up: bool) -> Swing { Swing { way: Glide::still(value), begin: 0.0, on: false, wide, period, up } }

    pub fn on(&self) -> bool { self.on }

    pub fn at(&self, now: f64) -> f32 {
        if !self.on || now < self.begin { return self.way.at(now).0; }
        let turn = std::f32::consts::TAU * ((now - self.begin) % self.period as f64) as f32 / self.period;
        self.way.to() + self.wide * if self.up { 1.0 - turn.cos() } else { turn.sin() }
    }

    pub fn go(&mut self, to: f32, time: f32, on: bool) {
        let now = now();
        if self.on && now >= self.begin { self.way = Glide::still(self.at(now)); }
        self.way.go(to, time, 0.0, 0.0);
        (self.begin, self.on) = (self.way.ends(), on);
    }

    pub fn curve(&self, composition: &IDCompositionDesktopDevice) -> Result<IDCompositionAnimation> {
        unsafe {
            let (b, c) = self.way.shape();
            let (way, end) = (self.way, self.way.time.max(1e-3) as f64);
            let animation = composition.CreateAnimation()?;
            animation.SetAbsoluteBeginTime((way.start * frequency()) as i64)?;
            animation.AddCubic(0.0, way.from, way.speed, b, c)?;
            if !self.on { animation.End(end, way.to)?; }
            else if self.up { animation.AddSinusoidal(end, way.to + self.wide, self.wide, 1.0 / self.period, -90.0)?; }
            else { animation.AddSinusoidal(end, way.to, self.wide, 1.0 / self.period, 0.0)?; }
            Ok(animation)
        }
    }
}

/// A piece of a curve: from `at` seconds on `value + speed·t + b·t² + c·t³`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Piece { pub at: f32, pub value: f32, pub speed: f32, pub b: f32, pub c: f32 }

/// A curve that begins at a moment of the clock and stands still after its `end`.
pub fn curve(composition: &IDCompositionDesktopDevice, start: f64, pieces: &[Piece], end: (f32, f32)) -> Result<IDCompositionAnimation> {
    unsafe {
        let animation = composition.CreateAnimation()?;
        animation.SetAbsoluteBeginTime((start * frequency()) as i64)?;
        for p in pieces { animation.AddCubic(p.at as f64, p.value, p.speed, p.b, p.c)?; }
        animation.End(end.0 as f64, end.1)?;
        Ok(animation)
    }
}

/// A smooth way through points `(seconds, value)` that never goes back where the points do not (Fritsch and Carlson).
pub fn through(points: &[(f32, f32)]) -> Vec<Piece> {
    let steps: Vec<(f32, f32)> = points.windows(2).map(|p| { let t = (p[1].0 - p[0].0).max(1e-3); (t, (p[1].1 - p[0].1) / t) }).collect();
    let speed = |i: usize| {
        if i == 0 || i == steps.len() { return steps[i.min(steps.len() - 1)].1; }
        let ((t0, s0), (t1, s1)) = (steps[i - 1], steps[i]);
        if s0 * s1 <= 0.0 { 0.0 } else { 3.0 * (t0 + t1) / ((2.0 * t1 + t0) / s0 + (t1 + 2.0 * t0) / s1) }
    };
    steps.iter().enumerate().map(|(i, (t, s))| {
        let (v0, v1) = (speed(i), speed(i + 1));
        Piece { at: points[i].0, value: points[i].1, speed: v0, b: (3.0 * s - 2.0 * v0 - v1) / t, c: (v0 + v1 - 2.0 * s) / (t * t) }
    }).collect()
}

/// The curve through `points` as it is at a moment and after it: what is over already is left out.
pub fn rest(pieces: &[Piece], from: f32) -> Vec<Piece> {
    let first = pieces.iter().rposition(|p| p.at <= from).unwrap_or(0);
    let mut left = pieces[first..].to_vec();
    if let Some(p) = left.first_mut() && p.at < from {
        let t = from - p.at;
        *p = Piece { at: from, value: p.value + t * (p.speed + t * (p.b + t * p.c)), speed: p.speed + t * (2.0 * p.b + 3.0 * t * p.c), b: p.b + 3.0 * t * p.c, c: p.c };
    }
    left
}

pub fn opacity(visual: &IDCompositionVisual2, value: f32) -> Result<()> { unsafe { visual.cast::<IDCompositionVisual3>()?.SetOpacity2(value) } }
pub fn fade(visual: &IDCompositionVisual2, by: &IDCompositionAnimation) -> Result<()> { unsafe { visual.cast::<IDCompositionVisual3>()?.SetOpacity(by) } }

/// From one value to another, right now.
pub fn ease(composition: &IDCompositionDesktopDevice, from: f32, to: f32, time: f32, push: f32) -> Result<IDCompositionAnimation> {
    let mut way = Glide::still(from);
    way.go(to, time, 0.0, push);
    way.curve(composition)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glide_arrives_and_stands() {
        let way = Glide { from: 10.0, speed: 0.0, to: 110.0, start: 5.0, time: 2.0 };
        assert_eq!([4.0, 5.0, 6.0, 7.0, 9.0].map(|t| way.at(t).0), [10.0, 10.0, 60.0, 110.0, 110.0]);
        assert!(way.at(6.99).1 < 3.0);
    }

    #[test]
    fn a_swing_begins_where_the_way_ends_and_stops_from_where_it_is() {
        let mut swing = Swing { way: Glide { from: 0.0, speed: 0.0, to: 10.0, start: 5.0, time: 2.0 }, begin: 7.0, on: true, wide: 2.0, period: 4.0, up: true };
        assert_eq!([5.0, 7.0, 9.0, 11.0].map(|t| swing.at(t).round()), [0.0, 10.0, 14.0, 10.0]);
        swing.up = false;
        assert_eq!([7.0, 8.0, 10.0].map(|t| swing.at(t).round()), [10.0, 12.0, 8.0]);
        swing.begin = now() - 1.0;
        swing.go(10.0, 1.0, false);
        assert!((swing.way.from - 12.0).abs() < 0.1);
    }

    #[test]
    fn a_new_goal_takes_over_the_speed() {
        let mut way = Glide::still(0.0);
        way.go(100.0, 10.0, 0.0, 1.0);
        let old = way;
        std::thread::sleep(std::time::Duration::from_millis(1)); // the clock may still show the same moment
        way.go(200.0, 10.0, 3.0, 0.0);
        let (at, speed) = old.at(way.start); // however long it took until here
        assert!((way.from - at).abs() < 0.01 && (way.speed - speed).abs() < 0.01 && speed > 0.0 && way.start <= now());
    }

    #[test]
    fn a_curve_goes_through_its_points_and_never_back() {
        let points = [(0.0, 0.0), (0.2, 30.0), (0.3, 80.0), (1.0, 80.0), (1.1, 90.0)];
        let pieces = through(&points);
        let at = |t: f32| { let p = rest(&pieces, t)[0]; p.value };
        for (t, x) in &points[..4] { assert!((at(*t) - x).abs() < 0.01); }
        assert!((0..110).all(|i| at(i as f32 / 100.0) <= at((i + 1) as f32 / 100.0) + 1e-3));
        assert!((at(0.6) - 80.0).abs() < 0.01);
    }
}
