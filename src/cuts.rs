//! The parts of a song that the user does not want to hear, and the marks that help to choose them. All times are milliseconds.
use crate::model::Line;

pub type Cut = (u32, u32);
pub const SHORTEST: u32 = 500;
const EARLY: u32 = 30; // it takes a moment until the jump is heard

/// The cut that is being chosen: `old` is its place among the saved ones, `end` tells which of its two ends the arrows move.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cutter { pub from: u32, pub to: u32, pub old: Option<usize>, pub end: bool, pub open: bool }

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
pub fn time(ms: u32) -> String { let tenths = (ms + 50) / 100; format!("{}:{:02},{}", tenths / 600, tenths / 10 % 60, tenths % 10) }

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

#[cfg(test)]
mod tests {
    use super::*;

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
