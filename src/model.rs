//! What the client knows and shows.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Named { pub name: String, pub uri: String }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub uri: String, pub name: String, pub artists: Vec<Named>, pub album: Named,
    pub cover: String, pub cover_large: String, // addresses of the small and the large picture
    pub ms: u32, pub explicit: bool, pub local: bool, pub playable: bool,
    pub added_by: String, pub added_at: String,
}
impl Track { pub fn artist_names(&self) -> String { self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ") } }

/// A playlist, an album or the liked songs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub uri: String, pub name: String, pub kind: String, pub description: String, pub cover: String,
    pub people: Vec<Named>, pub faces: Vec<String>, pub followers: u32, pub mine: bool, pub snapshot: String, pub total: u32,
    pub tracks: Vec<Track>,
}

/// What the user has done with a list. Spotify still answers with the old list for a second, so the
/// change is made here at once, and the list without its snapshot is asked for a little later.
pub enum Change { Added(Box<Track>), Removed(String), Edited(String, String) }

impl Change {
    pub fn words(&self) -> &'static str { match self { Change::Added(_) => "Добавлено", Change::Removed(_) => "Убрано", Change::Edited(..) => "Сохранено" } }
    pub fn make(self, list: &mut List) {
        list.snapshot.clear();
        match self {
            // it is the newest one until Spotify tells the time
            Change::Added(track) => { let track = Track { added_at: "9".into(), ..*track }; if list.uri == LIKED { list.tracks.insert(0, track) } else { list.tracks.push(track) } }
            Change::Removed(uri) => list.tracks.retain(|t| t.uri != uri),
            Change::Edited(name, about) => { list.name = name; if !about.is_empty() { list.description = about; } }
        }
        list.total = list.tracks.len() as u32;
    }
}

pub const LIKED: &str = "liked";

/// Something with a cover that can be opened: a playlist, an album, an artist.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card { pub uri: String, pub name: String, pub below: String, pub cover: String, pub year: String, pub round: bool, pub mine: String }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found { pub words: String, pub tracks: Vec<Track>, pub albums: Vec<Card>, pub playlists: Vec<Card>, pub artists: Vec<Card> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device { pub id: String, pub name: String, pub kind: String, pub active: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Order { #[default] Own, Name, Artist, Album, Added, Length }
impl Order {
    pub const ALL: [Order; 6] = [Order::Own, Order::Name, Order::Artist, Order::Album, Order::Added, Order::Length];
    pub fn key(self) -> &'static str { ["own", "name", "artist", "album", "added", "length"][self as usize] }
    pub fn words(self) -> &'static str { ["Свой порядок", "По названию", "По исполнителю", "По альбому", "По дате добавления", "По длительности"][self as usize] }
}

/// The rows of the list that fit the words, in this order: numbers of its tracks.
pub fn view(list: &List, order: Order, words: &str) -> Vec<usize> {
    let words = words.trim().to_lowercase();
    let fits = |t: &Track| words.is_empty() || t.name.to_lowercase().contains(&words) || t.album.name.to_lowercase().contains(&words) || t.artist_names().to_lowercase().contains(&words);
    let mut rows: Vec<usize> = (0..list.tracks.len()).filter(|n| fits(&list.tracks[*n])).collect();
    let t = |n: &usize| &list.tracks[*n];
    match order {
        Order::Own => {}
        Order::Name => rows.sort_by_cached_key(|n| t(n).name.to_lowercase()),
        Order::Artist => rows.sort_by_cached_key(|n| t(n).artist_names().to_lowercase()),
        Order::Album => rows.sort_by_cached_key(|n| t(n).album.name.to_lowercase()),
        Order::Added => { rows.reverse(); rows.sort_by(|a, b| t(b).added_at.cmp(&t(a).added_at)); } // the newest first
        Order::Length => rows.sort_by_key(|n| t(n).ms),
    }
    rows
}

/// What the panel "queue" shows: the songs that the user has put there, then the list in the order that is shown.
/// `hidden` are the songs that the client itself has put into Spotify's queue to keep this order.
pub fn upcoming(queue: &[(Track, bool)], hidden: [Option<&str>; 2], list: Vec<Track>) -> Vec<(Track, bool)> {
    if list.is_empty() { return queue.to_vec(); }
    queue.iter().filter(|q| q.1 && !hidden.contains(&Some(&q.0.uri))).cloned().chain(list.into_iter().map(|t| (t, false))).collect()
}

/// Where the music is: at `ms` when the clock showed `at`, moving or not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Position { pub ms: u32, pub at: u64, pub moving: bool }

impl Position {
    /// Where it is when the clock shows `now`, in a track that is `length` long.
    pub fn now(&self, now: u64, length: u32) -> u32 { (self.ms as u64 + if self.moving { now.saturating_sub(self.at) } else { 0 }).min(length as u64) as u32 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Repeat { #[default] Off, Context, Track }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now { pub track: Option<Track>, pub playing: bool, pub position: Position, pub shuffle: bool, pub repeat: Repeat, pub volume: u8, pub context: String, pub saved: bool }

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Lyrics { #[default] None, Loading, Missing, Lines(Vec<(u32, String)>), Plain(Vec<String>) }

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Page { #[default] Home, Search, List(String), Artist(String) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar { Progress, Volume, Side }

/// What the lower right part shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Side { #[default] Lyrics, Queue, Devices }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field { Search, Find, Client, Key, Name, About }

/// A line of text that is being typed. `caret` counts letters; `all`: everything is selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input { pub text: String, pub caret: usize, pub all: bool }

impl Input {
    pub fn with(text: &str) -> Input { Input { text: text.into(), caret: text.chars().count(), all: false } }
    fn byte(&self, letter: usize) -> usize { self.text.char_indices().nth(letter).map_or(self.text.len(), |c| c.0) }
    pub fn insert(&mut self, words: &str) {
        if self.all { *self = Input::default(); }
        let words: String = words.chars().filter(|c| !c.is_control()).collect();
        self.text.insert_str(self.byte(self.caret), &words);
        self.caret += words.chars().count();
    }
    /// Removes the letter before the caret, or the one after it.
    pub fn erase(&mut self, after: bool) {
        if self.all { *self = Input::default(); return; }
        if !after { if self.caret == 0 { return; } self.caret -= 1; }
        let at = self.byte(self.caret);
        if at < self.text.len() { self.text.remove(at); }
    }
    pub fn go(&mut self, to: usize) { self.caret = to.min(self.text.chars().count()); self.all = false; }
    pub fn before(&self) -> &str { &self.text[..self.byte(self.caret)] }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub words: String, pub icon: &'static str, pub on: bool, pub action: Action }
#[derive(Clone, Debug, PartialEq)]
pub struct Menu { pub at: (f32, f32), pub items: Vec<Item> }

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    WindowMenu, Back, Forward, Themes, Home, Browse, Account, Minimize, Maximize, Close,
    PlayPause, PlayList(String), PlayRow(usize), ShowPlaying, Shuffle, Repeat, ListArrow, ListMenu, OrderMenu, Add, Mix, Details,
    Row(usize), RowMenu(usize), Open(String), RowAdd(usize), TrackMenu,
    Save, Previous, Next, Remove, ShowLyrics, ShowQueue, ShowDevices, Mute, Mini, FullScreen, FoldLyrics, Lyric(u32), QueueRow(usize), Device(String), Slide(Bar),
    SetOrder(Order), SetTheme(String), SetQuality(u8), Autostart, CacheFolder, Quit, SignIn, SignOut, Dashboard,
    Enqueue(String), Copy(String), SaveTrack(String), PickPlaylist(String), AddTo(String, String), RemoveTrack(String, String),
    SaveKey, ForgetKey, CopyRedirect, Update, InstallUpdate,
    Focus(Field), SaveDetails, CloseMenu, CloseDialog, Nothing,
}

#[derive(Default)]
pub struct State {
    pub width: f32, pub height: f32, pub mini: bool, // the window in units
    pub page: Page, pub back: Vec<Page>, pub forward: Vec<Page>,
    pub lists: HashMap<String, List>, pub order: Order, pub rows: Vec<usize>,
    pub cards: Vec<Card>, pub recent: Vec<Track>, pub found: Found, pub artists: HashMap<String, (Card, Vec<Card>)>, pub add_to: Option<Named>,
    pub now: Now, pub next: Option<Track>, pub playing_row: Option<usize>, pub queue: Vec<(Track, bool)>, pub upcoming: Vec<(Track, bool)>, pub left_at: String, pub devices: Vec<Device>, pub tier: String,
    pub side: Side, pub lyrics: Lyrics, pub lyrics_folded: bool, pub scroll: f32, pub side_scroll: f32,
    pub cached: std::collections::HashSet<String>, // tracks that were played here
    pub files: HashMap<String, std::path::PathBuf>, // where the tracks from the disk lie
    pub busy: bool, pub signed_in: bool, pub me: Card, pub people: BTreeMap<String, String>, pub message: String,
    pub inputs: HashMap<Field, Input>, pub focus: Option<Field>, pub menu: Option<Menu>, pub dialog: bool,
    pub first: bool, pub no_key: bool, pub unpaired: bool, // the first start: what Soloist still needs
    pub update: bool, pub ask_update: bool, // a new version lies ready; the question about it is open
    pub mouse: (f32, f32), pub hits: Vec<(crate::draw::Rect, Action)>, pub now_ms: u64,
}

impl State {
    pub fn list(&self) -> Option<&List> { if let Page::List(uri) = &self.page { self.lists.get(uri) } else { None } }
    pub fn typed(&self, field: Field) -> &str { self.inputs.get(&field).map_or("", |i| i.text.as_str()) }
    /// The track in the `n`-th row of the page.
    pub fn track_at(&self, n: usize) -> Option<&Track> {
        match &self.page { Page::List(_) => self.list()?.tracks.get(*self.rows.get(n)?), Page::Search => self.found.tracks.get(n), Page::Home => self.recent.get(n), Page::Artist(_) => None }
    }
    pub fn can_play(&self, track: &Track) -> bool { if track.local { self.files.contains_key(&track.uri) } else { track.playable } }
    /// Whether one of the user's own playlists has this track.
    pub fn is_mine(&self, uri: &str) -> bool { self.lists.values().any(|l| l.mine && l.uri.contains(":playlist:") && l.tracks.iter().any(|t| t.uri == uri)) }
    /// The next or the previous tracks of a list in the order that is shown, when Spotify itself would take others.
    /// After a song that the user has put in between, the list goes on where it was left.
    pub fn in_order(&self, list: &List, order: Order, back: bool, count: usize) -> Vec<Track> {
        if self.now.shuffle || order == Order::Own && !list.tracks.iter().any(|t| t.local && self.can_play(t)) { return vec![]; }
        let rows = view(list, order, "");
        let row = |uri: &str| rows.iter().position(|n| list.tracks[*n].uri == uri);
        let Some(at) = row(&self.left_at) else { return vec![] };
        let between = self.now.track.as_ref().is_some_and(|t| t.uri != self.left_at); // then the way back leads to the song before it
        (if back && between { 0 } else { 1 }..rows.len()).map(|i| &list.tracks[rows[(if back { at + rows.len() - i } else { at + i }) % rows.len()]]).filter(|t| self.can_play(t)).take(count).cloned().collect()
    }
    pub fn position(&self) -> u32 {
        self.now.position.now(self.now_ms, self.now.track.as_ref().map_or(0, |t| t.ms))
    }

    /// Goes to another page; the arrow back leads here again.
    pub fn leave(&mut self, to: Page) {
        if to == self.page { return; }
        self.back.push(std::mem::replace(&mut self.page, to));
        self.forward.clear();
    }
    /// The arrows back and forward. True if there was somewhere to go.
    pub fn travel(&mut self, back: bool) -> bool {
        let (from, to) = if back { (&mut self.back, &mut self.forward) } else { (&mut self.forward, &mut self.back) };
        let Some(page) = from.pop() else { return false };
        to.push(std::mem::replace(&mut self.page, page));
        true
    }
}

/// "3:07", "1:02:07"
pub fn clock(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// "1 трек", "2 трека", "5 треков"
pub fn many(n: u32, one: &str, few: &str, many: &str) -> String {
    let word = match (n % 10, n % 100) { (1, x) if x != 11 => one, (2..=4, x) if !(12..=14).contains(&x) => few, _ => many };
    format!("{n} {word}")
}

/// A made-up playlist, to look at the window without an account. Its covers are cut from assets/demo.png.
#[cfg(any(test, feature = "demo"))]
pub fn demo() -> State {
    let cut = |x, y, w, h| format!("demo:{x},{y},{w},{h}");
    let named = |name: &str| Named { name: name.into(), uri: String::new() };
    let rows = [("Полночный трамвай", "Северный ветер", 196, false), ("Записано на кухне", "", 138, false), ("Маяк", "Северный ветер", 127, false), ("Paper Planets", "Low Tide", 135, false), ("Снег в наушниках", "Северный ветер", 183, false),
        ("Slow Motion Rain", "Low Tide", 138, false), ("Дом у воды", "Тихий час", 251, false), ("Neon Garden", "Low Tide, Mira", 194, true), ("Second Moon", "Mira", 85, true), ("Последний этаж", "", 100, false)];
    let mut tracks: Vec<Track> = rows.iter().enumerate().map(|(i, (name, artist, s, explicit))| Track {
        uri: format!("demo:{i}"), name: name.to_string(), artists: if artist.is_empty() { vec![] } else { vec![named(artist)] },
        cover: if i == 1 { String::new() } else if i == 9 { cut(90, 466, 44, 44) } else { cut(90, [466, 0, 589, 651, 712, 774, 835, 896, 958][i], 44, 44) }, ms: s * 1000, explicit: *explicit, local: i == 1, playable: i != 1, ..Default::default()
    }).collect();
    tracks.extend((10..457).map(|i| Track { uri: format!("demo:{i}"), name: format!("Трек {}", i + 1), ms: 128_800, playable: true, ..Default::default() }));
    let list = List { uri: "demo".into(), name: "Ночная дорога".into(), kind: "Открытый плейлист".into(), cover: cut(36, 116, 140, 140), people: vec![named("Аня"), named("Лёша")], faces: vec![cut(236, 214, 22, 22)], followers: 1, mine: true, total: 457, tracks, ..Default::default() };
    let words = ["", "Город гаснет за окном", "Мы уходим далеко", "Дальше, дальше, дальше, дальше", "Город гаснет за окном", "Мы уходим далеко", "", "Дальше, дальше, дальше, дальше", "Город гаснет за окном", "Мы уходим далеко", "", "Дальше"];
    State {
        page: Page::List("demo".into()), rows: (0..457).collect(), order: Order::Added, back: vec![Page::Home], cached: list.tracks.iter().filter(|t| !t.local).map(|t| t.uri.clone()).collect(), lists: HashMap::from([("demo".into(), list)]),
        now: Now { track: Some(Track { uri: "demo:300".into(), name: "Над облаками".into(), artists: vec![named("Северный ветер")], cover: cut(107, 294, 39, 49), cover_large: cut(640, 76, 242, 242), ms: 129_000, playable: true, ..Default::default() }),
            playing: true, position: Position { ms: 104_800, at: 0, moving: false }, shuffle: true, volume: 100, context: "demo".into(), saved: true, ..Default::default() },
        next: Some(Track { name: "Тёплый свет".into(), artists: vec![named("Тихий час")], cover: cut(579, 954, 52, 52), ..Default::default() }),
        lyrics: Lyrics::Lines(words.iter().cycle().take(12).enumerate().map(|(i, l)| (200_000 + i as u32, l.to_string())).collect()), side_scroll: 38.0, me: Card { name: "Аня".into(), ..Default::default() }, signed_in: true, busy: true, mouse: (-1.0, -1.0), ..Default::default()
    }
}

/// The demonstration with names in many scripts and a line that is being sung.
#[cfg(any(test, feature = "demo"))]
pub fn sheet() -> State {
    let mut state = demo();
    let names = ["Ёжик и ёлка — «Ночь» № 5", "Звёзды 🌌✨ падают 😴🔥", "أغنية عربية جميلة", "夜に駆ける・星空の歌", "한국어 노래 제목", "שיר בעברית", "Ελληνικό τραγούδι", "เพลงไทยเพราะมาก", "Zażółć gęślą jaźń ƒ ß ñ", "Příliš žluťoučký kůň"];
    for (track, name) in state.lists.get_mut("demo").unwrap().tracks.iter_mut().zip(names) { track.name = name.into(); }
    state.playing_row = Some(1);
    state.now.position.ms = 1000;
    if let Lyrics::Lines(lines) = &mut state.lyrics { lines[3].0 = 0; lines[4].1 = "Очень длинная строка песни, которой мало одной линии, поэтому она переносится".into(); }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_in_order() {
        let t = |name: &str, day: &str, ms| Track { name: name.into(), added_at: day.into(), ms, ..Default::default() };
        let list = List { tracks: vec![t("б", "1", 3), t("А", "2", 1), t("в", "2", 2)], ..Default::default() };
        assert_eq!([Order::Own, Order::Name, Order::Added, Order::Length].map(|o| view(&list, o, "")), [vec![0, 1, 2], vec![1, 0, 2], vec![2, 1, 0], vec![1, 2, 0]]);
        assert_eq!(view(&list, Order::Own, " Б"), [0]);
    }

    #[test]
    fn next_follows_the_shown_order() {
        let t = |uri: &str, day: &str, local| Track { uri: uri.into(), added_at: day.into(), local, playable: true, ..Default::default() };
        let list = List { tracks: vec![t("a", "1", false), t("b", "2", true), t("c", "3", false), t("d", "4", false)], ..Default::default() };
        let mut state = State { now: Now { track: Some(t("c", "", false)), ..Default::default() }, left_at: "c".into(), ..Default::default() };
        let go = |s: &State, order, back| s.in_order(&list, order, back, 1).pop().map(|t| t.uri);
        assert_eq!((go(&state, Order::Added, false), go(&state, Order::Added, true)), (Some("a".into()), Some("d".into()))); // the file from the disk is skipped
        assert_eq!(go(&state, Order::Own, false), None);
        (state.now.track, state.left_at) = (Some(t("a", "", false)), "a".into());
        assert_eq!(go(&state, Order::Added, false), Some("d".into()));
        assert_eq!(state.in_order(&list, Order::Added, false, 9).iter().map(|t| t.uri.as_str()).collect::<String>(), "dc");
        state.files.insert("b".into(), "b.mp3".into()); // now the file is there: Spotify's own order would leave it out
        assert_eq!([Order::Added, Order::Own].map(|o| state.in_order(&list, o, false, 9).iter().map(|t| t.uri.as_str()).collect::<String>()), ["dcb", "bcd"]);
        state.files.clear();
        (state.now.track, state.left_at) = (Some(t("a", "", false)), "d".into()); // "a" was put in between from the queue
        assert_eq!((go(&state, Order::Added, false), go(&state, Order::Added, true)), (Some("c".into()), Some("d".into())));
        state.left_at = "of another list".into();
        assert_eq!(go(&state, Order::Added, false), None);
        state.now.shuffle = true;
        assert_eq!(go(&state, Order::Added, false), None);
    }

    #[test]
    fn tracks_of_own_playlists_are_known() {
        let list = |uri: &str, mine| (uri.to_string(), List { uri: uri.into(), mine, tracks: vec![Track { uri: format!("in {uri}"), ..Default::default() }], ..Default::default() });
        let state = State { lists: HashMap::from([list("spotify:playlist:a", true), list("spotify:playlist:b", false), list("spotify:album:c", true)]), ..Default::default() };
        assert_eq!(["in spotify:playlist:a", "in spotify:playlist:b", "in spotify:album:c", "x"].map(|uri| state.is_mine(uri)), [true, false, false, false]);
    }

    #[test]
    fn upcoming_songs() {
        let t = |uri: &str| Track { uri: uri.into(), ..Default::default() };
        let uris = |rows: Vec<(Track, bool)>| rows.iter().map(|r| format!("{}{}", r.0.uri, if r.1 { "!" } else { "" })).collect::<String>();
        let queue = [(t("o"), true), (t("u"), true), (t("x"), false), (t("y"), false)];
        assert_eq!(uris(upcoming(&queue, [None, Some("o")], vec![t("a"), t("b")])), "u!ab"); // the client's own song in the queue is the next one of the list
        assert_eq!(uris(upcoming(&queue, [None, None], vec![])), "o!u!xy"); // Spotify's own order
    }

    #[test]
    fn typing() {
        let mut i = Input::with("ёж");
        i.insert("ик\n"); i.go(1); i.insert("-");
        assert_eq!((i.text.as_str(), i.caret, i.before()), ("ё-жик", 2, "ё-"));
        i.erase(false); i.erase(true);
        assert_eq!((i.text.as_str(), i.caret), ("ёик", 1));
        i.all = true; i.insert("z");
        assert_eq!((i.text.as_str(), i.caret), ("z", 1));
        i.erase(true); i.erase(false); i.erase(false);
        assert_eq!(i, Input::default());
    }

    #[test]
    fn changes_are_seen_at_once() {
        let song = |n: &str, at: &str| Track { uri: n.into(), added_at: at.into(), ..Default::default() };
        let mut list = List { uri: "p".into(), snapshot: "s".into(), tracks: vec![song("a", "2026-01-01"), song("b", "2026-02-01")], total: 2, ..Default::default() };
        Change::Added(Box::new(song("c", ""))).make(&mut list);
        assert_eq!((list.total, list.snapshot.as_str(), view(&list, Order::Added, "")), (3, "", vec![2, 1, 0]));
        Change::Removed("a".into()).make(&mut list);
        assert_eq!(list.tracks.iter().map(|t| t.uri.as_str()).collect::<Vec<_>>(), ["b", "c"]);
        Change::Edited("new".into(), String::new()).make(&mut list);
        assert_eq!((list.name.as_str(), list.total), ("new", 2));
    }

    #[test]
    fn history_back_forward() {
        let mut s = State::default();
        let list = |n: &str| Page::List(n.into());
        s.leave(list("a"));
        s.leave(list("a")); // the same page is no step
        s.leave(Page::Search);
        assert!(s.travel(true) && s.page == list("a"));
        assert!(s.travel(true) && s.page == Page::Home);
        assert!(!s.travel(true) && s.page == Page::Home);
        assert!(s.travel(false) && s.page == list("a"));
        s.leave(list("b")); // a new way: what was ahead is forgotten
        assert!(!s.travel(false));
        assert!(s.travel(true) && s.page == list("a"));
    }

    #[test]
    fn position_moves_only_while_playing() {
        let mut state = State { now: Now { track: Some(Track { ms: 10_000, ..Default::default() }), position: Position { ms: 1000, at: 500, moving: true }, ..Default::default() }, now_ms: 2500, ..Default::default() };
        assert_eq!(state.position(), 3000);
        state.now_ms = 400; // the clock of the sound is a little ahead
        assert_eq!(state.position(), 1000);
        state.now_ms = 99_999;
        assert_eq!(state.position(), 10_000);
        state.now.position.moving = false;
        assert_eq!(state.position(), 1000);
    }

    #[test]
    fn russian_numbers() {
        assert_eq!([1, 2, 5, 11, 21, 112, 457].map(|n| many(n, "трек", "трека", "треков")), ["1 трек", "2 трека", "5 треков", "11 треков", "21 трек", "112 треков", "457 треков"]);
        assert_eq!([clock(59_999), clock(196_000), clock(3_727_000)], ["0:59", "3:16", "1:02:07"]);
    }
}
