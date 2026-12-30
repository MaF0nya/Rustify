//! Counts what is listened to here. What plays on the phone is not heard by this Rustify and not counted.
use super::*;
use crate::stats::{self, Spell};

impl App {
    /// With every tick of the clock.
    pub(super) fn count(&mut self, track: &Track, at: u32) {
        if self.demo.is_some() { return; }
        let here = self.state.now.playing && self.state.away.is_none() && self.start_uri.is_none() && (self.active || self.file.is_some());
        if self.spell.as_mut().is_some_and(|s| s.goes(&track.uri, at, here)) { return; }
        self.count_up();
        if here && !track.name.is_empty() {
            self.spell = Some(Spell::new(track, at));
            self.finding = self.playing_list().is_some_and(|(list, _)| list.uri != FINDS && crate::mixes::is_shown_otherwise(&list.uri) && list.tracks.iter().any(|t| t.uri == track.uri));
        }
    }
    /// The song is over, or the program ends.
    pub(super) fn count_up(&mut self) {
        let Some(mut entry) = self.spell.take().and_then(|s| s.entry()) else { return };
        // the pieces that the user has cut out are not missed
        let cut: u32 = self.store.read::<Vec<(u32, u32)>>("cuts", &entry.track.uri).unwrap_or_default().iter().map(|(from, to)| to.saturating_sub(*from)).sum();
        entry.counts |= cut > 0 && stats::most(entry.ms + cut, entry.track.ms);
        stats::add(&self.store.folder, &entry);
        if self.finding && liked_it(entry.track.ms, entry.ms, stats::plays(&entry.track.uri)) {
            self.load_liked();
            if !self.liked.as_ref().and_then(|l| l.1.as_ref()).is_some_and(|all| all.contains(&entry.track.uri)) { self.state.find(&mut self.finds, &entry.track, &crate::own::date(entry.at)); }
            self.keep_finds();
        }
        if self.state.page == Page::Profile { self.sum_up(); }
    }
    pub(super) fn sum_up(&self) {
        let (folder, post, span) = (self.store.folder.clone(), self.post.clone(), self.state.counted_span);
        self.writer.run(move || post.send(Event::Counted(span, stats::summary(&folder, span, sky::now_ms() as u64 / 1000))));
    }
}
