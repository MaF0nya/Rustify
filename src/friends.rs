//! Friends inside Rustify: a small server (the folder `server`) knows who knows whom and what everybody listens to.
//! Nothing is sent there until the user turns it on. What comes back was written by others, so only what is known to be harmless is taken.
use crate::model::*;
use serde_json::{Value, json};

/// Where the server is; without it there is nothing about friends in the window. A trial copy leaves the real one alone.
pub fn server() -> Option<String> {
    if cfg!(feature = "demo") { std::env::var("RUSTIFY_FRIENDS").ok() } else { Some("https://rustify-friends.rustify-friends.workers.dev/".into()) }
}

/// What is wanted beside the news.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask { News, On, Off, Hide, Add, Drop }

/// What the friends were told last.
#[derive(Clone, Debug, PartialEq)]
pub struct Told { song: String, playing: bool, start: u64 }

impl Told {
    /// Nothing while a song is about to start.
    fn of(now: &Now) -> Option<Told> {
        let track = now.track.as_ref().filter(|_| !now.playing || now.position.moving)?;
        Some(Told { song: track.uri.clone(), playing: now.playing, start: if now.playing { now.position.at.saturating_sub(now.position.ms as u64) } else { 0 } })
    }
    /// What has to be told: another song, a pause, another place in the song. What only lies there since the start of the program is no news.
    pub fn news(now: &Now, old: Option<&Told>) -> Option<Told> {
        Told::of(now).filter(|new| old.map_or(new.playing, |old| old.song != new.song || old.playing != new.playing || old.start.abs_diff(new.start) > 3000))
    }
}

/// The song as the friends get it. Of a file only the name: where it lies is nobody's business.
pub fn song(now: &Now, now_ms: u64) -> Value {
    let Some(track) = &now.track else { return Value::Null };
    json!({ "track": serde_json::to_string(&harmless(track.clone())).unwrap_or_default(), "length": track.ms, "ms": now.position.now(now_ms, track.ms), "playing": now.playing })
}

/// The answer of the server, or nothing.
pub fn ask(agent: &ureq::Agent, server: &str, body: &Value) -> Option<Value> {
    let mut answer = agent.post(server).header("Content-Type", "application/json").send(body.to_string()).ok()?;
    let code = answer.status().as_u16();
    if code != 200 { crate::system::log(&format!("friends: the server answers {code}")); return None; }
    serde_json::from_str(&answer.body_mut().with_config().limit(1 << 20).read_to_string().ok()?).ok()
}

fn is_picture(address: &str) -> bool { address.strip_prefix("https://").and_then(|a| a.split('/').next()).is_some_and(|host| (host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com")) && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')) }
fn is_of(uri: &str, kind: &str) -> bool { uri.strip_prefix("spotify:").and_then(|u| u.strip_prefix(kind)?.strip_prefix(':')).is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric())) }

/// Only addresses of Spotify stay in it.
fn harmless(track: Track) -> Track {
    let named = |n: Named, kind| Named { uri: if is_of(&n.uri, kind) { n.uri } else { String::new() }, name: n.name };
    let picture = |address: String| if is_picture(&address) { address } else { String::new() };
    let uri = if is_of(&track.uri, "track") && !track.local { track.uri } else { String::new() };
    Track { playable: !uri.is_empty(), uri, name: track.name, artists: track.artists.into_iter().take(10).map(|a| named(a, "artist")).collect(), album: named(track.album, "album"), cover: picture(track.cover), cover_large: picture(track.cover_large), ms: track.ms, explicit: track.explicit, ..Default::default() }
}

/// The friends in the answer: who listens now comes first, then who has listened last.
pub fn friends(answer: &Value, now_ms: u64) -> Vec<Friend> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut all: Vec<Friend> = answer["friends"].as_array().into_iter().flatten().map(|f| {
        let track = serde_json::from_str::<Track>(f["track"].as_str().unwrap_or("")).ok().map(harmless).filter(|t| !t.name.is_empty());
        let cover = text(&f["cover"]);
        Friend { id: text(&f["id"]), name: text(&f["name"]), cover: if is_picture(&cover) { cover } else { String::new() }, playing: track.is_some() && f["playing"] == true, at: now_ms.saturating_sub(f["ago"].as_u64().unwrap_or(0)), track }
    }).collect();
    all.sort_by_key(|f| (!f.playing, f.track.is_none(), std::cmp::Reverse(f.at)));
    all
}

/// "K7M29QXP4T" as "K7M29-QXP4T".
pub fn code(code: &str) -> String { match code.split_at_checked(5) { Some((a, b)) if !b.is_empty() => format!("{a}-{b}"), _ => code.into() } }

#[cfg(test)]
mod tests {
    use super::*;

    fn now(uri: &str, ms: u32, at: u64, moving: bool) -> Now { Now { track: Some(Track { uri: uri.into(), name: "N".into(), ms: 200_000, ..Default::default() }), playing: moving, position: Position { ms, at, moving }, ..Default::default() } }

    #[test]
    fn only_news_are_told() {
        let playing = now("spotify:track:a", 1000, 50_000, true);
        assert_eq!(Told::news(&now("spotify:track:a", 1000, 0, false), None), None, "what lies there since the start");
        let told = Told::news(&playing, None).unwrap();
        assert_eq!(Told::news(&now("spotify:track:a", 11_500, 60_000, true), Some(&told)), None, "it only goes on");
        for new in [now("spotify:track:b", 1000, 50_000, true), now("spotify:track:a", 90_000, 60_000, true), now("spotify:track:a", 1000, 0, false)] { assert!(Told::news(&new, Some(&told)).is_some()); }
        assert_eq!(Told::news(&Now { playing: true, ..now("spotify:track:b", 0, 0, false) }, Some(&told)), None, "it is about to start");
        assert_eq!(Told::news(&Now::default(), Some(&told)), None);
    }

    #[test]
    fn a_file_keeps_its_place_for_itself() {
        let mut now = now("rustify:file:1", 5000, 10_000, true);
        let track = now.track.as_mut().unwrap();
        (track.local, track.cover, track.album.uri) = (true, r"C:\Users\somebody\cover.png".into(), r"C:\Users\somebody".into());
        let told = song(&now, 12_000);
        assert_eq!((told["ms"].as_u64(), told["playing"] == true), (Some(7000), true));
        assert!(told["track"].as_str().unwrap().contains(r#""name":"N""#) && !told.to_string().contains("Users") && !told.to_string().contains("rustify:"));
    }

    #[test]
    fn what_others_write_is_looked_through() {
        let track = |t: Track| serde_json::to_string(&t).unwrap();
        let good = Track { uri: "spotify:track:1a".into(), name: "Song".into(), artists: vec![Named { name: "A".into(), uri: "spotify:artist:b".into() }], cover: "https://i.scdn.co/image/1".into(), ..Default::default() };
        let bad = Track { uri: "spotify:track:1/../me".into(), name: "Trap".into(), album: Named { name: "X".into(), uri: "http://trap".into() }, cover: "https://i.scdn.co.trap.net/1".into(), cover_large: r"\\trap\share".into(), local: true, ..Default::default() };
        let all = friends(&json!({ "friends": [
            { "id": "1", "name": "Nobody", "cover": "https://trap.net/.scdn.co/", "track": "nonsense", "playing": true, "ago": 5 }, { "id": "2", "name": "Late", "cover": "", "track": track(bad), "playing": false, "ago": 60_000 },
            { "id": "3", "name": "Now", "cover": "https://i.scdn.co/image/2", "track": track(good.clone()), "playing": true, "ago": 9000 }, 7] }), 100_000);
        assert_eq!(all.iter().map(|f| (f.name.as_str(), f.playing, f.at)).collect::<Vec<_>>(), [("Now", true, 91_000), ("Late", false, 40_000), ("", false, 100_000), ("Nobody", false, 99_995)]);
        assert_eq!((all[0].track.clone().unwrap(), all[0].cover.as_str()), (Track { playable: true, ..good }, "https://i.scdn.co/image/2"));
        assert_eq!(all[1].track.clone().unwrap(), Track { name: "Trap".into(), album: Named { name: "X".into(), uri: String::new() }, ..Default::default() });
        assert_eq!(all[3].cover, "");
        assert!(friends(&json!({ "friends": "none" }), 0).is_empty());
    }

    #[test]
    fn a_code_is_easy_to_read() { assert_eq!([code("K7M29QXP4T"), code("K7M"), code("")], ["K7M29-QXP4T", "K7M", ""]); }
}
