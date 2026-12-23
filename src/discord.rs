//! Songs from the disk in the user's Discord status. What Spotify plays, Discord knows from Spotify itself; of files nobody tells it but this client.
//! Discord listens at a pipe on the same computer. The connection exists only while a file plays, and Discord takes the song away when it ends.
use crate::model::{Now, Track};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Error, Read, Result, Write};
use std::os::windows::io::AsRawHandle;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::PeekNamedPipe;

/// The number of the application "Rustify" at Discord (no secret). Without it nothing is shown.
const APPLICATION: &str = "";
const PAUSE: Duration = Duration::from_secs(4); // Discord takes five changes in 20 seconds
const AGAIN: Duration = Duration::from_secs(15); // so often it is looked whether Discord runs (again)

#[derive(Clone, Debug, PartialEq)]
struct Song { name: String, artist: String, start: u64, end: u64 } // seconds since 1970

impl Song {
    fn new(track: &Track, start_ms: u64) -> Song { Song { name: track.name.clone(), artist: track.artist_names(), start: start_ms / 1000, end: (start_ms + track.ms as u64) / 1000 } }
    /// The clock of a file runs a little unevenly: that is no other place in the song.
    fn same(&self, other: &Song) -> bool { self.name == other.name && self.artist == other.artist && self.start.abs_diff(other.start) < 2 && self.end.abs_diff(other.end) < 2 }
}

#[derive(Default)]
pub struct Discord { told: Option<Song>, line: Option<Sender<Option<Song>>> }

impl Discord {
    /// Tells what plays, if it is a file (`file`) and not paused.
    pub fn show(&mut self, now: &Now, file: bool) {
        if APPLICATION.is_empty() { return; }
        let song = now.track.as_ref().filter(|_| file && now.playing && now.position.moving).map(|t| Song::new(t, now.position.at.saturating_sub(now.position.ms as u64)));
        let same = match (&song, &self.told) { (Some(a), Some(b)) => a.same(b), (a, b) => a.is_none() && b.is_none() };
        if same { return; }
        self.told = song.clone();
        let line = self.line.get_or_insert_with(|| {
            let (line, songs) = channel();
            let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || serve(&songs));
            line
        });
        let _ = line.send(song);
    }
}

/// Passes the songs on until the client ends.
fn serve(songs: &Receiver<Option<Song>>) {
    let (mut song, mut shown, mut pipe): (Option<Song>, Option<Song>, Option<File>) = (None, None, None);
    loop {
        let news = if song.is_some() { songs.recv_timeout(AGAIN) } else { songs.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match news { Ok(new) => song = new, Err(RecvTimeoutError::Timeout) => {} Err(RecvTimeoutError::Disconnected) => return }
        while let Ok(new) = songs.try_recv() { song = new; }
        if song.is_none() { (pipe, shown) = (None, None); continue; } // Discord takes it away by itself
        if pipe.as_ref().is_some_and(|p| !alive(p)) { (pipe, shown) = (None, None); }
        if pipe.is_none() { pipe = (0..10).find_map(|n| connect(n).ok()); }
        let Some(line) = &mut pipe else { continue };
        if song == shown { continue; }
        match ask(line, 1, &message(song.as_ref())) { Ok(_) => { shown = song.clone(); std::thread::sleep(PAUSE); } Err(_) => (pipe, shown) = (None, None) }
    }
}

fn connect(n: u32) -> Result<File> {
    let mut pipe = File::options().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}"))?;
    ask(&mut pipe, 0, &json!({ "v": 1, "client_id": APPLICATION }))?;
    Ok(pipe)
}

fn alive(pipe: &File) -> bool { unsafe { PeekNamedPipe(HANDLE(pipe.as_raw_handle()), None, 0, None, None, None).is_ok() } }

fn message(song: Option<&Song>) -> Value {
    json!({ "cmd": "SET_ACTIVITY", "nonce": "1", "args": { "pid": std::process::id(), "activity": song.map(|s| {
        // "listens to": the song's name also stands in the list of members
        let mut activity = json!({ "type": 2, "status_display_type": 2, "details": fitting(&s.name), "timestamps": { "start": s.start, "end": s.end } });
        if !s.artist.is_empty() { activity["state"] = fitting(&s.artist).into(); }
        activity
    }) } })
}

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

    #[test]
    fn a_song_is_told_as_discord_wants_it() {
        let track = Track { name: "Я".into(), artists: vec![Named { name: "Кто".into(), ..Default::default() }], ms: 100_000, local: true, ..Default::default() };
        let song = Song::new(&track, 1_800_000_000_500);
        let got = message(Some(&song))["args"]["activity"].clone();
        assert_eq!(got, json!({ "type": 2, "status_display_type": 2, "details": "Я\u{200b}", "state": "Кто", "timestamps": { "start": 1_800_000_000, "end": 1_800_000_100 } }));
        assert!(message(None)["args"]["activity"].is_null() && fitting(&"ж".repeat(200)).chars().count() == 128);
        assert!(message(Some(&Song { artist: String::new(), ..song.clone() }))["args"]["activity"].get("state").is_none());
        assert!(song.same(&Song { start: song.start + 1, end: song.end + 1, ..song.clone() }) && !song.same(&Song { start: song.start + 5, ..song.clone() }));
    }

    /// With the real Discord: shows a song for some seconds. `cargo test discord_shows -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn discord_shows_a_song() {
        let now = sky::now_ms() as u64;
        let mut playing = Now { track: Some(Track { name: "Проверка Rustify".into(), artists: vec![Named { name: "Локальный трек".into(), ..Default::default() }], ms: 180_000, ..Default::default() }), playing: true, position: Position { ms: 30_000, at: now, moving: true }, ..Default::default() };
        let song = Song::new(playing.track.as_ref().unwrap(), now - 30_000);
        let mut pipe = (0..10).find_map(|n| connect(n).ok()).expect("Discord");
        println!("{}", ask(&mut pipe, 1, &message(Some(&song))).unwrap()["data"]);
        drop(pipe);
        let mut discord = Discord::default();
        discord.show(&playing, true);
        std::thread::sleep(Duration::from_secs(20));
        playing.playing = false;
        discord.show(&playing, true);
        std::thread::sleep(Duration::from_secs(2));
    }
}
