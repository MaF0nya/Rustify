//! The words of the songs, from the open collection LRCLIB.
use crate::model::{Lyrics, Track};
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

pub fn line_at(lines: &[(u32, String)], ms: u32) -> Option<usize> { lines.iter().rposition(|l| l.0 <= ms) }

/// The best of the found texts: with times before one without, and never of a version with another length.
fn choose(found: &Value, seconds: f64) -> Lyrics {
    let fits = |v: &&Value| v["duration"].as_f64().is_some_and(|d| (d - seconds).abs() <= 3.0);
    let list: Vec<&Value> = match found { Value::Array(list) => list.iter().filter(fits).collect(), Value::Object(_) => vec![found], _ => vec![] };
    if let Some(lines) = list.iter().filter_map(|v| v["syncedLyrics"].as_str()).map(parse_lrc).find(|l| !l.is_empty()) { return Lyrics::Lines(lines); }
    list.iter().filter_map(|v| v["plainLyrics"].as_str()).find(|t| !t.trim().is_empty()).map_or(Lyrics::Missing, |t| Lyrics::Plain(t.lines().map(str::to_string).collect()))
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
    let exact = choose(&get(format!("get?artist_name={}&track_name={}&album_name={}&duration={}", encode(artist), encode(name), encode(&track.album.name), seconds.round()))?, seconds);
    if matches!(exact, Lyrics::Lines(_)) { return Ok(exact); }
    let similar = choose(&get(format!("search?artist_name={}&track_name={}", encode(artist), encode(name)))?, seconds);
    Ok(if similar == Lyrics::Missing { exact } else { similar })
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
    fn empty_line_is_kept() {
        let lines = parse_lrc("[00:01.00]a\n[00:02.00]\n[00:03]c");
        assert_eq!(lines[1], (2000, String::new()));
        assert_eq!([500, 1000, 2500, 9000].map(|ms| line_at(&lines, ms)), [None, Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn prefers_same_duration() {
        let v = |d: f64, s: Option<&str>, p: &str| json!({ "duration": d, "syncedLyrics": s, "plainLyrics": p });
        assert_eq!(choose(&json!([v(200.0, Some("[00:01.00]slow"), ""), v(129.0, None, "plain"), v(131.5, Some("[00:01.00]right"), "")]), 129.0), Lyrics::Lines(vec![(1000, "right".into())]));
        assert_eq!(choose(&json!([v(200.0, Some("[00:01.00]slow"), "")]), 129.0), Lyrics::Missing);
        assert_eq!(choose(&json!([v(129.0, None, "a\nb")]), 129.0), Lyrics::Plain(vec!["a".into(), "b".into()]));
        assert_eq!(choose(&Value::Null, 1.0), Lyrics::Missing);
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
        assert!(matches!(super::find(&agent, &track("Numb", "Linkin Park", 187_000)), Ok(Lyrics::Lines(l)) if l.len() > 20));
        assert_eq!(super::find(&agent, &track("no such song at all", "nobody 12345", 100_000)), Ok(Lyrics::Missing));
    }
}
