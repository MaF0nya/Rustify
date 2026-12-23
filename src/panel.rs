//! The player in Windows itself: media keys, the card beside the volume, the lock screen.
use crate::model::*;
use crate::work::{Event, Post};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::*;
use windows::Storage::Streams::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Ref, Result, factory};

pub enum Press { Play, Pause, Next, Previous, Seek(u32), Shuffle(bool), Repeat(Repeat) }

pub struct Panel { controls: SystemMediaTransportControls, on: Option<bool>, playing: Option<bool>, song: (String, bool), position: Option<Position>, options: Option<(bool, Repeat)> }

impl Panel {
    pub fn new(window: HWND, post: &Post) -> Result<Panel> {
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window)? };
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        let to = post.clone();
        controls.ButtonPressed(&TypedEventHandler::new(move |_, press: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            to.send(Event::Press(match press.ok()?.Button()? {
                SystemMediaTransportControlsButton::Play => Press::Play,
                SystemMediaTransportControlsButton::Pause | SystemMediaTransportControlsButton::Stop => Press::Pause,
                SystemMediaTransportControlsButton::Next => Press::Next,
                SystemMediaTransportControlsButton::Previous => Press::Previous,
                _ => return Ok(()),
            }));
            Ok(())
        }))?;
        let to = post.clone();
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, wish: Ref<PlaybackPositionChangeRequestedEventArgs>| { to.send(Event::Press(Press::Seek((wish.ok()?.RequestedPlaybackPosition()?.Duration / 10_000).max(0) as u32))); Ok(()) }))?;
        let to = post.clone();
        controls.ShuffleEnabledChangeRequested(&TypedEventHandler::new(move |_, wish: Ref<ShuffleEnabledChangeRequestedEventArgs>| { to.send(Event::Press(Press::Shuffle(wish.ok()?.RequestedShuffleEnabled()?))); Ok(()) }))?;
        let to = post.clone();
        controls.AutoRepeatModeChangeRequested(&TypedEventHandler::new(move |_, wish: Ref<AutoRepeatModeChangeRequestedEventArgs>| {
            to.send(Event::Press(Press::Repeat(match wish.ok()?.RequestedAutoRepeatMode()? { MediaPlaybackAutoRepeatMode::Track => Repeat::Track, MediaPlaybackAutoRepeatMode::List => Repeat::Context, _ => Repeat::Off })));
            Ok(())
        }))?;
        Ok(Panel { controls, on: None, playing: None, song: Default::default(), position: None, options: None })
    }

    /// Tells Windows what has changed. There is no card while another device plays.
    pub fn show(&mut self, now: &Now, active: bool, cover: impl FnOnce(&str) -> Option<Vec<u8>>, has_cover: bool) -> Result<()> {
        let track = now.track.as_ref().filter(|_| active);
        if self.on != Some(track.is_some()) { self.on = Some(track.is_some()); self.controls.SetIsEnabled(track.is_some())?; }
        let Some(track) = track else { return Ok(()) };
        if self.song != (track.uri.clone(), has_cover) {
            self.song = (track.uri.clone(), has_cover);
            let card = self.controls.DisplayUpdater()?;
            card.SetType(MediaPlaybackType::Music)?;
            let words = card.MusicProperties()?;
            words.SetTitle(&HSTRING::from(&track.name))?;
            words.SetArtist(&HSTRING::from(track.artist_names()))?;
            words.SetAlbumTitle(&HSTRING::from(&track.album.name))?;
            words.SetTrackNumber(!track.local as u32)?; // as in Spotify only files have none: the radio mod for GTA VI tells them apart by it
            match cover(&track.cover_large) { Some(bytes) => card.SetThumbnail(&picture(&bytes)?)?, None => card.SetThumbnail(None)? }
            card.Update()?;
            self.position = None;
        }
        if self.playing != Some(now.playing) { self.playing = Some(now.playing); self.controls.SetPlaybackStatus(if now.playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?; }
        if self.options != Some((now.shuffle, now.repeat)) {
            self.options = Some((now.shuffle, now.repeat));
            self.controls.SetShuffleEnabled(now.shuffle)?;
            self.controls.SetAutoRepeatMode(match now.repeat { Repeat::Off => MediaPlaybackAutoRepeatMode::None, Repeat::Context => MediaPlaybackAutoRepeatMode::List, Repeat::Track => MediaPlaybackAutoRepeatMode::Track })?;
        }
        if self.position.as_ref() != Some(&now.position) {
            self.position = Some(now.position.clone());
            let times = SystemMediaTransportControlsTimelineProperties::new()?;
            let span = |ms: u32| TimeSpan { Duration: ms as i64 * 10_000 };
            times.SetEndTime(span(track.ms))?;
            times.SetMaxSeekTime(span(track.ms))?;
            times.SetPosition(span(now.position.now(sky::now_ms() as u64, track.ms)))?;
            self.controls.UpdateTimelineProperties(&times)?;
        }
        Ok(())
    }
}

fn picture(bytes: &[u8]) -> Result<RandomAccessStreamReference> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}
