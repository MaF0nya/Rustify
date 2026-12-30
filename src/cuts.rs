//! The parts of a song that the user does not want to hear, and the marks that help to choose them. All times are milliseconds.
use crate::model::Line;

pub type Cut = (u32, u32);
pub const SHORTEST: u32 = 500;
const EARLY: u32 = 30; // it takes a moment until the jump is heard

/// The cut that is being chosen: `old` is its place among the saved ones, `end` tells which of its two ends the arrows move, `view` the part of the
/// song that the picture shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cutter {
    pub from: u32, pub to: u32, pub old: Option<usize>, pub end: bool, pub open: bool,
    /// What is seen now, and what it glides to; the ends as they are drawn, and how much the last end is the chosen one.
    pub view: (f32, f32), pub goal: (f32, f32), pub shown: (f32, f32), pub lit: f32,
}

const CLOSEST: f32 = 700.0; // milliseconds in the picture when it is as near as it goes: every one of them is a pixel

fn wide(view: (f32, f32)) -> f32 { (view.1 - view.0).max(1.0) }

impl Cutter {
    pub fn open(from: u32, to: u32, old: Option<usize>, length: u32) -> Cutter { Cutter { from, to, old, end: true, open: true, view: (0.0, length as f32), goal: (0.0, length as f32), shown: (from as f32, to as f32), lit: 1.0 } }
    /// Another cut in the same picture.
    pub fn other(&self, from: u32, to: u32, old: Option<usize>) -> Cutter { Cutter { from, to, old, end: true, ..self.clone() } }
    pub fn wide(&self) -> f32 { wide(self.view) }
    /// The moment at a part (0 to 1) of the picture, and where a moment is; outside of the picture it is below 0 or above 1.
    pub fn at(&self, part: f32) -> u32 { (self.view.0 + part.clamp(0.0, 1.0) * self.wide()).round() as u32 }
    pub fn part(&self, ms: f32) -> f32 { (ms - self.view.0) / self.wide() }
    /// How far an arrow moves an end: the nearer the picture, the finer.
    pub fn step(&self) -> i32 { match wide(self.goal).round() as u32 { 0..=3000 => 1, 3001..=30_000 => 10, _ => 100 } }
    /// Goes to a picture of `wide` milliseconds in which `ms` stands at `part`.
    fn show(&mut self, ms: u32, part: f32, wide: f32, length: u32) {
        let wide = wide.clamp(CLOSEST.min(length as f32), length as f32).round();
        let from = (ms as f32 - part * wide).clamp(0.0, length as f32 - wide).round();
        self.goal = (from, from + wide);
    }
    /// Nearer (`steps` above 0) or farther; what is at `part` of the picture stays there.
    pub fn zoom(&mut self, steps: f32, part: f32, length: u32) { let wide = wide(self.goal) * 0.65f32.powf(steps); self.show(self.at(part), part, wide, length); }
    /// Moves the picture, so that `ms` is in its middle.
    pub fn look(&mut self, ms: u32, length: u32) { let wide = wide(self.goal); self.show(ms, 0.5, wide, length); }
    /// Goes near to one of the ends.
    pub fn near(&mut self, end: bool, length: u32) {
        self.end = end;
        let wide = wide(self.goal).min(4000.0);
        self.show(if end { self.to } else { self.from }, 0.5, wide, length);
    }
    /// The end that was moved has to stay in the picture.
    pub fn follow(&mut self, length: u32) { let ms = if self.end { self.to } else { self.from }; if !(self.goal.0..=self.goal.1).contains(&(ms as f32)) { self.look(ms, length); } }

    pub fn still(&self) -> bool { self.view == self.goal && self.shown == (self.from as f32, self.to as f32) && self.lit == self.end as u8 as f32 }
    /// The next picture of its movement, `time` seconds later.
    pub fn glide(&mut self, time: f32) {
        let (now, then) = (self.wide(), wide(self.goal));
        let part = |pace: f32| 1.0 - (-time / pace).exp();
        // every moment brings it nearer by the same factor, and the place under the mouse stays where it is
        let by = if (then / now - 1.0).abs() > 1e-3 { (now * (then / now).powf(part(0.11)) - now) / (then - now) } else { part(0.11) };
        let go = |at: &mut f32, to: f32, by: f32, near: f32| *at = if (to - *at).abs() <= near { to } else { *at + (to - *at) * by };
        let close = [(self.view.0, self.goal.0), (self.view.1, self.goal.1)].iter().all(|(a, b)| (a - b).abs() <= then / 4000.0);
        if close { self.view = self.goal; } else { go(&mut self.view.0, self.goal.0, by, 0.0); go(&mut self.view.1, self.goal.1, by, 0.0); }
        go(&mut self.shown.0, self.from as f32, part(0.06), then / 4000.0);
        go(&mut self.shown.1, self.to as f32, part(0.06), then / 4000.0);
        go(&mut self.lit, self.end as u8 as f32, part(0.06), 0.01);
    }
}

/// The cut that begins now. Whoever jumps into the middle of one wants to hear it, so it has to be entered from before; `None`: the song has just begun.
pub fn entered(cuts: &[Cut], before: Option<u32>, at: u32) -> Option<Cut> {
    cuts.iter().copied().find(|c| at + EARLY >= c.0 && at < c.1 && before.map_or(c.0 == 0, |b| b < c.0))
}

/// Milliseconds until the next cut begins.
pub fn wait(cuts: &[Cut], at: u32) -> Option<u32> { cuts.iter().filter_map(|c| c.0.checked_sub(at + EARLY)).min() }

/// Adds a cut; the ones that touch become one.
pub fn add(cuts: &mut Vec<Cut>, cut: Cut) {
    cuts.push(cut);
    cuts.sort();
    let mut all: Vec<Cut> = Vec::new();
    for cut in cuts.drain(..) { match all.last_mut() { Some(last) if cut.0 <= last.1 => last.1 = last.1.max(cut.1), _ => all.push(cut) } }
    *cuts = all;
}

/// The nearest mark, if it is not farther than `reach`; the ends of the song are marks too.
pub fn snap(marks: &[u32], length: u32, ms: u32, reach: u32) -> u32 {
    marks.iter().copied().chain([0, length]).min_by_key(|m| m.abs_diff(ms)).filter(|m| m.abs_diff(ms) <= reach).unwrap_or(ms)
}

/// The part of the song around a moment; ten seconds while no parts are known.
pub fn part(marks: &[u32], length: u32, ms: u32) -> Cut {
    if marks.is_empty() { return (ms.saturating_sub(5000), (ms + 5000).min(length)); }
    (marks.iter().copied().filter(|m| *m <= ms).max().unwrap_or(0), marks.iter().copied().filter(|m| *m > ms).min().unwrap_or(length))
}

/// "1:02,4"
pub fn time(ms: u32) -> String { let tenths = (ms + 50) / 100; trf!("{}:{:02},{}", "{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10) }

/// "1:02,437"
pub fn exact(ms: u32) -> String { trf!("{}:{:02},{:03}", "{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000) }

/// Guesses the parts by the lyrics until the song was heard once: pauses, and lines that come again (the chorus).
pub fn by_lyrics(lines: &[Line]) -> Vec<u32> {
    let texts: Vec<String> = lines.iter().map(|l| l.text().trim().to_lowercase()).collect();
    let again: Vec<bool> = texts.iter().map(|t| !t.is_empty() && texts.iter().filter(|o| *o == t).count() > 1).collect();
    let mut marks: Vec<u32> = Vec::new();
    for i in 1..lines.len() {
        let new = lines[i].words.is_empty() != lines[i - 1].words.is_empty() || again[i] != again[i - 1];
        if new && lines[i].from >= marks.last().unwrap_or(&0) + 8000 { marks.push(lines[i].from); }
    }
    marks
}

/// The same by the sound alone, from the fine curve of its loudness: the 15 seconds that are loud and whose rhythm comes back elsewhere.
pub fn by_sound(wave: &[u8]) -> Option<(u32, u32)> {
    const SECOND: usize = (1000 / crate::listen::FINE) as usize;
    const LONG: usize = 15;
    // the silence after the end is no part of the song
    let full = wave.len();
    let wave = &wave[..wave.iter().rposition(|l| *l > 1).map_or(0, |last| last + 1)];
    let n = wave.len() / SECOND;
    // not while the song is heard for the first time, and nothing that is as long as a film has one such place
    if n < 3 * LONG || n > 15 * 60 || wave.len() * 100 < full * 85 || wave.iter().filter(|l| **l <= 1).count() * 100 > wave.len() * 15 { return None; } // not all of it is known, or nothing was heard
    // of every second: how strongly each beat is in it, how loud it is, how much that moves, and how quiet it gets
    let mut seen: Vec<[f32; 35]> = wave.chunks_exact(SECOND).map(|second| {
        let mut rise = [0f32; SECOND];
        for i in 1..SECOND { rise[i] = second[i].saturating_sub(second[i - 1]) as f32; }
        let mean = rise.iter().sum::<f32>() / SECOND as f32;
        let mut about = [0f32; 35];
        for (beat, strength) in about[..32].iter_mut().enumerate() {
            let turn = std::f32::consts::TAU * (beat + 1) as f32 / SECOND as f32;
            let (x, y) = rise.iter().enumerate().fold((0.0, 0.0), |(x, y), (i, v)| { let (sin, cos) = (turn * i as f32).sin_cos(); (x + (v - mean) * cos, y + (v - mean) * sin) });
            *strength = f32::hypot(x, y);
        }
        let size = about[..32].iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-9;
        for v in &mut about[..32] { *v /= size; }
        let level = second.iter().map(|l| *l as f32).sum::<f32>() / SECOND as f32;
        let mut sorted: [u8; SECOND] = second.try_into().unwrap_or([0; SECOND]);
        sorted.sort_unstable();
        (about[32], about[33], about[34]) = (level / 64.0, (second.iter().map(|l| (*l as f32 - level).powi(2)).sum::<f32>() / SECOND as f32).sqrt() / 32.0, sorted[SECOND / 10] as f32 / 64.0);
        about
    }).collect();
    let levels: Vec<f32> = seen.iter().map(|s| s[32]).collect();
    for column in 0..35 {
        let even = evened(&seen.iter().map(|s| s[column]).collect::<Vec<_>>());
        for (s, v) in seen.iter_mut().zip(even) { s[column] = v; }
    }
    for s in &mut seen { let size = s.iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-9; for v in s { *v /= size; } }
    let places = n - LONG + 1;
    // how alike the most similar stretch elsewhere is, walking along every distance that is far enough
    let mut again = vec![-1f32; places];
    for apart in 20..places {
        let alike: Vec<f32> = (0..n - apart).map(|i| seen[i].iter().zip(&seen[i + apart]).map(|(a, b)| a * b).sum()).collect();
        for (i, part) in alike.windows(LONG).enumerate() {
            let mean = part.iter().sum::<f32>() / LONG as f32;
            again[i] = again[i].max(mean);
            again[i + apart] = again[i + apart].max(mean);
        }
    }
    let loud = evened(&levels.windows(LONG).map(|w| w.iter().sum::<f32>() / LONG as f32).collect::<Vec<_>>());
    let again = evened(&again);
    // the beginning and the end of a song are seldom what it is known by
    let score = |i: usize| loud[i] + again[i] - if i < 8 || i + LONG + 8 > n { 1.0 } else { 0.0 };
    let at = (0..places).max_by(|a, b| score(*a).total_cmp(&score(*b)))?;
    Some((at as u32 * 1000, (at + LONG) as u32 * 1000))
}

/// Numbers around 0 that are spread alike.
fn evened(values: &[f32]) -> Vec<f32> {
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    let spread = (values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / values.len() as f32).sqrt() + 1e-6;
    values.iter().map(|v| (v - mean) / spread).collect()
}

/// The stretch of a song that one knows it by: lines that are sung again, of these the loudest. Without such lines it is found by the sound.
pub fn chorus(lines: &[Line], loud: &[u8], wave: &[u8]) -> Option<(u32, u32)> {
    // "DYNASTYYY!" is sung again as "dynasty": letters that are drawn out count once
    let plain = |l: &Line| { let mut text: Vec<char> = l.text().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect(); text.dedup(); text };
    let texts: Vec<Vec<char>> = lines.iter().map(plain).collect();
    // in how many places of the song a line is sung: again and again in a row is one place
    let times: Vec<usize> = texts.iter().map(|t| if t.is_empty() { 0 } else { (0..texts.len()).filter(|n| texts[*n] == *t && (*n == 0 || texts[n - 1] != *t)).count() }).collect();
    // while much of the song was not heard yet, loudness says nothing: the mark would jump as it is heard
    let heard = loud.iter().filter(|l| **l == 0).count() * 10 <= loud.len();
    let loud_known: &[u8] = if heard { loud } else { &[] };
    let volume = |from: u32, to: u32| { let part = loud_known.get((from / 1000) as usize..(to.div_ceil(1000) as usize).min(loud_known.len())).unwrap_or(&[]); if part.is_empty() { 1.0 } else { part.iter().map(|l| *l as f32).sum::<f32>() / part.len() as f32 } };
    let mut best: Option<(f32, u32, u32)> = None;
    let mut i = 0;
    while i < lines.len() {
        if times[i] < 2 { i += 1; continue; }
        let (first, from, mut to, mut sung) = (i, lines[i].from, lines[i].to, 0);
        while i < lines.len() && times[i] > 1 && lines[i].from <= to + 4000 && lines[i].from < from + 30_000 {
            if !texts[first..i].contains(&texts[i]) { sung += times[i]; } // each line of the stretch once
            (to, i) = (lines[i].to, i + 1);
        }
        let score = sung as f32 * volume(from, to).powi(2);
        to = to.min(from + 30_000);
        if to >= from + 4000 && best.is_none_or(|b| score > b.0 * 1.05) { best = Some((score, from, to)); }
    }
    if let Some((_, from, to)) = best { return Some((from, to)); }
    if let Some(found) = by_sound(wave) { return Some(found); }
    // only the rough loudness is known: the loudest seconds, if they stand out
    const LONG: usize = 15;
    if loud.len() < 3 * LONG || loud.contains(&0) { return None; } // not all of it is known
    let sum = |part: &[u8]| part.iter().map(|l| *l as u32).sum::<u32>();
    let at = (0..=loud.len() - LONG).rev().max_by_key(|at| sum(&loud[*at..at + LONG]))?;
    (sum(&loud[at..at + LONG]) * loud.len() as u32 * 10 > sum(loud) * LONG as u32 * 12).then_some((at as u32 * 1000, (at + LONG) as u32 * 1000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chorus_is_what_is_sung_again_and_loud() {
        let line = |from: u32, text: &str| Line { from: from * 1000, to: (from + 3) * 1000, words: if text.is_empty() { vec![] } else { vec![(from * 1000, text.into())] } };
        let lines = [line(10, "quiet again"), line(13, "something once"), line(20, "Dynasty"), line(23, "we are here"), line(26, "once more only"), line(40, "quiet again"), line(50, "DYNASTYYY"), line(53, "We are here!")];
        let mut loud = vec![100u8; 80];
        for s in [20, 21, 22, 23, 24, 25, 50, 51, 52, 53, 54, 55] { loud[s] = 220; }
        assert_eq!(chorus(&lines, &loud, &[]), Some((20_000, 26_000)));
        // the name sung over and over at the end is not the chorus: more lines that come back elsewhere are
        let outro = [line(10, "trash bag"), line(13, "throw them away"), line(16, "flies are buzzing"), line(40, "verse"), line(60, "trash bag"), line(63, "throw them away"), line(66, "flies are buzzing"), line(90, "trash bag"), line(93, "trash bag"), line(96, "trash bag"), line(99, "trash bag")];
        assert_eq!(chorus(&outro, &[], &[]), Some((10_000, 19_000)));
        // without words: the loudest stretch, but only if it stands out
        let mut loud = vec![100u8; 120];
        loud[60..75].fill(200);
        assert_eq!(chorus(&[], &loud, &[]), Some((60_000, 75_000)));
        assert_eq!(chorus(&[], &[150; 120], &[]), None);
        assert_eq!(chorus(&lines[..2], &[], &[]), None);
        // by the sound: a part with a fast beat that comes twice, louder than the rest
        let second = |level: u8, beat: usize| -> Vec<u8> { (0..200).map(|i| level + if i % beat < 3 { 40 } else { 0 }).collect() };
        let song: Vec<u8> = (0..120).flat_map(|s| if (30..45).contains(&s) || (80..95).contains(&s) { second(180, 25) } else { second(90, 90 + s % 7) }).collect();
        let (from, to) = by_sound(&song).unwrap();
        assert!(to - from == 15_000 && [30_000u32, 80_000].iter().any(|at| from.abs_diff(*at) <= 3000), "{from}");
        assert_eq!((by_sound(&[0; 24_000]), by_sound(&[1; 24_000])), (None, None));
        assert_eq!(by_sound(&[&song[..song.len() / 2], &vec![0; song.len() / 2]].concat()), None);
    }

    #[test]
    fn the_picture_goes_near_to_a_millisecond() {
        let arrive = |c: &mut Cutter| { for _ in 0..400 { c.glide(0.01); } assert!(c.still()); };
        let mut c = Cutter::open(10_000, 27_500, None, 200_000);
        assert_eq!((c.at(0.5), c.part(50_000.0), c.step()), (100_000, 0.25, 100));
        c.zoom(4.0, 0.25, 200_000);
        // on its way it only comes nearer, and what is under the mouse does not move
        for _ in 0..30 { let old = c.wide(); c.glide(0.01); assert!(c.wide() < old && c.at(0.25).abs_diff(50_000) < 3); }
        arrive(&mut c);
        assert!(c.at(0.25).abs_diff(50_000) < 2 && c.wide() < 64_000.0);
        c.zoom(100.0, 0.25, 200_000);
        arrive(&mut c);
        assert_eq!((c.wide(), c.step()), (700.0, 1));
        c.near(false, 200_000);
        arrive(&mut c);
        assert_eq!((c.at(0.5), c.lit), (10_000, 0.0));
        c.zoom(-100.0, 0.5, 200_000);
        arrive(&mut c);
        assert_eq!(c.view, (0.0, 200_000.0));
        c.near(true, 28_000);
        assert_eq!(c.goal, (24_000.0, 28_000.0)); // never beyond the song
        c.from = 1000; c.end = false; c.follow(28_000);
        assert_eq!((c.goal, exact(62_437).as_str()), ((0.0, 4000.0), "1:02,437"));
    }

    #[test]
    fn a_cut_is_entered_only_from_before() {
        let cuts = [(0, 5000), (60_000, 80_000)];
        assert_eq!(entered(&cuts, None, 0), Some((0, 5000)));
        assert_eq!(entered(&cuts, Some(1000), 1100), None); // somebody has gone there
        assert_eq!(entered(&cuts, Some(59_900), 59_975), Some((60_000, 80_000)));
        assert_eq!(entered(&cuts, Some(59_900), 59_960), None);
        assert_eq!(entered(&cuts, Some(70_000), 70_100), None);
        assert_eq!(entered(&cuts, None, 70_000), None); // the song goes on where it was left
        assert_eq!((wait(&cuts, 59_000), wait(&cuts, 70_000)), (Some(970), None));
    }

    #[test]
    fn touching_cuts_become_one() {
        let mut cuts = vec![(10, 20), (40, 50)];
        add(&mut cuts, (60, 70));
        add(&mut cuts, (15, 40));
        assert_eq!(cuts, [(10, 50), (60, 70)]);
    }

    #[test]
    fn marks_attract_and_divide() {
        let marks = [10_000, 30_000];
        assert_eq!([9_500, 12_000, 300, 59_900].map(|ms| snap(&marks, 60_000, ms, 1000)), [10_000, 12_000, 0, 60_000]);
        assert_eq!([part(&marks, 60_000, 500), part(&marks, 60_000, 10_000), part(&marks, 60_000, 45_000)], [(0, 10_000), (10_000, 30_000), (30_000, 60_000)]);
        assert_eq!(part(&[], 60_000, 3000), (0, 8000));
        assert_eq!([time(62_449), time(59_960)], ["1:02,4", "1:00,0"]);
    }

    #[test]
    fn the_chorus_and_pauses_divide_the_lyrics() {
        let line = |from: u32, text: &str| Line { from, to: from + 1000, words: if text.is_empty() { vec![] } else { vec![(from, text.into())] } };
        let song = [line(0, ""), line(9000, "a"), line(12_000, "b"), line(20_000, "La la"), line(23_000, "la la"), line(30_000, "c"), line(33_000, ""), line(41_000, "La la")];
        assert_eq!(by_lyrics(&song), [9000, 20_000, 30_000, 41_000]);
    }
}
