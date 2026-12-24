//! Songs that Spotify's Web API does not give: the ones of Spotify's own mixes are read from its public widget page,
//! and what sounds similar comes from the open catalogue of Deezer. Neither needs an account.
use crate::model::*;
use serde_json::Value;
use ureq::Agent;

pub const MIX: &str = "rustify:mix:"; // then the id of an artist, or NEW
pub const NEW: &str = "rustify:mix:new";

/// Whether Spotify has made this list for one listener: the daily mixes, the radios, Discover Weekly.
pub fn is_made(uri: &str) -> bool { ["spotify:playlist:37i9dQZF1E", "spotify:playlist:37i9dQZEVX"].iter().any(|start| uri.starts_with(start)) }

/// The address of a list or an artist that was copied in Spotify: https://open.spotify.com/intl-ru/playlist/ID?si=… or spotify:playlist:ID.
pub fn from_link(words: &str) -> Option<String> {
    let words = words.trim();
    let path = words.strip_prefix("spotify:").map(|w| w.replace(':', "/")).or_else(|| words.split_once("open.spotify.com/").map(|w| w.1.to_string()))?;
    let mut parts = path.split(['?', '#']).next()?.split('/').skip_while(|p| p.starts_with("intl-"));
    let (kind, id) = (parts.next()?, parts.next()?);
    (["playlist", "album", "artist"].contains(&kind) && id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| format!("spotify:{kind}:{id}"))
}

/// What the page of the widget tells: the list with its songs, still without albums and covers.
pub fn widget(page: &str, uri: &str) -> Option<List> {
    let data = page.split_once("id=\"__NEXT_DATA__\"")?.1.split_once('>')?.1.split_once("</script>")?.0;
    let data: Value = serde_json::from_str(data).ok()?;
    let about = &data["props"]["pageProps"]["state"]["data"]["entity"];
    let text = |v: &Value| v.as_str().unwrap_or("").replace('\u{a0}', " ");
    let cover = text(&about["coverArt"]["sources"][0]["url"]);
    let tracks: Vec<Track> = about["trackList"].as_array()?.iter().filter(|t| t["entityType"] == "track").map(|t| Track {
        uri: text(&t["uri"]), name: text(&t["title"]), artists: vec![Named { name: text(&t["subtitle"]), uri: String::new() }], cover: cover.clone(), cover_large: cover.clone(),
        ms: t["duration"].as_u64().unwrap_or(0) as u32, explicit: t["isExplicit"] == true, playable: t["isPlayable"] != false, ..Default::default()
    }).collect();
    Some(List { uri: uri.into(), name: text(&about["name"]), kind: "Плейлист".into(), cover, people: vec![Named { name: text(&about["subtitle"]), uri: String::new() }], total: tracks.len() as u32, tracks, ..Default::default() })
}

/// The names of artists that sound like this one. `None`: no connection.
pub fn similar(agent: &Agent, base: &str, name: &str) -> Option<Vec<String>> {
    let get = |path: String| -> Option<Vec<Value>> {
        let text = agent.get(format!("{base}{path}")).call().ok()?.body_mut().read_to_string().ok()?;
        Some(serde_json::from_str::<Value>(&text).ok()?["data"].as_array().cloned().unwrap_or_default())
    };
    let found = get(format!("/search/artist?limit=5&q={}", crate::web_api::encode(name)))?;
    // several can have the same name: the one that most people listen to
    let Some(artist) = found.iter().filter(|a| a["name"].as_str().is_some_and(|n| same(n, name))).max_by_key(|a| a["nb_fan"].as_u64()) else { return Some(vec![]) };
    Some(get(format!("/artist/{}/related?limit=10", artist["id"]))?.iter().filter_map(|a| a["name"].as_str().map(str::to_string)).collect())
}

pub fn same(a: &str, b: &str) -> bool { a.to_lowercase() == b.to_lowercase() }

/// The artists that are named most often, without the known ones.
pub fn unheard(similar: &[Vec<String>], known: &[String], count: usize) -> Vec<String> {
    let mut names: Vec<(String, usize)> = Vec::new();
    for name in similar.iter().flatten().filter(|n| !known.iter().any(|k| same(k, n))) {
        match names.iter_mut().find(|n| same(&n.0, name)) { Some(n) => n.1 += 1, None => names.push((name.clone(), 1)) }
    }
    names.sort_by_key(|n| std::cmp::Reverse(n.1));
    names.into_iter().take(count).map(|n| n.0).collect()
}

/// Does it for all of them, four at a time.
pub fn together<T: Sync, R: Send>(items: &[T], run: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut done = Vec::new();
    for part in items.chunks(4) {
        std::thread::scope(|s| { let all: Vec<_> = part.iter().map(|item| s.spawn(|| run(item))).collect(); done.extend(all.into_iter().filter_map(|t| t.join().ok())); });
    }
    done
}

pub fn today() -> String { (sky::now_ms() as u64 / 86_400_000).to_string() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_understood() {
        let id = "37i9dQZF1E35inxxG3M2aK";
        let list = Some(format!("spotify:playlist:{id}"));
        for link in [format!("https://open.spotify.com/playlist/{id}?si=abc"), format!(" https://open.spotify.com/intl-ru/playlist/{id} "), format!("spotify:playlist:{id}")] { assert_eq!(from_link(&link), list); }
        for other in ["daft punk", "https://open.spotify.com/track/37i9dQZF1E35inxxG3M2aK", "https://open.spotify.com/playlist/../me", "spotify:"] { assert_eq!(from_link(other), None); }
        assert!(is_made(&list.unwrap()) && !is_made("spotify:playlist:6QGekVBdjNUsEBMd6qrxdV"));
    }

    #[test]
    fn new_artists_are_the_ones_named_most() {
        let names = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(unheard(&[names(&["A", "B", "Known"]), names(&["C", "b"])], &names(&["known"]), 2), ["B", "A"]);
    }

    /// Asks the real pages: cargo test -- --ignored widget_answers
    #[test]
    #[ignore]
    fn widget_answers() {
        let agent = crate::web_api::agent();
        let page = agent.get("https://open.spotify.com/embed/playlist/37i9dQZF1DXcBWIGoYBM5M").call().unwrap().body_mut().read_to_string().unwrap();
        let list = widget(&page, "u").unwrap();
        assert!(list.tracks.len() > 20 && list.tracks.iter().all(|t| t.uri.starts_with("spotify:track:") && !t.name.is_empty() && t.ms > 0) && list.cover.starts_with("https"), "{list:?}");
        let names = similar(&agent, "https://api.deezer.com", "Daft Punk").unwrap();
        assert!(names.len() > 3, "{names:?}");
    }
}
