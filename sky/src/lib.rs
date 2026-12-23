//! The night sky that Rustify and the sky over Discord share. Everything is worked out from the clock
//! in monitor coordinates, the same way as in starry-sync.js, so that a star leaves one window and
//! comes into the other. Nothing is sent between the programs.

pub const PERIODS: [i64; 6] = [3000, 4000, 5000, 6000, 4500, 5500]; // the same numbers as in starry-sync.js
pub const TWINKLES: [[f64; 6]; 4] = [[1., 0., 0., 0., 1., 1.], [1., 1., 0., 0., 0., 1.], [0., 1., 1., 1., 0., 0.], [0., 0., 1., 1., 1., 0.]];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sky { pub twinkle: [f32; 4], pub stars: [[f32; 4]; 6] }

// the same "random" number as in starry-sync.js
pub fn random(key: [i64; 3]) -> f64 {
    let mut h = 2166136261u32;
    for k in key {
        h = (h ^ k as u32).wrapping_mul(16777619);
        h = (h ^ (h >> 13)).wrapping_mul(1540483477);
        h ^= h >> 15;
    }
    h as f64 / 4294967296.0
}

/// milliseconds since 1970, with fractions
pub fn now_ms() -> f64 {
    std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs_f64() * 1000.0
}

// the glow of a twinkling star: box-shadow 0 0 8px 2px, that is a disc blurred with a sigma of 4 pixels
fn glow(size: usize) -> Vec<f64> {
    let disc = size as f64 / 2.0 + 2.0;
    let steps = (disc * 8.0) as usize;
    (0..=64).map(|i| {
        let (at, mut light) = (i as f64 / 4.0, 0.0);
        for a in 0..steps { for b in 0..steps {
            let (x, y) = (a as f64 / 4.0 - disc, b as f64 / 4.0 - disc);
            if x * x + y * y <= disc * disc { light += (-((x - at).powi(2) + y * y) / 32.0).exp() / (32.0 * std::f64::consts::PI) * 0.0625; }
        } }
        light
    }).collect()
}

// the pictures of the fixed stars and of the glows, as large as the monitor
pub fn paint(width: usize, height: usize) -> (Vec<u8>, Vec<u8>) {
    let (mut still, mut glows) = (vec![0u8; width * height], vec![0u8; width * height * 4]);
    let shapes = [glow(1), glow(2)];
    for i in 0..(width * height).div_ceil(4000) as i64 {
        let r = |j| random([9, i, j]);
        let (left, top) = ((r(0) * width as f64) as usize, (r(1) * height as f64) as usize);
        let (size, opacity) = (if r(2) < 0.5 { 1 } else { 2 }, 0.5 + r(3) / 2.0);
        for y in top..(top + size).min(height) { for x in left..(left + size).min(width) {
            still[y * width + x] = (opacity * std::f64::consts::FRAC_PI_4 * 255.0).round() as u8; // a circle covers so much of its pixels
        } }
        if r(4) >= 0.2 { continue; }
        let (group, cx, cy) = ((r(5) * 4.0) as usize, left as f64 + size as f64 / 2.0, top as f64 + size as f64 / 2.0);
        for y in top.saturating_sub(16)..(top + 18).min(height) { for x in left.saturating_sub(16)..(left + 18).min(width) {
            let at = (x as f64 + 0.5 - cx).hypot(y as f64 + 0.5 - cy) * 4.0;
            if at >= 64.0 { continue; }
            let (shape, k) = (&shapes[size - 1], at as usize);
            let light = (shape[k] + (shape[k + 1] - shape[k]) * at.fract()) * opacity * 255.0;
            let spot = &mut glows[(y * width + x) * 4 + group];
            *spot = (*spot as f64 + light).round().min(255.0) as u8;
        } }
    }
    (still, glows)
}

/// Where the flight `n` of the shooting star `i` starts: 3 of 4 at the top edge of the monitor, the others
/// at its right edge. The way is the whole height of the monitor, down to the left, and the star fades over the last 15 %.
pub fn start(i: usize, n: i64, width: f64, height: f64) -> (f64, f64) {
    let (top, at) = (random([i as i64, n, 0]) < 0.75, random([i as i64, n, 1]));
    if top { (width * (1.0 - 0.9 * at), 0.0) } else { (width, height * 0.5 * at) }
}

/// Where the shooting stars are and how bright the glows are at this moment
pub fn sky_at(time: f64, width: f64, height: f64) -> Sky {
    let mut frame = Sky::default();
    let phase = time % 5000.0 / 1000.0;
    let step = phase as usize;
    for i in 0..4 { frame.twinkle[i] = (TWINKLES[i][step] + (TWINKLES[i][step + 1] - TWINKLES[i][step]) * phase.fract()) as f32; }
    for i in 0..6 {
        let flight = (time + i as f64 * 700.0) / PERIODS[i] as f64;
        let (n, part) = (flight as i64, flight.fract());
        let (x, y) = start(i, n, width, height);
        frame.stars[i] = [(x - height * part) as f32, (y + height * part) as f32, ((1.0 - part) / 0.15).min(1.0) as f32, 0.0];
    }
    frame
}
