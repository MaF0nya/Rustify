//! Songs that lie on this computer as files: Soloist plays only what Spotify has, so the client plays these itself.
use crate::model::Track;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::*;
use windows::Storage::StorageFile;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, FOLDERID_Music, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{GUID, HSTRING, Result};

pub struct FileSound(MediaPlayer);

/// Spotify's volume, measured: 50 dB from 100 down to 10, from there straight to silence. A file has to be as loud as a song.
pub fn loudness(volume: u8) -> f64 {
    let v = volume as f64 / 100.0;
    10f64.powf(2.5 * (v.max(0.1) - 1.0)) * (v * 10.0).min(1.0)
}

fn span(ms: u32) -> TimeSpan { TimeSpan { Duration: ms as i64 * 10_000 } }

impl FileSound {
    /// Plays the file from `ms` on; `done` is told whether it came to its end (true) or could not be played.
    pub fn start(file: &Path, ms: u32, volume: u8, done: impl Fn(bool) + Send + Sync + Clone + 'static) -> Result<FileSound> {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?;
        let sound = FileSound(MediaPlayer::new()?);
        sound.0.CommandManager()?.SetIsEnabled(false)?; // the client has its own card in Windows
        sound.0.SetAudioCategory(MediaPlayerAudioCategory::Media)?;
        sound.volume(volume);
        let failed = done.clone();
        sound.0.MediaEnded(&TypedEventHandler::new(move |_, _| { done(true); Ok(()) }))?;
        sound.0.MediaFailed(&TypedEventHandler::new(move |_, _| { failed(false); Ok(()) }))?;
        sound.0.SetSource(&MediaSource::CreateFromStorageFile(&file)?)?;
        sound.seek(ms);
        sound.0.Play()?;
        Ok(sound)
    }
    pub fn play(&self) { let _ = self.0.Play(); }
    pub fn pause(&self) { let _ = self.0.Pause(); }
    pub fn seek(&self, ms: u32) { let _ = self.0.PlaybackSession().and_then(|s| s.SetPosition(span(ms))); }
    pub fn volume(&self, volume: u8) { let _ = self.0.SetVolume(loudness(volume)); }
    /// Where it is, once it plays.
    pub fn position(&self) -> Option<u32> {
        let session = self.0.PlaybackSession().ok()?;
        (session.PlaybackState().ok()? == MediaPlaybackState::Playing).then(|| session.Position().ok().map(|p| (p.Duration / 10_000) as u32))?
    }
}
impl Drop for FileSound { fn drop(&mut self) { let _ = self.0.Close(); } }

/// The folders where Spotify looks for files too: "Music" and "Downloads".
pub fn folders() -> Vec<PathBuf> {
    if cfg!(feature = "demo") && let Ok(trial) = std::env::var("RUSTIFY_MUSIC") { return vec![trial.into()]; } // a trial copy leaves the real music alone
    [FOLDERID_Music, FOLDERID_Downloads].iter().filter_map(known).collect()
}
/// A folder of this user, wherever Windows has it.
pub fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text.map(PathBuf::from)
    }
}

pub fn is_song(path: &Path) -> bool { path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["mp3", "m4a", "mp4", "aac", "flac", "wav", "ogg", "opus", "wma"].contains(&e.to_lowercase().as_str())) }

pub fn collect(folder: &Path, songs: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let (Ok(kind), path) = (entry.file_type(), entry.path()) else { continue };
        if kind.is_dir() { collect(&path, songs); }
        else if is_song(&path) { songs.push(path); }
    }
}

fn same(a: &str, b: &str) -> bool { a.trim().to_lowercase() == b.trim().to_lowercase() }

/// Spotify names a file by its tags, and by the name of the file when it has none.
fn named_like(track: &Track, file: &Path) -> bool {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    same(&name, &track.name) || same(&name, &format!("{} - {}", track.artist_names(), track.name))
}
fn tagged_like(track: &Track, file: &Path) -> bool {
    let tags = || StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?.Properties()?.GetMusicPropertiesAsync()?.join();
    tags().is_ok_and(|t| t.Title().is_ok_and(|title| same(&title.to_string(), &track.name)) && (track.artists.is_empty() || t.Artist().is_ok_and(|artist| same(&artist.to_string(), &track.artist_names()))))
}

/// The files of these tracks, by the address of the track.
pub fn find(tracks: &[Track]) -> HashMap<String, PathBuf> { find_in(&folders(), tracks) }

fn find_in(folders: &[PathBuf], tracks: &[Track]) -> HashMap<String, PathBuf> {
    let mut songs = vec![];
    for folder in folders { collect(folder, &mut songs); }
    tracks.iter().filter_map(|t| Some((t.uri.clone(), songs.iter().find(|f| named_like(t, f)).or_else(|| songs.iter().find(|f| tagged_like(t, f)))?.clone()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Named;

    /// The tags of an mp3 file (ID3 2.3).
    fn mp3(title: &str, artist: &str) -> Vec<u8> {
        let frame = |name: &[u8], text: &str| [name, &(text.len() as u32 + 1).to_be_bytes(), &[0; 3], text.as_bytes()].concat();
        let frames = [frame(b"TIT2", title), frame(b"TPE1", artist), vec![0; 64]].concat();
        [&b"ID3\x03\0\0\0\0"[..], &[(frames.len() >> 7) as u8, (frames.len() & 127) as u8], &frames, &[&[0xff, 0xfb, 0x90, 0x00][..], &[0; 413]].concat().repeat(20)].concat()
    }

    #[test]
    fn files_of_tracks_are_found() {
        let folder = std::env::temp_dir().join(format!("rustify-disk-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("deep")).unwrap();
        for (name, bytes) in [("closer to her .MP3", vec![]), ("Ёж - Туман.mp3", vec![]), ("deep/track01.mp3", mp3("Real name", "Somebody")), ("closer to her.txt", vec![])] { std::fs::write(folder.join(name), bytes).unwrap(); }
        let t = |uri: &str, name: &str, artist: &str| Track { uri: uri.into(), name: name.into(), artists: if artist.is_empty() { vec![] } else { vec![Named { name: artist.into(), uri: String::new() }] }, ..Default::default() };
        let found = find_in(&[folder.clone()], &[t("1", "Closer to her", ""), t("2", "туман", "ёж"), t("3", "Real name", "Somebody"), t("4", "Real name", "Another"), t("5", "gone", "")]);
        let mut names: Vec<String> = found.iter().map(|(uri, file)| format!("{uri} {}", file.file_name().unwrap().to_string_lossy())).collect();
        names.sort();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(names, ["1 closer to her .MP3", "2 Ёж - Туман.mp3", "3 track01.mp3"]);
    }

    #[test]
    fn as_loud_as_spotify() {
        assert_eq!((loudness(0), loudness(100)), (0.0, 1.0));
        // what came out of the sound card with a song of Spotify, at these volumes
        for (volume, heard) in [(4, 0.00100), (12, 0.00280), (20, 0.00444), (29, 0.00746), (39, 0.01327), (49, 0.02359)] {
            assert!((loudness(volume) * 0.444 / heard - 1.0).abs() < 0.06, "{volume}: {}", loudness(volume) * 0.444);
        }
    }

    /// Without sound: the volume is 0.
    #[test]
    #[ignore = "needs a sound device"]
    fn a_file_plays_from_the_middle_to_its_end() {
        let file = std::env::temp_dir().join(format!("rustify-disk-{}.wav", std::process::id()));
        let chunk = |name: &[u8], body: &[u8]| [name, &(body.len() as u32).to_le_bytes(), body].concat();
        let format = [1u32 << 16 | 1, 8000, 16000, 16 << 16 | 2].map(u32::to_le_bytes).concat(); // a second of silence
        std::fs::write(&file, chunk(b"RIFF", &[b"WAVE".to_vec(), chunk(b"fmt ", &format), chunk(b"data", &[0; 16000])].concat())).unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let begin = std::time::Instant::now();
        let sound = FileSound::start(&file, 500, 0, move |ended| { let _ = tell.send(ended); }).unwrap();
        let mut seen = None;
        while seen.is_none() && begin.elapsed().as_secs() < 5 { seen = sound.position(); }
        assert!((500..700).contains(&seen.unwrap()), "{seen:?}");
        assert_eq!(told.recv_timeout(std::time::Duration::from_secs(5)), Ok(true));
        drop(sound);
        std::fs::remove_file(&file).unwrap();
    }
}
