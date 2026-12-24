//! Orders of songs: the shuffle that does not repeat itself, copies in a playlist, songs that are moved, and the quick search.
use crate::model::*;
use std::collections::{HashMap, HashSet};

/// Numbers by chance (xorshift).
pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Dice { Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1) }
    pub fn roll(&mut self, sides: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as usize % sides.max(1) }
}

/// All songs of a list by chance: first `now`, what was heard lately (`past`, the latest at its end) comes last, and an artist does not follow himself.
pub fn shuffled(tracks: &[&Track], now: &str, past: &[String], dice: &mut Dice) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut rest: Vec<&Track> = tracks.iter().copied().filter(|t| t.uri != now && seen.insert(&t.uri)).collect();
    for n in (1..rest.len()).rev() { rest.swap(n, dice.roll(n + 1)); }
    // at most a half of the list waits, else a short one would always sound the same
    let late: HashMap<&str, usize> = past.iter().rev().take(rest.len() / 2).enumerate().map(|(n, uri)| (uri.as_str(), n)).collect();
    rest.sort_by_key(|t| late.get(t.uri.as_str()).map_or(0, |n| past.len() - n));
    let artist = |t: &Track| t.artists.first().map(|a| a.name.to_lowercase()).unwrap_or_default();
    let mut before: Vec<String> = tracks.iter().find(|t| t.uri == now).map(|t| artist(t)).into_iter().collect();
    let mut order: Vec<String> = tracks.iter().find(|t| t.uri == now).map(|t| t.uri.clone()).into_iter().collect();
    while !rest.is_empty() {
        let close = &before[before.len().saturating_sub(2)..];
        let n = rest.iter().take(40).position(|t| { let a = artist(t); a.is_empty() || !close.contains(&a) }).unwrap_or(0);
        let track = rest.remove(n);
        before.push(artist(track));
        order.push(track.uri.clone());
    }
    order
}

/// Puts songs that have come into the list meanwhile somewhere after the song `now` of an order.
pub fn mix_in(order: &mut Vec<String>, tracks: &[&Track], now: &str, dice: &mut Dice) {
    let mut known: HashSet<String> = order.iter().cloned().collect();
    for track in tracks {
        if !known.insert(track.uri.clone()) { continue; }
        let after = order.iter().position(|u| u == now).map_or(0, |n| n + 1);
        order.insert(after + dice.roll(order.len() - after + 1), track.uri.clone());
    }
}

/// Songs that are in the list more than once: the groups, in each the one that was added first at its beginning.
pub fn doubles(tracks: &[Track]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut known: HashMap<String, Vec<usize>> = HashMap::new(); // by name and artists: the groups that are called so
    for (n, track) in tracks.iter().enumerate().filter(|t| !t.1.uri.is_empty()) {
        let same = known.entry(format!("{}\n{}", track.name.trim().to_lowercase(), track.artist_names().to_lowercase())).or_default();
        // another length is another version
        match same.iter().find(|g| { let first = &tracks[groups[**g][0]]; first.uri == track.uri || first.ms.abs_diff(track.ms) < 2000 }) {
            Some(g) => groups[*g].push(n),
            None => { same.push(groups.len()); groups.push(vec![n]); }
        }
    }
    groups.retain(|g| g.len() > 1);
    for group in &mut groups { group.sort_by(|a, b| tracks[*a].added_at.cmp(&tracks[*b].added_at)); }
    groups
}

/// Words that name a version of a song, and words that only stand beside them.
const VERSION: [&str; 34] = ["slowed", "slowd", "slow", "sped", "speed", "speedup", "nightcore", "reverb", "version", "ver", "edit", "remix", "mix", "instrumental", "extended", "remaster", "remastered", "live", "acoustic", "boosted", "loop", "vip", "hardstyle", "jumpstyle", "hardtekk", "phonk", "demo", "cover", "bootleg", "mashup", "версия", "ремикс", "замедленная", "ускоренная"];
const BESIDE: [&str; 8] = ["super", "ultra", "mega", "over", "extra", "up", "down", "viral"];
const GUEST: [&str; 3] = ["feat", "ft", "with"];

/// The name of a song without its version, for comparing, and the version as it is written: "FUNK (Slowed)" is "funk" and "Slowed".
fn version(name: &str) -> (String, String) {
    let words = |text: &str| -> Vec<String> { text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect() };
    let names = |text: &str| words(text).iter().any(|w| VERSION.contains(&w.as_str()));
    let (mut rest, mut kinds) = (name.to_string(), Vec::new());
    let mut from = 0;
    while let Some(open) = rest[from..].find(['(', '[']).map(|n| n + from) {
        let Some(close) = rest[open..].find([')', ']']).map(|n| n + open) else { break };
        let inner = rest[open + 1..close].trim().to_string();
        let guest = words(&inner).first().is_some_and(|w| GUEST.contains(&w.as_str()));
        if !guest && !names(&inner) { from = close + 1; continue; }
        if !guest { kinds.push(inner); }
        rest.replace_range(open..=close, " ");
        from = open;
    }
    while let Some((at, dash)) = [" - ", " – ", " — ", " | "].iter().filter_map(|d| rest.rfind(d).map(|n| (n, d.len()))).max() {
        if !names(&rest[at + dash..]) { break; }
        kinds.insert(0, rest[at + dash..].trim().to_string());
        rest.truncate(at);
    }
    let mut core = words(&rest);
    let bare = core.iter().rposition(|w| !VERSION[..8].contains(&w.as_str()) && !BESIDE.contains(&w.as_str())).map_or(0, |n| n + 1); // "Funk Super Slowed"
    if bare > 0 && core[bare..].iter().any(|w| VERSION.contains(&w.as_str())) { kinds.insert(0, core.split_off(bare).join(" ")); }
    if core.is_empty() { return (name.trim().to_lowercase(), String::new()); }
    let kind = kinds.join(", ").to_lowercase();
    let first = kind.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    (core.join(" "), first + &kind.chars().skip(1).collect::<String>())
}

/// Which songs of a page are among the user's `own` already: by address, whether it is the same version (`None`) or which others there are ("" is the original).
pub fn owned<'a>(own: impl Iterator<Item = &'a Track>, page: impl Iterator<Item = &'a Track>) -> HashMap<String, Option<Vec<String>>> {
    let mut known: HashMap<String, Vec<(&Track, String)>> = HashMap::new();
    for track in own { let (core, kind) = version(&track.name); known.entry(core).or_default().push((track, kind)); }
    let by_same = |a: &Track, b: &Track| a.artists.iter().any(|x| b.artists.iter().any(|y| x.name.to_lowercase() == y.name.to_lowercase()));
    let plain = |kind: &str| kind.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    page.filter_map(|track| {
        let (core, kind) = version(&track.name);
        let mut kinds = Vec::new();
        for (other, theirs) in known.get(&core)?.iter().filter(|(t, _)| t.uri == track.uri || by_same(t, track)) {
            if other.uri == track.uri || plain(theirs) == plain(&kind) { return Some((track.uri.clone(), None)); }
            if !kinds.contains(theirs) { kinds.push(theirs.clone()); }
        }
        (!kinds.is_empty()).then(|| (track.uri.clone(), Some(kinds)))
    }).collect()
}

/// Songs that go to another place: `len` of them from `from` on, to before the one that is at `to` now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move { pub from: usize, pub len: usize, pub to: usize }
impl Move {
    pub fn make<T>(self, list: &mut Vec<T>) {
        let taken: Vec<T> = list.drain(self.from..self.from + self.len).collect();
        let to = if self.to > self.from { self.to - self.len } else { self.to };
        list.splice(to..to, taken);
    }
    pub fn back(self) -> Move { if self.to > self.from { Move { from: self.to - self.len, len: self.len, to: self.from } } else { Move { from: self.to, len: self.len, to: self.from + self.len } } }
}

/// The steps that bring the songs `chosen` (numbers that rise) together to before the song `to`.
pub fn moves(chosen: &[usize], to: usize) -> Vec<Move> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for n in chosen { match runs.last_mut() { Some((from, len)) if *from + *len == *n && *n != to => *len += 1, _ => runs.push((*n, 1)) } }
    let (mut above, mut below) = (0, 0);
    runs.into_iter().map(|(from, len)| if from < to { above += len; Move { from: from + len - above, len, to } } else { below += len; Move { from, len, to: to + below - len } })
        .filter(|m| m.to != m.from && m.to != m.from + m.len).collect()
}

/// How well a song or a playlist fits what was typed: the smaller the better.
fn fit(name: &str, more: &str, words: &str) -> Option<u32> {
    let (name, more) = (name.to_lowercase(), more.to_lowercase());
    let begins = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && w.starts_with(words));
    if name == words { return Some(0); }
    if name.starts_with(words) { return Some(1); }
    if begins(&name) || name.contains(&format!(" {words}")) { return Some(2); }
    if more.starts_with(words) || begins(&more) { return Some(3); }
    if name.contains(words) || more.contains(words) { return Some(4); }
    let all = format!("{name} {more}");
    words.split_whitespace().all(|w| all.contains(w)).then_some(5)
}

/// What the quick search finds in the lists that are known here: playlists and songs, each song once. `first` is the list that is preferred.
pub fn quick<'a>(lists: impl Iterator<Item = &'a List>, first: &str, words: &str, count: usize) -> Vec<Quick> {
    let words = words.trim().to_lowercase();
    if words.is_empty() { return vec![]; }
    let mut lists: Vec<&List> = lists.collect();
    lists.sort_by_key(|l| (l.uri != first, l.uri.clone()));
    let (mut found, mut seen): (Vec<(u32, Quick)>, HashSet<&str>) = (vec![], HashSet::new());
    for list in lists {
        if let Some(fit) = fit(list.title(), "", &words) { found.push((fit, Quick::List(Card { uri: list.uri.clone(), name: list.title().into(), cover: list.cover.clone(), ..Default::default() }))); }
        for track in &list.tracks {
            if let Some(fit) = fit(&track.name, &track.artist_names(), &words) && seen.insert(&track.uri) { found.push((fit, Quick::Song(list.uri.clone(), Box::new(track.clone())))); }
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).take(count).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(uri: &str, artist: &str) -> Track { Track { uri: uri.into(), name: format!("Song {uri}"), artists: vec![Named { name: artist.into(), uri: String::new() }], ms: 100_000, ..Default::default() } }

    #[test]
    fn a_shuffle_without_repeats() {
        let tracks: Vec<Track> = (0..60).map(|n| song(&n.to_string(), ["a", "b", "c", "d"][n % 4])).collect();
        let all: Vec<&Track> = tracks.iter().collect();
        let past: Vec<String> = (0..20).map(|n| n.to_string()).collect();
        for seed in 1..50 {
            let order = shuffled(&all, "30", &past, &mut Dice::new(seed));
            assert_eq!((order.len(), order[0].as_str(), order.iter().collect::<HashSet<_>>().len()), (60, "30", 60));
            assert!(order[1..25].iter().all(|u| !past.contains(u)), "what was heard lately comes last");
            let artists: Vec<usize> = order.iter().map(|u| u.parse::<usize>().unwrap() % 4).collect();
            assert!(artists[..30].windows(2).all(|w| w[0] != w[1]));
        }
        assert_ne!(shuffled(&all, "30", &past, &mut Dice::new(1)), shuffled(&all, "30", &past, &mut Dice::new(2)));
        assert_eq!(shuffled(&[], "x", &past, &mut Dice::new(1)), Vec::<String>::new());
    }

    #[test]
    fn new_songs_come_into_the_shuffle() {
        let tracks: Vec<Track> = (0..20).map(|n| song(&n.to_string(), "a")).collect();
        let mut order: Vec<String> = (0..10).rev().map(|n| n.to_string()).collect();
        mix_in(&mut order, &tracks.iter().collect::<Vec<_>>(), "5", &mut Dice::new(7));
        assert_eq!((order.len(), &order[..5]), (20, &["9", "8", "7", "6", "5"].map(String::from)[..]));
        assert_eq!(order.iter().collect::<HashSet<_>>().len(), 20);
    }

    #[test]
    fn copies_are_found() {
        let mut tracks = vec![song("1", "a"), song("2", "a"), song("1", "a"), song("3", "b"), song("4", "a")];
        (tracks[0].added_at, tracks[2].added_at) = ("2026-02".into(), "2026-01".into());
        (tracks[4].name, tracks[4].ms) = ("song 2 ".into(), 101_000);
        assert_eq!(doubles(&tracks), [vec![2, 0], vec![1, 4]]);
        tracks[4].ms = 150_000; // a longer version
        assert_eq!(doubles(&tracks), [vec![2, 0]]);
    }

    #[test]
    fn versions_are_recognised() {
        for (name, core, kind) in [("FUNK SIGILO - ULTRA SLOWED", "funk sigilo", "Ultra slowed"), ("CRYSTALS (Slowed)", "crystals", "Slowed"), ("Goth (Sped up + Reverb)", "goth", "Sped up + reverb"),
            ("MTG - RITMO ZELDA - Super Slowed", "mtg ritmo zelda", "Super slowed"), ("Funk Super Slowed", "funk", "Super slowed"), ("Never Let Go (Of Me) - Slowed", "never let go of me", "Slowed"),
            ("Song (feat. Mira) [Remix]", "song", "Remix"), ("Live Another Day", "live another day", ""), ("FALL PT.2", "fall pt 2", ""), ("Slowed", "slowed", ""), ("(Slowed)", "(slowed)", ""), ("♥ - ♥", "♥ - ♥", ""), ("Ёж (замедленная версия)", "ёж", "Замедленная версия"), ("a (b", "a b", "")] {
            assert_eq!(version(name), (core.to_string(), kind.to_string()), "{name}");
        }
    }

    #[test]
    fn songs_that_are_there_already_are_found() {
        let named = |uri: &str, name: &str, artist: &str| Track { name: name.into(), ..song(uri, artist) };
        let own = [named("1", "Raya - Slowed", "a"), named("2", "Omen", "b"), named("3", "Vem", "c"), named("4", "Vem - Slowed + Reverb", "c")];
        let page = [named("1", "Raya - Slowed", "a"), named("5", "RAYA", "A"), named("6", "Omen - Slowed", "x"), named("7", "Vem (Slowed & Reverb)", "c"), named("8", "Vem - Sped Up", "c"), named("9", "New", "a")];
        let found = owned(own.iter(), page.iter());
        assert_eq!(found, HashMap::from([("1".to_string(), None), ("5".into(), Some(vec!["Slowed".into()])), ("7".into(), None), ("8".into(), Some(vec![String::new(), "Slowed + reverb".into()]))]));
    }

    /// The stored lists of this computer, to look at.
    #[test]
    #[ignore]
    fn owned_songs_of_stored_lists() {
        let lists: Vec<List> = std::fs::read_dir("data/lists").unwrap().flatten().filter_map(|f| serde_json::from_slice(&std::fs::read(f.path()).ok()?).ok()).filter(|l: &List| !l.tracks.is_empty()).collect();
        let own: Vec<&Track> = lists.iter().filter(|l| l.mine).flat_map(|l| &l.tracks).collect();
        for list in &lists {
            let begin = std::time::Instant::now();
            let found = owned(own.iter().copied(), list.tracks.iter());
            println!("## {} {} songs, {} there already, {:?}", list.name, list.tracks.len(), found.len(), begin.elapsed());
            if !list.mine { for t in &list.tracks { if let Some(kinds) = found.get(&t.uri) { println!("{} <- {kinds:?}", t.name); } } }
        }
    }

    #[test]
    fn songs_are_moved_and_come_back() {
        let old: Vec<usize> = (0..9).collect();
        for bits in 1..512usize {
            let chosen: Vec<usize> = (0..9).filter(|n| bits >> n & 1 == 1).collect();
            for to in 0..=9 {
                let mut wanted: Vec<usize> = (0..to).filter(|n| !chosen.contains(n)).collect();
                wanted.extend(&chosen);
                wanted.extend((to..9).filter(|n| !chosen.contains(n)));
                let (mut list, steps) = (old.clone(), moves(&chosen, to));
                for step in &steps { step.make(&mut list); }
                assert_eq!(list, wanted, "{chosen:?} to {to}: {steps:?}");
                for step in steps.iter().rev() { step.back().make(&mut list); }
                assert_eq!(list, old);
            }
        }
    }

    #[test]
    fn the_best_comes_first() {
        let list = |uri: &str, name: &str, songs: Vec<Track>| List { uri: uri.into(), name: name.into(), tracks: songs, ..Default::default() };
        let named = |uri: &str, name: &str, artist: &str| Track { name: name.into(), ..song(uri, artist) };
        let lists = [list("p", "Ночь", vec![named("1", "Полночь", "x"), named("2", "Белая ночь", "y"), named("3", "Утро", "Ночь")]), list("q", "q", vec![named("2", "Белая ночь", "y"), named("4", "Ночь", "z")])];
        let names = |words: &str| quick(lists.iter(), "q", words, 9).into_iter().map(|q| match q { Quick::List(c) => c.uri, Quick::Song(list, t) => format!("{list}{}", t.uri) }).collect::<Vec<_>>();
        assert_eq!(names(" ночь"), ["q4", "p", "q2", "p3", "p1"]);
        assert_eq!(names("z ночь"), ["q4"]);
        assert!(names("").is_empty());
    }
}
