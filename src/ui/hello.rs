//! The first thing that is seen: a greeting that writes itself by hand, before the first step.
use super::*;

/// One line without lifting the pen: where it begins, then three points for each curve. The small letters are 100 high, the middle of the word is at zero.
const RUSSIAN: [(f32, f32); 106] = [
    (-308.0, -8.0), (-295.0, -34.0), (-281.0, -50.0), (-271.0, -50.0), (-259.0, -50.0), (-268.0, -28.0), (-273.0, -10.0), (-278.0, 10.0), (-285.0, 30.0), (-291.0, 50.0),
    (-280.0, 10.0), (-255.0, -50.0), (-231.0, -50.0), (-211.0, -50.0), (-228.0, -10.0), (-236.0, 16.0), (-242.0, 38.0), (-241.0, 50.0), (-229.0, 50.0), (-211.0, 50.0),
    (-190.0, -2.0), (-173.0, -50.0), (-184.0, 0.0), (-210.0, 80.0), (-229.0, 142.0), (-210.0, 80.0), (-171.0, -50.0), (-139.0, -50.0), (-119.0, -50.0), (-136.0, -10.0),
    (-144.0, 16.0), (-150.0, 38.0), (-149.0, 50.0), (-137.0, 50.0), (-119.0, 50.0), (-96.0, -2.0), (-79.0, -50.0), (-88.0, -20.0), (-100.0, 10.0), (-104.0, 26.0),
    (-107.0, 42.0), (-103.0, 50.0), (-91.0, 50.0), (-69.0, 50.0), (-46.0, -2.0), (-29.0, -50.0), (-38.0, -20.0), (-50.0, 10.0), (-54.0, 26.0), (-57.0, 42.0),
    (-55.0, 50.0), (-43.0, 50.0), (-7.0, 50.0), (66.0, -66.0), (80.0, -126.0), (86.0, -156.0), (66.0, -162.0), (50.0, -130.0), (32.0, -90.0), (7.0, -24.0),
    (-1.0, 12.0), (-6.0, 38.0), (3.0, 50.0), (17.0, 50.0), (41.0, 50.0), (61.0, 24.0), (65.0, -4.0), (68.0, -30.0), (56.0, -46.0), (40.0, -36.0),
    (28.0, -26.0), (44.0, -8.0), (95.0, -16.0), (120.0, -20.0), (160.0, -18.0), (162.0, -38.0), (165.0, -58.0), (134.0, -56.0), (117.0, -24.0), (98.0, 16.0),
    (97.0, 50.0), (131.0, 50.0), (151.0, 50.0), (174.0, -2.0), (191.0, -50.0), (180.0, -10.0), (167.0, 20.0), (157.0, 50.0), (170.0, 10.0), (195.0, -50.0),
    (219.0, -50.0), (237.0, -50.0), (218.0, 0.0), (201.0, 50.0), (214.0, 10.0), (239.0, -50.0), (263.0, -50.0), (283.0, -50.0), (266.0, -10.0), (258.0, 16.0),
    (251.0, 40.0), (255.0, 50.0), (267.0, 50.0), (281.0, 50.0), (296.0, 34.0), (308.0, 16.0),
];
const ENGLISH: [(f32, f32); 70] = [
    (-199.0, 30.0), (-155.0, 10.0), (-93.0, -80.0), (-82.0, -132.0), (-76.0, -158.0), (-95.0, -160.0), (-110.0, -130.0), (-131.0, -80.0), (-156.0, -10.0), (-176.0, 50.0),
    (-160.0, 6.0), (-132.0, -50.0), (-108.0, -50.0), (-88.0, -50.0), (-106.0, -10.0), (-114.0, 16.0), (-121.0, 40.0), (-118.0, 50.0), (-106.0, 50.0), (-73.0, 46.0),
    (-37.0, 0.0), (-30.0, -30.0), (-25.0, -54.0), (-45.0, -54.0), (-60.0, -30.0), (-80.0, 6.0), (-86.0, 50.0), (-54.0, 50.0), (-18.0, 50.0), (45.0, -70.0),
    (58.0, -130.0), (64.0, -158.0), (45.0, -160.0), (30.0, -130.0), (9.0, -80.0), (-12.0, -20.0), (-20.0, 16.0), (-25.0, 40.0), (-20.0, 50.0), (-8.0, 50.0),
    (28.0, 50.0), (91.0, -70.0), (104.0, -130.0), (110.0, -158.0), (91.0, -160.0), (76.0, -130.0), (55.0, -80.0), (34.0, -20.0), (26.0, 16.0), (21.0, 40.0),
    (26.0, 50.0), (38.0, 50.0), (74.0, 50.0), (106.0, -10.0), (135.0, -43.0), (112.0, -58.0), (82.0, -30.0), (74.0, 6.0), (67.0, 38.0), (82.0, 50.0),
    (98.0, 50.0), (130.0, 50.0), (154.0, 16.0), (156.0, -12.0), (158.0, -38.0), (148.0, -50.0), (135.0, -43.0), (136.0, -22.0), (165.0, -18.0), (199.0, -36.0),
];

const WAIT: f32 = 0.5; // seconds: only the sky
const WRITE: f32 = 2.8;
const REST: f32 = 1.0;
const LEAVE: f32 = 0.7;
pub const END: f32 = WAIT + WRITE + REST + LEAVE;
/// Where the greeting goes on when it is clicked: it leaves at once.
pub const LAST: f32 = WAIT + WRITE + REST;

fn soft(part: f32) -> f32 { let t = part.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// The line in short pieces, up to `part` of its length.
fn written(curves: &[(f32, f32)], part: f32) -> Vec<(f32, f32)> {
    let mut points = vec![curves[0]];
    let mut from = curves[0];
    for c in curves[1..].chunks_exact(3) {
        for i in 1..=20 {
            let (t, u) = (i as f32 / 20.0, 1.0 - i as f32 / 20.0);
            let at = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            points.push((at(from.0, c[0].0, c[1].0, c[2].0), at(from.1, c[0].1, c[1].1, c[2].1)));
        }
        from = c[2];
    }
    let long = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
    let mut left = points.windows(2).map(|w| long(w[0], w[1])).sum::<f32>() * part;
    let mut done = vec![points[0]];
    for w in points.windows(2) {
        let piece = long(w[0], w[1]);
        if piece >= left { let t = if piece > 0.0 { left / piece } else { 0.0 }; done.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t)); break; }
        left -= piece;
        done.push(w[1]);
    }
    done
}

pub fn draw(ui: &Ui, time: f32) {
    let (d, s) = (ui.d, ui.s);
    ui.hit(rect(0.0, TOP, s.width, s.height - TOP), Action::SkipHello);
    if time <= WAIT { return; }
    let part = soft((time - WAIT) / WRITE);
    let gone = soft((time - LAST) / LEAVE);
    let curves: &[(f32, f32)] = if crate::words::english() { &ENGLISH } else { &RUSSIAN };
    let zoom = (s.width * 0.62 / 640.0).min(1.1);
    let middle = (s.width / 2.0, s.height / 2.0 - 14.0 * gone);
    let line: Vec<(f32, f32)> = written(curves, part).into_iter().map(|p| (middle.0 + p.0 * zoom, middle.1 + p.1 * zoom)).collect();
    // light around the line, then the line itself
    for n in 0..14 { d.stroke(&line, (50.0 - 3.0 * n as f32) * zoom, ui.accent().fade((0.004 + 0.0022 * n as f32) * (1.0 - gone))); }
    d.stroke(&line, 8.0 * zoom, ui.text().fade(1.0 - gone));
    // a star writes it
    if let Some(tip) = line.last() && part < 1.0 {
        let light = soft((1.0 - part) / 0.06);
        for n in 0..12 { d.circle(*tip, (30.0 - 2.0 * n as f32) * zoom, ui.accent().fade(0.012 * (n + 1) as f32 * light)); }
        d.circle(*tip, 6.0 * zoom, ui.accent().fade(light));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_is_written_from_its_beginning_to_its_end() {
        for word in [&RUSSIAN[..], &ENGLISH[..]] {
            assert_eq!(word.len() % 3, 1);
            let (none, half, all) = (written(word, 0.0), written(word, 0.5), written(word, 1.0));
            assert_eq!(none.last(), Some(&word[0]));
            assert!(half.len() < all.len());
            let (end, last) = (word[word.len() - 1], all[all.len() - 1]);
            assert!((end.0 - last.0).abs() < 0.5 && (end.1 - last.1).abs() < 0.5);
        }
    }
}
