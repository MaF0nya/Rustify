//! The pages that are not a list of tracks: home, search, an artist.
use super::*;
use crate::assets::{Face, style};

const HEAD: Style = style(Face::Title, 24);

/// Lays parts one below the other and draws only the ones that are seen.
struct Flow<'a, 'b> { ui: &'a Ui<'b>, seen: Rect, y: f32 }

impl Flow<'_, '_> {
    fn sees(&self, high: f32) -> bool { self.y + high > self.seen.y && self.y < self.seen.bottom() }

    fn head(&mut self, words: &str, style: Style) {
        let c = columns(self.ui.s);
        let high = style.size() * 1.4;
        if self.sees(high) { self.ui.d.text(words, style, rect(c.left, self.y, c.right - c.left, high), self.ui.text()); }
        self.y += high + 12.0;
    }

    fn note(&mut self, words: &str) {
        let c = columns(self.ui.s);
        self.ui.d.text(words, BODY, rect(c.left, self.y, c.right - c.left, 24.0), self.ui.dim());
        self.y += 40.0;
    }

    fn cards(&mut self, cards: &[Card]) {
        let (d, c) = (self.ui.d, columns(self.ui.s));
        let across = (((c.right - c.left + 16.0) / 156.0).floor() as usize).max(2);
        let wide = (c.right - c.left + 16.0) / across as f32 - 16.0;
        let high = wide + 8.0 + 22.0 + 20.0 + 18.0;
        for line in cards.chunks(across) {
            if self.sees(high) {
                for (i, card) in line.iter().enumerate() {
                    let area = rect(c.left + i as f32 * (wide + 16.0), self.y, wide, wide + 50.0);
                    let action = Action::Open(card.uri.clone());
                    let on = self.ui.on(&action);
                    if on > 0.0 { d.fill(area.grow(8.0), 6.0, self.ui.text().fade(0.08 * on)); }
                    let cover = rect(area.x, area.y, wide, wide);
                    if card.uri == LIKED { d.fill(cover, 4.0, Color([0x50, 0x38, 0xa0], 1.0)); d.icon("heart24", cover.center(), 56.0, WHITE); }
                    else { self.ui.cover(&card.cover, cover, if card.round { wide / 2.0 } else { 4.0 }); }
                    d.text(&card.name, NAME, rect(area.x, area.y + wide + 8.0, wide, 22.0), self.ui.text());
                    let below = match (card.year.as_str(), card.below.as_str()) { ("", b) => b.to_string(), (y, "") => y.to_string(), (y, b) => format!("{y} • {b}") };
                    d.text(&below, BODY, rect(area.x, area.y + wide + 30.0, wide, 20.0), self.ui.dim());
                    self.ui.hit(area.cut(self.seen), action);
                }
            }
            self.y += high;
        }
        self.y += 8.0;
    }

    fn tracks(&mut self, tracks: &[Track]) {
        for (n, track) in tracks.iter().enumerate() {
            if self.sees(playlist::ROW) { playlist::row(self.ui, track, n, self.y, self.seen, &playlist::plain(self.ui.s)); }
            self.y += playlist::ROW;
        }
        self.y += 20.0;
    }
}

fn flow(ui: &Ui, fill: impl FnOnce(&mut Flow)) {
    let seen = page_area(ui.s);
    let mut flow = Flow { ui, seen, y: TOP + 24.0 - ui.s.scroll };
    ui.d.faded(seen, 16.0, 0.0, false, || fill(&mut flow));
    ui.page_height.set(flow.y + ui.s.scroll - TOP + 16.0);
}

pub fn home(ui: &Ui) {
    flow(ui, |f| {
        f.head(tr!("Плейлисты", "Playlists"), HEAD);
        let mut cards = vec![Card { uri: LIKED.into(), name: tr!("Любимые треки", "Liked Songs").into(), below: ui.s.me.name.clone(), ..Default::default() }];
        if let Some(own) = ui.s.lists.get(crate::own::OWN).filter(|l| !l.tracks.is_empty()) { cards.push(Card { uri: own.uri.clone(), name: own.title().into(), below: tracks(own.total), cover: own.cover.clone(), ..Default::default() }); }
        cards.extend(ui.s.cards.iter().cloned());
        f.cards(&cards);
        if !ui.s.recent.is_empty() { f.head(tr!("Недавно играло", "Recently played"), HEAD); f.tracks(&ui.s.recent); }
    });
}

pub fn search(ui: &Ui) {
    let found = &ui.s.found;
    flow(ui, |f| {
        if let Some(list) = &ui.s.add_to { f.head(&trf!("Добавить в «{}»", "Add to \"{}\"", list.name), HEAD); }
        if found.words.is_empty() { return f.note(tr!("Введи название, исполнителя или альбом в поле сверху", "Type a title, artist or album in the field above")); }
        if found.tracks.is_empty() && found.albums.is_empty() && found.playlists.is_empty() { return f.note(&trf!("По запросу «{}» ничего нет", "Nothing found for \"{}\"", found.words)); }
        if ui.s.add_to.is_none() { f.head(tr!("Треки", "Tracks"), HEAD); }
        f.tracks(&found.tracks);
        if ui.s.add_to.is_some() { return; }
        for (words, cards) in [(tr!("Исполнители", "Artists"), &found.artists), (tr!("Альбомы", "Albums"), &found.albums), (tr!("Плейлисты", "Playlists"), &found.playlists)] { if !cards.is_empty() { f.head(words, HEAD); f.cards(cards); } }
    });
}

pub fn artist(ui: &Ui, uri: &str) {
    let Some((card, albums)) = ui.s.artists.get(uri) else { return };
    flow(ui, |f| {
        f.head(&card.name, style(Face::Heavy, 32));
        f.head(tr!("Альбомы и синглы", "Albums and singles"), HEAD);
        f.cards(albums);
    });
}
