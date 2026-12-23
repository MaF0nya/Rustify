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
