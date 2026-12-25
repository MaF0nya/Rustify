//! What plays here in the user's Discord status: files from the disk, and if the user wants it (`discord_all`) the songs of Spotify, which Discord else has from Spotify itself.
//! Discord listens at a pipe on the same computer. The connection exists only while something plays, and Discord takes the song away when it ends.
use crate::model::{Now, Track};
use crate::web_api::WebApi;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Error, Read, Result, Write};
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::PeekNamedPipe;

/// The number of the application "Rustify" at Discord (no secret).
const APPLICATION: &str = "1585373148482633840";
const PAGE: &str = "https://github.com/Midasikkk/Rustify";
const PAUSE: Duration = Duration::from_secs(4); // Discord takes five changes in 20 seconds
const SETTLE: Duration = Duration::from_millis(300); // a new song and its position come one after the other
const AGAIN: Duration = Duration::from_secs(15); // so often it is looked whether Discord runs (again)

#[derive(Clone, Debug, PartialEq)]
struct Song { name: String, artist: String, album: String, cover: String, start: u64, end: u64, spotify: Option<Track> } // seconds since 1970; what it is at Spotify, if it comes from there

impl Song {
    fn new(track: &Track, start_ms: u64) -> Song {
        let (mut artist, mut name) = (track.artist_names(), track.name.clone());
        if artist.is_empty() && let Some((who, what)) = track.name.split_once(" - ") { (artist, name) = (who.trim().into(), what.trim().into()); } // so files are often called
        Song { name, artist, album: track.album.name.clone(), cover: track.cover_large.clone(), start: start_ms / 1000, end: (start_ms + track.ms as u64) / 1000, spotify: (!track.local).then(|| track.clone()) }
    }
    /// The clock of a song runs a little unevenly: that is no other place in the song.
    fn same(&self, other: &Song) -> bool { self.name == other.name && self.artist == other.artist && self.cover == other.cover && self.start.abs_diff(other.start) < 2 && self.end.abs_diff(other.end) < 2 }
}

#[derive(Default)]
pub struct Discord { told: Option<Song>, line: Option<Sender<Option<Song>>> }

impl Discord {
    /// Tells what plays, if it plays `here`, is not paused and its name is known.
    pub fn show(&mut self, now: &Now, here: bool, api: &Arc<WebApi>) {
        if here && now.playing && !now.position.moving { return; } // the next song is about to start
        let song = now.track.as_ref().filter(|t| here && now.playing && !t.name.is_empty()).map(|t| Song::new(t, now.position.at.saturating_sub(now.position.ms as u64)));
        let same = match (&song, &self.told) { (Some(a), Some(b)) => a.same(b), (a, b) => a.is_none() && b.is_none() };
        if same { return; }
        self.told = song.clone();
        let line = self.line.get_or_insert_with(|| {
            let ((line, songs), api) = (channel(), api.clone());
            let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || serve(&songs, &api));
            line
        });
        let _ = line.send(song);
    }
}

/// Passes the songs on until the client ends.
fn serve(songs: &Receiver<Option<Song>>, api: &WebApi) {
    let (mut song, mut shown, mut pipe): (Option<Song>, Option<Song>, Option<File>) = (None, None, None);
    let mut twin: Option<(String, String, Option<Track>)> = None; // the same song at Spotify, if it is there
    loop {
        let news = if song.is_some() { songs.recv_timeout(AGAIN) } else { songs.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match news { Ok(new) => { song = new; while let Ok(new) = songs.recv_timeout(SETTLE) { song = new; } } Err(RecvTimeoutError::Timeout) => {} Err(RecvTimeoutError::Disconnected) => return }
        if song.is_none() { (pipe, shown) = (None, None); crate::system::log("discord: taken away"); continue; } // Discord does it when the pipe closes
        if pipe.as_ref().is_some_and(|p| !alive(p)) { (pipe, shown) = (None, None); }
        if pipe.is_none() { pipe = (0..10).find_map(|n| connect(n).ok()); }
        let Some(line) = &mut pipe else { continue };
        if song == shown { continue; }
        while let Some(now) = song.as_ref().filter(|s| s.spotify.is_none() && !twin.as_ref().is_some_and(|(name, artist, _)| (name, artist) == (&s.name, &s.artist))) {
            let found = if now.artist.is_empty() { vec![] } else { api.search(&format!("{} {}", now.name, now.artist)).map(|f| f.tracks).unwrap_or_default() };
            twin = Some((now.name.clone(), now.artist.clone(), found.into_iter().find(|t| is_same(now, t))));
            while let Ok(new) = songs.try_recv() { song = new; } // it took a moment
        }
        if song.is_none() { (pipe, shown) = (None, None); continue; }
        let twin = song.as_ref().and_then(|s| s.spotify.as_ref()).or(twin.as_ref().and_then(|(_, _, track)| track.as_ref()));
        let news = message(song.as_ref(), twin);
        let answer = ask(line, 1, &news);
        crate::system::log(&format!("discord: {}, cover {}", answer.as_ref().map_or_else(|e| e.to_string(), |_| "shown".into()), news["args"]["activity"]["assets"].is_object()));
        match answer { Ok(_) => { shown = song.clone(); std::thread::sleep(PAUSE); } Err(_) => (pipe, shown) = (None, None) }
    }
}

fn connect(n: u32) -> Result<File> {
    let mut pipe = File::options().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}"))?;
    ask(&mut pipe, 0, &json!({ "v": 1, "client_id": APPLICATION }))?;
    Ok(pipe)
}

fn alive(pipe: &File) -> bool { unsafe { PeekNamedPipe(HANDLE(pipe.as_raw_handle()), None, 0, None, None, None).is_ok() } }

/// Whether what Spotify has found is this song: the same name, and one of its artists.
fn is_same(song: &Song, found: &Track) -> bool {
    let artist = song.artist.to_lowercase();
    found.name.to_lowercase() == song.name.to_lowercase() && found.artists.iter().any(|a| artist.split([',', '&', ';']).any(|part| part.trim() == a.name.to_lowercase()))
}

/// The same card as Spotify has: Discord takes covers only from the net, so the cover is one from there (at most 256 letters) or that of the song at Spotify, as are the links.
fn message(song: Option<&Song>, twin: Option<&Track>) -> Value {
    json!({ "cmd": "SET_ACTIVITY", "nonce": "1", "args": { "pid": std::process::id(), "activity": song.map(|s| {
        let mut activity = json!({ "type": 2, "details": fitting(&s.name), "timestamps": { "start": s.start, "end": s.end }, "buttons": [{ "label": tr!("Rustify на GitHub", "Rustify on GitHub"), "url": PAGE }] }); // "listens to"
        if !s.artist.is_empty() { activity["state"] = fitting(&s.artist).into(); }
        let cover = if s.cover.starts_with("https://") && s.cover.len() <= 256 { &s.cover } else { twin.map_or("", |t| t.cover_large.as_str()) };
        let album = if s.album.is_empty() { twin.map_or("", |t| t.album.name.as_str()) } else { &s.album };
        if !cover.is_empty() { activity["assets"]["large_image"] = cover.into(); }
        if !cover.is_empty() && !album.is_empty() { activity["assets"]["large_text"] = fitting(album).into(); }
        if let Some(t) = twin {
            activity["details_url"] = link(&t.uri).into();
            if let Some(artist) = t.artists.first() { activity["state_url"] = link(&artist.uri).into(); }
            if !cover.is_empty() { activity["assets"]["large_url"] = link(&t.album.uri).into(); }
        }
        activity
    }) } })
}

/// `spotify:track:1` as a page.
fn link(uri: &str) -> String { format!("https://open.spotify.com/{}", uri.trim_start_matches("spotify:").replace(':', "/")) }

/// Discord takes 2 to 128 letters.
fn fitting(words: &str) -> String {
    let mut words: String = words.chars().take(128).collect();
    while words.chars().count() < 2 { words.push('\u{200b}'); }
    words
}

/// Sends a message (its kind, its length, JSON) and waits for the answer.
fn ask(line: &mut (impl Read + Write), kind: u32, message: &Value) -> Result<Value> {
    send(line, kind, message.to_string().as_bytes())?;
    loop {
        let mut head = [0; 8];
        line.read_exact(&mut head)?;
        let [kind, length] = [0, 4].map(|n| u32::from_le_bytes(head[n..n + 4].try_into().unwrap()));
        if length > 1 << 20 { return Err(Error::other("too long")); }
        let mut body = vec![0; length as usize];
        line.read_exact(&mut body)?;
        match kind {
            3 => send(line, 4, &body)?, // it asks whether somebody is there
            1 => { let answer: Value = serde_json::from_slice(&body)?; return if answer["evt"] == "ERROR" { Err(Error::other(answer["data"]["message"].to_string())) } else { Ok(answer) }; }
            _ => return Err(Error::other(String::from_utf8_lossy(&body).into_owned())),
        }
    }
}

fn send(line: &mut impl Write, kind: u32, body: &[u8]) -> Result<()> { line.write_all(&[&kind.to_le_bytes(), &(body.len() as u32).to_le_bytes(), body].concat()) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Named, Position};

    /// What Discord says, and what it has heard.
    struct Line { says: std::io::Cursor<Vec<u8>>, heard: Vec<u8> }
    impl Read for Line { fn read(&mut self, to: &mut [u8]) -> Result<usize> { self.says.read(to) } }
    impl Write for Line { fn write(&mut self, from: &[u8]) -> Result<usize> { self.heard.write(from) } fn flush(&mut self) -> Result<()> { Ok(()) } }
    fn line(says: &[(u32, &str)]) -> Line { let mut all = vec![]; for (kind, body) in says { send(&mut all, *kind, body.as_bytes()).unwrap(); } Line { says: std::io::Cursor::new(all), heard: vec![] } }

    #[test]
    fn a_question_in_between_is_answered_and_an_error_is_one() {
        let mut good = line(&[(3, "ping"), (1, r#"{"evt":null}"#)]);
        assert!(ask(&mut good, 0, &json!({ "v": 1 })).is_ok());
        assert_eq!(good.heard, [&[0, 0, 0, 0, 7, 0, 0, 0][..], br#"{"v":1}"#, &[4, 0, 0, 0, 4, 0, 0, 0], b"ping"].concat());
        assert!(ask(&mut line(&[(1, r#"{"evt":"ERROR","data":{"message":"no"}}"#)]), 1, &json!({})).unwrap_err().to_string().contains("no"));
        assert!(ask(&mut line(&[(2, "closed")]), 0, &json!({})).is_err() && ask(&mut line(&[]), 0, &json!({})).is_err());
    }

    fn named(name: &str, uri: &str) -> Named { Named { name: name.into(), uri: uri.into() } }

    #[test]
    fn a_song_is_told_as_discord_wants_it() {
        let track = Track { name: "Я".into(), artists: vec![named("Кто", "")], ms: 100_000, local: true, ..Default::default() };
        let song = Song::new(&track, 1_800_000_000_500);
        let plain = message(Some(&song), None)["args"]["activity"].clone();
        assert_eq!(plain, json!({ "type": 2, "details": "Я\u{200b}", "state": "Кто", "timestamps": { "start": 1_800_000_000, "end": 1_800_000_100 }, "buttons": [{ "label": "Rustify на GitHub", "url": "https://github.com/Midasikkk/Rustify" }] }));
        let file = |name: &str| { let song = Song::new(&Track { name: name.into(), ..Default::default() }, 0); (song.artist, song.name) };
        assert_eq!((file("Кто - Что - 2"), file("Что-то")), (("Кто".into(), "Что - 2".into()), (String::new(), "Что-то".into())));
        assert!(message(None, None)["args"]["activity"].is_null() && fitting(&"ж".repeat(200)).chars().count() == 128);
        assert!(message(Some(&Song { artist: String::new(), ..song.clone() }), None)["args"]["activity"].get("state").is_none());
        assert!(song.same(&Song { start: song.start + 1, end: song.end + 1, ..song.clone() }) && !song.same(&Song { start: song.start + 5, ..song.clone() }));
    }

    #[test]
    fn the_cover_and_the_links_are_those_of_the_same_song() {
        let twin = Track { uri: "spotify:track:1".into(), name: "Song".into(), artists: vec![named("Other", "spotify:artist:2"), named("Who", "spotify:artist:3")], album: named("Album", "spotify:album:4"), cover_large: "https://i.scdn.co/image/5".into(), ..Default::default() };
        let song = Song { name: "song".into(), artist: "WHO, Somebody".into(), album: String::new(), cover: "rustify:local:1:cover".into(), start: 1, end: 2, spotify: None };
        assert!(is_same(&song, &twin) && !is_same(&Song { name: "song (remix)".into(), ..song.clone() }, &twin) && !is_same(&Song { artist: "Whoever".into(), ..song.clone() }, &twin));
        let got = message(Some(&song), Some(&twin))["args"]["activity"].clone();
        assert_eq!(got["assets"], json!({ "large_image": "https://i.scdn.co/image/5", "large_text": "Album", "large_url": "https://open.spotify.com/album/4" }));
        assert_eq!((&got["details_url"], &got["state_url"]), (&json!("https://open.spotify.com/track/1"), &json!("https://open.spotify.com/artist/2")));
        assert_eq!(message(Some(&Song { album: "Mine".into(), ..song.clone() }), Some(&twin))["args"]["activity"]["assets"]["large_text"], "Mine");
        let pasted = Song { cover: "https://a.b/c.jpg".into(), ..song.clone() };
        assert_eq!(message(Some(&pasted), None)["args"]["activity"]["assets"], json!({ "large_image": "https://a.b/c.jpg" }));
        assert!(message(Some(&Song { cover: format!("https://{}", "a".repeat(300)), ..song }), None)["args"]["activity"].get("assets").is_none());
        let here = Song::new(&twin, 0); // a song of Spotify is its own twin
        assert_eq!((here.spotify.as_ref(), here.cover.as_str()), (Some(&twin), "https://i.scdn.co/image/5"));
    }

    /// With the real Spotify, read only: whether the songs named in `RUSTIFY_SONGS` ("name|artist;…") are found.
    #[test]
    #[ignore]
    fn spotify_has_the_same_song() {
        let api = crate::web_api::real::api();
        for line in std::env::var("RUSTIFY_SONGS").unwrap_or("Never Gonna Give You Up|Rick Astley".into()).split(';') {
            let (name, artist) = line.split_once('|').unwrap();
            let song = Song { name: name.into(), artist: artist.into(), album: String::new(), cover: "rustify:local:1:cover".into(), start: 1, end: 2, spotify: None };
            let found = api.search(&format!("{name} {artist}")).unwrap().tracks;
            println!("{}", message(Some(&song), found.iter().find(|t| is_same(&song, t)))["args"]["activity"]);
        }
    }

    /// With the real Discord: shows a song for some seconds. `cargo test discord_shows -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn discord_shows_a_song() {
        let now = sky::now_ms() as u64;
        let song = Track { uri: "spotify:track:4PTG3Z6ehGkBFwjybzWkR8".into(), name: "Never Gonna Give You Up".into(), artists: vec![named("Rick Astley", "spotify:artist:0gxyHStUsqpMadRV0Di1Qt")], album: named("Whenever You Need Somebody", "spotify:album:6XhjNHCyCDyyGJRM5mg40G"), cover_large: "https://i.scdn.co/image/ab67616d00001e0215ebbedaacef61af244262a8".into(), ms: 213_000, ..Default::default() };
        let mut playing = Now { track: Some(song), playing: true, position: Position { ms: 30_000, at: now, moving: true }, ..Default::default() };
        let song = Song::new(playing.track.as_ref().unwrap(), now - 30_000);
        let mut pipe = (0..10).find_map(|n| connect(n).ok()).expect("Discord");
        println!("{}", ask(&mut pipe, 1, &message(Some(&song), song.spotify.as_ref())).unwrap()["data"]);
        drop(pipe);
        let (mut discord, api) = (Discord::default(), Arc::new(crate::web_api::real::api()));
        discord.show(&playing, true, &api);
        std::thread::sleep(Duration::from_secs(6));
        playing.playing = false;
        discord.show(&playing, true, &api);
        std::thread::sleep(Duration::from_secs(2));
    }
}
