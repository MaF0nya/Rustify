//! The words of the songs, from the open collection LRCLIB.
use crate::model::{Line, Lyrics, Track};
use crate::web_api::encode;
use serde_json::Value;

/// "[01:02.50][02:00.00]words": the lines with their times in milliseconds, in the order of the times.
pub fn parse_lrc(text: &str) -> Vec<(u32, String)> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let (mut rest, mut times) = (line.trim(), Vec::new());
        while let Some((time, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(ms) = time.split_once(':').and_then(|(m, s)| Some(m.parse::<u32>().ok()? * 60_000 + (s.parse::<f32>().ok()? * 1000.0).round() as u32)) else { break };
            times.push(ms);
            rest = after.trim_start();
        }
        lines.extend(times.into_iter().map(|ms| (ms, rest.trim().to_string())));
    }
    lines.sort_by_key(|l| l.0);
    lines
}


const PAUSE: u32 = 4000; // milliseconds without words that are shown as a pause

/// Lines that only have a beginning.
fn timed(lines: Vec<(u32, String)>) -> Vec<Line> {
    let ends: Vec<u32> = lines.iter().skip(1).map(|l| l.0).chain(lines.last().map(|l| l.0 + 5000)).collect();
    lines.into_iter().zip(ends).map(|((from, words), to)| Line { from, to, words: if words.is_empty() || words == "♪" { vec![] } else { vec![(from, words)] } }).collect()
}

/// Puts a line without words where nobody sings for long, and makes one of several.
fn with_pauses(lines: Vec<Line>) -> Vec<Line> {
    let mut all: Vec<Line> = Vec::new();
    for line in lines {
        let end = all.last().map_or(0, |l| l.to);
        if line.from >= end + PAUSE { all.push(Line { from: end, to: line.from, words: vec![] }); }
        match all.last_mut() { Some(last) if last.words.is_empty() && line.words.is_empty() => last.to = line.to, _ => all.push(line) }
    }
    all
}

/// A value in YAML: as it is, or in quotes.
fn scalar(text: &str) -> String {
    let text = text.trim();
    if let Some(inside) = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) { return inside.replace("''", "'"); }
    if text.starts_with('"') { return serde_json::from_str(text).unwrap_or_else(|_| text.trim_matches('"').into()); }
    text.into()
}

/// The lines and words of a "lyricsfile", the format of LRCLIB with a time for every word. It is always written in the same way, so a few rules do.
fn parse_words(file: &str) -> Vec<Line> {
    let (mut lines, mut inside, mut in_words) = (Vec::<Line>::new(), false, false);
    for row in file.lines() {
        if !row.starts_with([' ', '-']) { inside = row.starts_with("lines:"); continue; }
        if !inside { continue; }
        if row.starts_with("- ") { lines.push(Line::default()); in_words = false; }
        let Some(line) = lines.last_mut() else { continue };
        let Some((key, value)) = row.trim_start_matches([' ', '-']).split_once(':') else { continue };
        let number = || value.trim().parse().ok();
        match (key, in_words) {
            ("words", false) => { in_words = true; line.words.clear(); }
            ("text", _) => line.words.push((line.from, scalar(value))),
            ("start_ms", false) => if let Some(ms) = number() { line.from = ms; line.words.iter_mut().for_each(|w| w.0 = ms); },
            ("end_ms", false) => line.to = number().unwrap_or(0),
            ("start_ms", true) => if let (Some(ms), Some(word)) = (number(), line.words.last_mut()) { word.0 = ms; },
            _ => {}
        }
    }
    for line in &mut lines { line.words.retain(|w| !w.1.is_empty()); if line.text().trim() == "♪" { line.words.clear(); } line.to = line.to.max(line.from); }
    lines.sort_by_key(|l| l.from);
    lines
}

/// The best of the found texts: with a time for every word, then for every line, then without times; never of a version with another length.
fn choose(found: &[Value], seconds: f64) -> Lyrics {
    let away = |v: &Value| v["duration"].as_f64().map_or(f64::MAX, |d| (d - seconds).abs());
    let mut near: Vec<&Value> = found.iter().filter(|v| away(v) <= 3.0).collect();
    near.sort_by(|a, b| away(a).total_cmp(&away(b)));
    let lines: Vec<(f64, Vec<(u32, String)>)> = near.iter().filter_map(|v| Some((away(v), parse_lrc(v["syncedLyrics"].as_str()?)))).filter(|l| !l.1.is_empty()).collect();
    let words = near.iter().filter(|v| v["hasWordSync"] == true && away(v) <= 2.0).filter_map(|v| v["lyricsfile"].as_str()).map(parse_words);
    if let Some(lines) = words.into_iter().find(|l| l.iter().any(|l| l.words.len() > 1)) { return Lyrics::Timed(with_pauses(lines)); }
    if let Some(best) = agreed(&lines) { return Lyrics::Timed(with_pauses(timed(lines[best].1.clone()))); }
    near.iter().find_map(|v| v["plainLyrics"].as_str().filter(|t| !t.trim().is_empty())).map_or(Lyrics::Missing, |t| Lyrics::Plain(t.lines().map(str::to_string).collect()))
}

/// Of several versions of the times the one that most others confirm: a version that somebody has made for another cut of the song stands alone.
fn agreed(all: &[(f64, Vec<(u32, String)>)]) -> Option<usize> {
    let first = all.first()?.0;
    let same = |a: &[(u32, String)], b: &[(u32, String)]| {
        let mut apart: Vec<u32> = a.iter().filter(|l| !l.1.is_empty()).filter_map(|l| b.iter().filter(|o| o.1 == l.1).map(|o| o.0.abs_diff(l.0)).min()).collect();
        apart.sort();
        apart.get(apart.len() / 2).is_some_and(|ms| *ms < 300)
    };
    let count = |n: usize| all.iter().filter(|o| same(&all[n].1, &o.1)).count();
    // only versions that are as near in length as the nearest one; of equals the first
    (0..all.len()).filter(|n| all[*n].0 <= first + 1.0).rev().max_by_key(|n| count(*n))
}

/// `Err` when there is no answer, then it is worth to try later.
pub fn find(agent: &ureq::Agent, track: &Track) -> Result<Lyrics, ()> {
    let get = |path: String| -> Result<Value, ()> {
        let mut answer = agent.get(format!("https://lrclib.net/api/{path}")).header("User-Agent", "Rustify").call().map_err(|_| ())?;
        match answer.status().as_u16() { 200 => serde_json::from_str(&answer.body_mut().read_to_string().map_err(|_| ())?).map_err(|_| ()), 404 => Ok(Value::Null), _ => Err(()) }
    };
    // a file without tags is often called "artist - title"
    let Some((artist, name)) = track.artists.first().map(|a| (a.name.as_str(), track.name.as_str())).or_else(|| track.name.split_once(" - ")) else { return Ok(Lyrics::Missing) };
    let seconds = track.ms as f64 / 1000.0;
    let mut found = vec![get(format!("get?artist_name={}&track_name={}&album_name={}&duration={}", encode(artist), encode(name), encode(&track.album.name), seconds.round()))?];
    if found[0]["hasWordSync"] != true && let Value::Array(similar) = get(format!("search?artist_name={}&track_name={}", encode(artist), encode(name)))? { found.extend(similar); }
    Ok(choose(&found, seconds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_two_times_on_one_line() { assert_eq!(parse_lrc("[ar:X]\n[01:02.50][02:00.00] la la"), [(62_500, "la la".into()), (120_000, "la la".into())]); }

    #[test]
    fn sorts_lines() { assert_eq!(parse_lrc("[00:05.00]b\n[00:01.250]a").iter().map(|l| l.1.as_str()).collect::<String>(), "ab"); }

    #[test]
    fn empty_line_is_a_pause() {
        let lines = timed(parse_lrc("[00:01.00]a\n[00:02.00]\n[00:03]c"));
        assert_eq!(lines[1], Line { from: 2000, to: 3000, words: vec![] });
    }

    #[test]
    fn long_silence_is_a_pause() {
        let line = |from, to, text: &str| Line { from, to, words: if text.is_empty() { vec![] } else { vec![(from, text.into())] } };
        let shown = |lines: Vec<Line>| with_pauses(lines).iter().map(|l| format!("{}-{}{} ", l.from, l.to, l.text())).collect::<String>();
        assert_eq!(shown(vec![line(9000, 10_000, "a"), line(13_000, 14_000, "b"), line(18_000, 19_000, "c")]), "0-9000 9000-10000a 13000-14000b 14000-18000 18000-19000c ");
        assert_eq!(shown(vec![line(1000, 2000, "a"), line(2000, 3000, ""), line(3000, 9000, ""), line(9000, 9500, "b")]), "1000-2000a 2000-9000 9000-9500b ");
    }

    #[test]
    fn words_have_their_times() {
        let file = "version: '1.0'\nmetadata:\n  title: x\nlines:\n- text: It's \"me\"\n  start_ms: 100\n  end_ms: 900\n  words:\n  - text: 'It''s '\n    start_ms: 100\n    end_ms: 200\n  - text: \"\\\"me\\\"\"\n    start_ms: 500\n- text: only a line\n  start_ms: 1000\n  end_ms: 2000\n- text: ♪\n  start_ms: 2000\n  end_ms: 3000\nplain: |\n  It's me\n";
        let lines = parse_words(file);
        assert_eq!(lines[0], Line { from: 100, to: 900, words: vec![(100, "It's ".into()), (500, "\"me\"".into())] });
        assert_eq!((lines[1].clone(), lines[2].words.len(), lines.len()), (Line { from: 1000, to: 2000, words: vec![(1000, "only a line".into())] }, 0, 3));
    }

    #[test]
    fn takes_the_times_that_others_confirm() {
        let v = |d: f64, late: u32| json!({ "duration": d, "syncedLyrics": format!("[00:0{}.00]a\n[00:1{}.00]b", 1 + late, late) });
        let begins = |found: &[Value]| if let Lyrics::Timed(lines) = choose(found, 129.0) { lines[0].from } else { 0 };
        assert_eq!(begins(&[v(129.0, 3), v(129.0, 1), v(129.4, 1)]), 2000);
        assert_eq!(begins(&[v(131.5, 1), v(131.5, 1), v(129.0, 2)]), 3000); // these belong to another cut
    }

    #[test]
    fn prefers_words_and_same_duration() {
        let v = |d: f64, s: Option<&str>, p: &str| json!({ "duration": d, "syncedLyrics": s, "plainLyrics": p });
        let line = |text: &str| Lyrics::Timed(vec![Line { from: 1000, to: 6000, words: vec![(1000, text.into())] }]);
        assert_eq!(choose(&[v(200.0, Some("[00:01.00]slow"), ""), v(129.0, None, "plain"), v(131.5, Some("[00:01.00]right"), "")], 129.0), line("right"));
        assert_eq!(choose(&[v(200.0, Some("[00:01.00]slow"), "")], 129.0), Lyrics::Missing);
        assert_eq!(choose(&[v(129.0, None, "a\nb")], 129.0), Lyrics::Plain(vec!["a".into(), "b".into()]));
        assert_eq!(choose(&[Value::Null], 1.0), Lyrics::Missing);
        let sung = json!({ "duration": 130.0, "hasWordSync": true, "lyricsfile": "lines:\n- text: a b\n  start_ms: 5\n  end_ms: 9\n  words:\n  - text: 'a '\n    start_ms: 5\n  - text: b\n    start_ms: 7\n" });
        assert!(matches!(choose(&[v(129.0, Some("[00:01.00]line"), ""), sung], 129.0), Lyrics::Timed(l) if l[0].words.len() == 2));
    }
}

#[cfg(test)]
mod net {
    /// Asks the real LRCLIB: cargo test -- --ignored lrclib
    #[test]
    #[ignore]
    fn lrclib_answers() {
        use crate::model::*;
        let track = |name: &str, artist: &str, ms| Track { name: name.into(), artists: vec![Named { name: artist.into(), uri: String::new() }], ms, ..Default::default() };
        let agent = crate::web_api::agent();
        assert!(matches!(super::find(&agent, &track("Numb", "Linkin Park", 187_000)), Ok(Lyrics::Timed(l)) if l.len() > 20));
        assert!(matches!(super::find(&agent, &track("Blinding Lights", "Teddy Swims", 215_000)), Ok(Lyrics::Timed(l)) if l.iter().filter(|l| l.words.len() > 1).count() > 20));
        assert_eq!(super::find(&agent, &track("no such song at all", "nobody 12345", 100_000)), Ok(Lyrics::Missing));
    }
}
