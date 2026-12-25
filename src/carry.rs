//! The user's own files on all of their devices: what is added on one comes to the others through the friends' server, in pieces, and leaves it again.
//! Only devices that the user has connected with a code take part, and only while friends are on.
use crate::own::{self, Taken};
use crate::{disk, friends, system};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

const PIECE: usize = 1 << 20; // as in the server
const LARGEST: u64 = 50 << 20;

/// A file that the server was told of: what it is known by there (nothing: it is too large), and whether it stands in the list of own files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Held { id: String, size: u64, time: u64, own: bool }
pub type Known = BTreeMap<PathBuf, Held>;
/// What the files are known by on all devices.
pub fn ids(known: &Known) -> HashMap<PathBuf, String> { known.iter().filter(|(_, h)| !h.id.is_empty()).map(|(f, h)| (f.clone(), h.id.clone())).collect() }

fn hex(hash: &[u8]) -> String { hash[..16].iter().map(|b| format!("{b:02x}")).collect() }
fn stamp(file: &Path) -> Option<(u64, u64)> {
    let about = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    Some((about.len(), about.modified().ok()?.duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())))
}

/// Brings `known` up to date: what is new for the server, and what is gone.
fn compare(known: &mut Known, files: &BTreeMap<PathBuf, bool>) -> (BTreeMap<String, (String, u64)>, Vec<String>) {
    let mut have = BTreeMap::new();
    for (file, own) in files {
        let Some((size, time)) = stamp(file) else { continue };
        if let Some(old) = known.get_mut(file) && (old.size, old.time) == (size, time) { old.own = *own; continue; }
        let id = if size == 0 || size > LARGEST { String::new() } else { let Ok(bytes) = std::fs::read(file) else { continue }; hex(&system::sha256(&bytes)) };
        if !id.is_empty() { have.insert(id.clone(), (file.file_name().unwrap_or_default().to_string_lossy().into_owned(), size)); }
        known.insert(file.clone(), Held { id, size, time, own: *own });
    }
    let lost: Vec<PathBuf> = known.iter().filter(|(f, h)| (h.own && !files.contains_key(*f)) || !f.is_file()).map(|(f, _)| f.clone()).collect();
    let lost: BTreeSet<String> = lost.iter().filter_map(|f| known.remove(f)).map(|h| h.id).filter(|id| !id.is_empty()).collect();
    (have, lost.into_iter().filter(|id| !known.values().any(|h| h.id == *id)).collect())
}

/// A name that comes from elsewhere, so that it is surely only the name of a song.
fn harmless(name: &str) -> Option<String> {
    let name: String = name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let (stem, ending) = name.rsplit_once('.')?;
    let stem: String = stem.trim().chars().take(120).collect();
    let device = |s: &str| { let s = s.split('.').next().unwrap_or("").trim().to_uppercase(); ["CON", "PRN", "AUX", "NUL"].contains(&s.as_str()) || (s.len() == 4 && (s.starts_with("COM") || s.starts_with("LPT"))) };
    let name = format!("{}{}.{ending}", if stem.is_empty() || stem.starts_with('.') || device(&stem) { "_" } else { "" }, stem);
    disk::is_song(Path::new(&name)).then_some(name)
}

pub struct Carrier { pub agent: ureq::Agent, pub server: String, pub key: String, pub name: String, pub cover: String }

/// What came of it. `more`: something was done and there is more to do.
#[derive(Debug, Default)]
pub struct Carried { pub known: Option<Known>, pub taken: Taken, pub more: bool }

impl Carrier {
    fn tell(&self, songs: Value) -> Option<Value> { friends::ask(&self.agent, &self.server, &json!({ "key": self.key, "name": self.name, "cover": self.cover, "songs": songs })).map(|mut a| a["songs"].take()).filter(|s| s.is_object()) }

    /// Tells what is here, gives what is wanted, and fetches what is new. `folder`: where the new files go.
    pub fn go(&self, mut known: Known, files: &BTreeMap<PathBuf, bool>, folder: &Path, now: u64, keep: impl Fn(&str, &[u8])) -> Carried {
        let (have, gone) = compare(&mut known, files);
        let mut parts: Vec<BTreeMap<String, (String, u64)>> = vec![];
        for (n, (id, song)) in have.into_iter().enumerate() { if n % 200 == 0 { parts.push(BTreeMap::new()); } parts.last_mut().unwrap().insert(id, song); }
        let mut work = None;
        for part in &parts { let Some(told) = self.tell(json!({ "have": part })) else { return Carried::default() }; work = Some(told); }
        if !gone.is_empty() || work.is_none() { let Some(told) = self.tell(json!({ "gone": gone })) else { return Carried::default() }; work = Some(told); }
        let work = work.unwrap_or_default();

        let (mut done, mut left) = (0, 0);
        for id in work["want"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let given = known.iter().find(|(_, h)| h.id == id).is_some_and(|(file, _)| self.give(id, file));
            if given { done += 1 } else { left += 1 }
        }
        let place = std::env::temp_dir().join(format!("rustify-carry-{}", std::process::id()));
        let mut came = vec![];
        for song in work["get"].as_array().into_iter().flatten() {
            let (Some(id), Some(parts)) = (song["file"].as_str(), song["parts"].as_u64()) else { continue };
            let Some(name) = harmless(song["name"].as_str().unwrap_or("")) else { self.tell(json!({ "have": { id: ["", 1] }, "gone": [id] })); continue }; // no music: not again
            match self.fetch(id, parts, &place.join(id), &name) { Some(file) => came.push((id.to_string(), file)), None => left += 1 }
        }
        let came: Vec<PathBuf> = came.into_iter().map(|(id, file)| there(folder, &id, &file).unwrap_or(file)).collect();
        let taken = own::take(folder, &came, now, keep);
        let _ = std::fs::remove_dir_all(&place);
        system::log(&format!("own files: {} told, {done} given, {} came, {left} not", parts.iter().map(BTreeMap::len).sum::<usize>(), taken.songs.len()));
        Carried { known: Some(known), more: done > 0 && left == 0, taken }
    }

    fn give(&self, id: &str, file: &Path) -> bool {
        let Ok(mut file) = std::fs::File::open(file) else { return false };
        for n in 0u64.. {
            let mut piece = Vec::with_capacity(PIECE);
            if (&mut file).take(PIECE as u64).read_to_end(&mut piece).is_err() { return false; }
            if piece.is_empty() { return n > 0; }
            if !again(|| self.agent.put(&self.server).config().timeout_global(Some(Duration::from_secs(120))).build().header("rustify-key", &self.key).header("file", id).header("part", n.to_string()).send(&piece[..]).ok().map(|a| a.status() == 200)).unwrap_or(false) { return false; }
        }
        unreachable!()
    }

    fn fetch(&self, id: &str, parts: u64, place: &Path, name: &str) -> Option<PathBuf> {
        let mut all = vec![];
        for n in 0..parts.min(LARGEST / PIECE as u64) {
            let mut answer = again(|| self.agent.get(&self.server).config().timeout_global(Some(Duration::from_secs(120))).build().header("rustify-key", &self.key).header("file", id).header("part", n.to_string()).call().ok()).filter(|a| a.status() == 200)?;
            all.append(&mut answer.body_mut().with_config().limit(PIECE as u64 + 1).read_to_vec().ok()?);
        }
        if hex(&system::sha256(&all)) != id { return None; }
        std::fs::create_dir_all(place).ok()?;
        std::fs::write(place.join(name), all).ok()?;
        Some(place.join(name))
    }
}

/// The same file may lie in the folder already, without being in the list.
fn there(folder: &Path, id: &str, file: &Path) -> Option<PathBuf> {
    let size = std::fs::metadata(file).ok()?.len();
    std::fs::read_dir(folder).ok()?.flatten().filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() == size)).map(|f| f.path()).find(|f| disk::is_song(f) && std::fs::read(f).is_ok_and(|bytes| hex(&system::sha256(&bytes)) == id))
}

/// The net may be away for a moment.
fn again<T>(mut job: impl FnMut() -> Option<T>) -> Option<T> {
    for wait in [1, 4] { if let Some(done) = job() { return Some(done); } std::thread::sleep(Duration::from_secs(wait)); }
    job()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_elsewhere_are_only_names() {
        let names = ["Ёж - Туман.mp3", "..\\..\\Start\\x.mp3", "C:x.FLAC", "con.mp3", " .mp3", "song.exe", "song", "a.b.wav"].map(harmless);
        assert_eq!(names.map(|n| n.unwrap_or_default()), ["Ёж - Туман.mp3", "_.._.._Start_x.mp3", "C_x.FLAC", "_con.mp3", "_.mp3", "", "", "a.b.wav"]);
    }

    #[test]
    fn only_what_is_new_is_told() {
        let folder = std::env::temp_dir().join(format!("rustify-carry-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str, words: &str| { let f = folder.join(name); std::fs::write(&f, words).unwrap(); f };
        let (a, b, c) = (file("a.mp3", "one"), file("b.mp3", "two"), file("c.mp3", "one"));
        let mut known = Known::new();
        let mut files = BTreeMap::from([(a.clone(), true), (b.clone(), false)]);
        let (have, gone) = compare(&mut known, &files);
        assert_eq!((have.values().cloned().collect::<BTreeSet<_>>(), gone.len()), (BTreeSet::from([("a.mp3".to_string(), 3), ("b.mp3".to_string(), 3)]), 0));
        assert_eq!(compare(&mut known, &files), Default::default());

        let id = known[&a].id.clone();
        assert_eq!(there(&folder, &id, &c).map(|f| f == a || f == c), Some(true), "it need not be fetched into another file");
        assert_eq!(there(&folder, "0", &c), None);

        files.remove(&b); // the playlist is not open now, the file is still there
        assert_eq!(compare(&mut known, &files), Default::default());
        files.remove(&a);
        files.insert(c.clone(), true); // moved: the same song under another name
        let (have, gone) = compare(&mut known, &files);
        assert_eq!((have.len(), gone.len(), known.len()), (1, 0, 2));
        files.remove(&c);
        assert_eq!(compare(&mut known, &files).1.len(), 1, "taken out of the list");
        std::fs::remove_file(&b).unwrap();
        assert_eq!((compare(&mut known, &files).1.len(), known.len()), (1, 0), "deleted");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
