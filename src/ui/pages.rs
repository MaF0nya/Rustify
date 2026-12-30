//! The pages that are not a list of tracks: home, search, an artist.
use super::*;
use crate::mixes;
use crate::assets::{Face, style};

pub(super) const HEAD: Style = style(Face::Title, 24);

/// Lays parts one below the other and draws only the ones that are seen.
pub(super) struct Flow<'a, 'b> { pub(super) ui: &'a Ui<'b>, pub(super) seen: Rect, pub(super) y: f32 }

impl Flow<'_, '_> {
    pub(super) fn sees(&self, high: f32) -> bool { self.y + high > self.seen.y && self.y < self.seen.bottom() }

    pub(super) fn head(&mut self, words: &str, style: Style) {
        let c = columns(self.ui.s);
        let high = style.size() * 1.4;
        if self.sees(high) { self.ui.d.text(words, style, rect(c.left, self.y, c.right - c.left, high), self.ui.text()); }
        self.y += high + 12.0;
    }

    /// A headline with a small button at the right end of its line.
    pub(super) fn head_with(&mut self, words: &str, press: &str, action: Action) {
        let (d, right) = (self.ui.d, columns(self.ui.s).right);
        if self.sees(34.0) {
            let area = rect(right - d.width(press, BODY) - 28.0, self.y + 1.0, d.width(press, BODY) + 28.0, 32.0);
            d.fill(area, 16.0, self.ui.text().fade(0.1));
            self.ui.glass(area, 16.0, &action);
            d.text_at(press, BODY, area, self.ui.text(), Align::Center);
            self.ui.hit(area.cut(self.seen), action);
        }
        self.head(words, HEAD);
    }

    pub(super) fn note(&mut self, words: &str) {
        let c = columns(self.ui.s);
        self.ui.d.text(words, BODY, rect(c.left, self.y, c.right - c.left, 24.0), self.ui.dim());
        self.y += 40.0;
    }

    /// Small ones, several in a line: a cover, the name, and under the mouse a button that plays it at once.
    fn tiles(&mut self, cards: &[Card]) {
        let (d, c) = (self.ui.d, columns(self.ui.s));
        let across = (((c.right - c.left) / 210.0).floor() as usize).clamp(2, 4);
        let wide = (c.right - c.left + 8.0) / across as f32 - 8.0;
        for line in cards.chunks(across) {
            if self.sees(48.0) { for (i, card) in line.iter().enumerate() {
                let area = rect(c.left + i as f32 * (wide + 8.0), self.y, wide, 48.0);
                let (open, play) = (Action::Open(card.uri.clone()), Action::PlayList(card.uri.clone()));
                let on = self.ui.on(&open).max(self.ui.on(&play));
                d.fill(area, 4.0, self.ui.text().fade(0.09));
                self.ui.glass(area, 4.0, if self.ui.on(&play) > self.ui.on(&open) { &play } else { &open });
                let cover = rect(area.x, area.y, 48.0, 48.0);
                if card.uri == LIKED { d.fill(cover, 4.0, Color([0x50, 0x38, 0xa0], 1.0)); d.icon("heart16", cover.center(), 18.0, WHITE); } else { self.ui.cover(&card.cover, cover, 4.0); }
                let name = if card.uri == LIKED { tr!("Любимые треки", "Liked Songs") } else { &card.name };
                d.text(name, BODY_BOLD, rect(area.x + 58.0, area.y, wide - 66.0 - 34.0 * on, 48.0), self.ui.text());
                self.ui.hit(area.cut(self.seen), open);
                let at = (area.right() - 24.0, area.center().1);
                if on > 0.0 { d.circle(at, 15.0, self.ui.accent().fade(on)); d.icon("play16", at, 14.0, Color(self.ui.t.sky_bottom, on)); }
                self.ui.hit(Rect::around(at, 34.0, 34.0).cut(self.seen), play);
            } }
            self.y += 56.0;
        }
        self.y += 20.0;
    }

    /// `least`: how wide a card with its gap is at least.
    pub(super) fn cards(&mut self, cards: &[Card], least: f32) {
        let (d, c) = (self.ui.d, columns(self.ui.s));
        let across = (((c.right - c.left + 16.0) / least).floor() as usize).max(2);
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

    /// `first`: the number of the first row on this page.
    pub(super) fn tracks(&mut self, tracks: &[Track], first: usize) {
        for (n, track) in tracks.iter().enumerate() {
            if self.sees(playlist::ROW) { playlist::row(self.ui, track, first + n, self.y, self.seen, &playlist::plain(self.ui.s)); }
            self.y += playlist::ROW;
        }
        self.y += 20.0;
    }
}

pub(super) fn flow(ui: &Ui, fill: impl FnOnce(&mut Flow)) {
    let seen = page_area(ui.s);
    let mut flow = Flow { ui, seen, y: TOP + 24.0 - ui.s.scroll };
    ui.d.faded(seen, 16.0, 0.0, false, || fill(&mut flow));
    ui.page_height.set(flow.y + ui.s.scroll - TOP + 16.0);
}

pub fn home(ui: &Ui) {
    let shelves = &ui.s.shelves;
    flow(ui, |f| {
        // the liked songs are always the first, also when something else was played last
        let liked = Card { uri: LIKED.into(), ..Default::default() };
        f.head(tr!("Продолжить слушать", "Keep listening"), HEAD);
        f.tiles(&std::iter::once(liked).chain(shelves.heard.iter().filter(|c| c.uri != LIKED).take(7).cloned()).collect::<Vec<_>>());
        let friends: Vec<&Friend> = ui.s.circle.all.iter().filter(|friend| friend.track.is_some()).collect();
        if !friends.is_empty() {
            f.head(tr!("Друзья слушают", "Friends listen to"), HEAD);
            for friend in friends.iter().take(4) {
                if f.sees(profile::FRIEND) { profile::row(f, friend); }
                f.y += profile::FRIEND;
            }
            f.y += 28.0;
        }
        if !shelves.artists.is_empty() {
            f.head(tr!("Миксы для тебя", "Mixes for you"), HEAD);
            let new = Card { uri: mixes::NEW.into(), name: tr!("Открытия дня", "Discoveries of the day").into(), cover: shelves.fresh.first().map_or(String::new(), |c| c.cover.clone()), ..Default::default() };
            let own = shelves.artists.iter().take(7).map(|a| Card { uri: format!("{}{}", mixes::MIX, a.uri.rsplit(':').next().unwrap_or("")), name: trf!("Микс: {}", "{} Mix", a.name), cover: a.cover.clone(), ..Default::default() });
            f.tiles(&std::iter::once(new).chain(own).collect::<Vec<_>>());
        }
        if !shelves.released.is_empty() { f.head(tr!("Новые релизы", "New releases"), HEAD); f.cards(&shelves.released, 116.0); }
        f.head(tr!("Миксы Spotify", "Spotify's mixes"), HEAD);
        if shelves.mixes.len() < 6 { f.note(tr!("Вставь в поиск ссылку на микс из Spotify, и он останется здесь", "Paste a link to a Spotify mix into the search to keep it here")); }
        if !shelves.mixes.is_empty() { f.tiles(&shelves.mixes); }
        if !shelves.fresh.is_empty() { f.head(tr!("Тебе может понравиться", "You may like"), HEAD); f.cards(&shelves.fresh, 116.0); }
        f.head_with(tr!("Плейлисты", "Playlists"), tr!("Новый плейлист", "New playlist"), Action::NewPlaylist(vec![]));
        let mut cards = vec![Card { uri: LIKED.into(), name: tr!("Любимые треки", "Liked Songs").into(), below: ui.s.me.name.clone(), ..Default::default() }];
        if let Some(own) = ui.s.lists.get(crate::own::OWN).filter(|l| !l.tracks.is_empty()) { cards.push(Card { uri: own.uri.clone(), name: own.title().into(), below: tracks(own.total), cover: own.cover.clone(), ..Default::default() }); }
        if let Some(finds) = ui.s.lists.get(FINDS).filter(|l| !l.tracks.is_empty()) { cards.push(Card { uri: finds.uri.clone(), name: finds.title().into(), below: tracks(finds.total), cover: finds.cover.clone(), ..Default::default() }); }
        cards.extend(ui.s.cards.iter().cloned());
        f.cards(&cards, 156.0);
        if shelves.closed { closed(f); }
        if !shelves.artists.is_empty() { f.head(tr!("Твои исполнители", "Your artists"), HEAD); f.cards(&shelves.artists, 116.0); }
        if !shelves.top.is_empty() { f.head(tr!("Чаще всего за месяц", "Most played this month"), HEAD); f.tracks(&shelves.top, 0); }
        if !shelves.albums.is_empty() { f.head(tr!("Альбомы", "Albums"), HEAD); f.cards(&shelves.albums, 116.0); }
        if !shelves.shows.is_empty() { f.head(tr!("Подкасты", "Podcasts"), HEAD); f.cards(&shelves.shows, 116.0); }
        if !ui.s.recent.is_empty() { f.head(tr!("Недавно играло", "Recently played"), HEAD); f.tracks(&ui.s.recent, shelves.top.len()); }
    });
}

/// The sign-in is an older one: it does not allow to see what is played most.
pub(super) fn closed(f: &mut Flow) {
    f.head(tr!("Любимые исполнители и треки", "Your top artists and songs"), HEAD);
    f.note(tr!("Чтобы показать их и собрать миксы, войди один раз снова", "To see them and get mixes, log in once more"));
    let (words, left) = (tr!("Войти", "Log in"), columns(f.ui.s).left);
    if f.y > f.seen.y { front::pill(f.ui, words, left + f.ui.d.width(words, BODY_BOLD) + 40.0, f.y, true, Action::SignIn); }
    f.y += 64.0;
}

pub fn search(ui: &Ui) {
    let found = &ui.s.found;
    flow(ui, |f| {
        if let Some(list) = &ui.s.add_to { f.head(&trf!("Добавить в «{}»", "Add to \"{}\"", list.name), HEAD); }
        let typed = ui.s.typed(Field::Search).trim();
        if !typed.is_empty() && found.words != typed && (found.words.is_empty() || ui.s.unfound) {
            if ui.s.unfound && let Some(words) = limit(ui.s) { return f.note(&words); }
            return f.note(if ui.s.unfound { tr!("Поиск не ответил, нажми Enter, чтобы повторить", "The search didn't answer, press Enter to try again") } else { tr!("Ищу…", "Searching…") });
        }
        if found.words.is_empty() && !ui.s.opened.is_empty() { return opened(f); }
        if found.words.is_empty() { return f.note(tr!("Введи название, исполнителя или альбом в поле сверху", "Type a title, artist or album in the field above")); }
        if found.tracks.is_empty() && found.albums.is_empty() && found.playlists.is_empty() && found.shows.is_empty() && found.artists.is_empty() { return f.note(&trf!("По запросу «{}» ничего нет", "Nothing found for \"{}\"", found.words)); }
        if ui.s.add_to.is_some() { return f.tracks(&found.tracks, 0); }
        kinds(f);
        let only = ui.s.only;
        if only <= 1 {
            if only == 0 { f.head(tr!("Треки", "Tracks"), HEAD); }
            f.tracks(&found.tracks, 0);
        }
        for (kind, (words, cards)) in (2..).zip([(tr!("Исполнители", "Artists"), &found.artists), (tr!("Альбомы", "Albums"), &found.albums), (tr!("Плейлисты", "Playlists"), &found.playlists), (tr!("Подкасты", "Podcasts"), &found.shows)]) { if (only == 0 || only == kind) && !cards.is_empty() { f.head(words, HEAD); f.cards(cards, 156.0); } }
        if only > 0 && found.more[only - 1] > 0 {
            let words = if ui.s.seeking { tr!("Загружаю…", "Loading…") } else { tr!("Показать ещё", "Show more") };
            if f.sees(36.0) { profile::pill(f, words, columns(ui.s).left, f.y, false, Action::MoreFound); }
            f.y += 52.0;
        }
    });
}

/// Above the results: all of them, or one kind alone.
fn kinds(f: &mut Flow) {
    let (d, c) = (f.ui.d, columns(f.ui.s));
    let mut x = c.left;
    for (kind, words) in [tr!("Всё", "All"), tr!("Треки", "Songs"), tr!("Исполнители", "Artists"), tr!("Альбомы", "Albums"), tr!("Плейлисты", "Playlists"), tr!("Подкасты", "Podcasts")].into_iter().enumerate() {
        let wide = d.width(words, BODY) + 24.0;
        if x + wide > c.right && x > c.left { (x, f.y) = (c.left, f.y + 39.0); }
        let (area, open, action) = (rect(x, f.y, wide, 32.0), f.ui.s.only == kind, Action::Only(kind));
        if f.sees(32.0) {
            d.fill(area, 16.0, if open { f.ui.accent() } else { f.ui.text().fade(0.1) });
            if open { f.ui.bright_glass(area, 16.0, &action); } else { f.ui.glass(area, 16.0, &action); }
            d.text_at(words, BODY, area, if open { BLACK } else { f.ui.text() }, Align::Center);
            f.ui.hit(area.cut(f.seen), action);
        }
        x += wide + 7.0;
    }
    f.y += 48.0;
}

/// The empty search page: what was opened or played from the search before, the newest first.
fn opened(f: &mut Flow) {
    let (d, c) = (f.ui.d, columns(f.ui.s));
    f.head(tr!("Недавние поиски", "Recent searches"), HEAD);
    for one in &f.ui.s.opened {
        let card = &one.card;
        if f.sees(56.0) {
            let (area, action) = (rect(c.left, f.y, c.right - c.left, 56.0), Action::Recent(card.uri.clone()));
            f.ui.glass(area, 6.0, &action);
            f.ui.cover(&card.cover, rect(area.x + 8.0, area.y + 8.0, 40.0, 40.0), if card.round { 20.0 } else { 4.0 });
            let kind = match card.uri.split(':').nth(1) { Some("track") => tr!("Трек", "Song"), Some("album") => tr!("Альбом", "Album"), Some("artist") => tr!("Исполнитель", "Artist"), Some("show") => tr!("Подкаст", "Podcast"), _ => tr!("Плейлист", "Playlist") };
            let below = if card.below.is_empty() { kind.to_string() } else { format!("{kind} • {}", card.below) };
            d.text(&card.name, NAME, rect(area.x + 60.0, area.y + 8.0, area.w - 104.0, 22.0), f.ui.text());
            d.text(&below, BODY, rect(area.x + 60.0, area.y + 30.0, area.w - 104.0, 20.0), f.ui.dim());
            f.ui.hit(area.cut(f.seen), action);
            // over the row, so that the cross is pressed and not the row
            if f.y + 44.0 <= f.seen.bottom() && f.y + 12.0 >= f.seen.y { f.ui.button("cross16", (area.right() - 22.0, area.y + 28.0), 14.0, 32.0, f.ui.dim(), Action::Unrecent(card.uri.clone())); }
        }
        f.y += 60.0;
    }
    f.y += 12.0;
    let words = tr!("Очистить недавние", "Clear recent searches");
    if f.sees(32.0) { front::pill(f.ui, words, c.left + d.width(words, BODY_BOLD) + 40.0, f.y, true, Action::ForgetRecent); }
    f.y += 48.0;
}

/// In the place of a page whose contents are not there.
/// Why nothing comes, when that is because of Spotify's limit.
fn limit(state: &State) -> Option<String> { Some(crate::web_api::ApiError::Quota(state.limit?.checked_duration_since(std::time::Instant::now())?).to_string()) }
pub fn absent(ui: &Ui) {
    let words = if ui.s.busy { tr!("Загружаю…", "Loading…").to_string() } else { limit(ui.s).unwrap_or(tr!("Страница не загрузилась", "The page didn't load").into()) };
    flow(ui, |f| f.note(&words));
}

pub fn artist(ui: &Ui, uri: &str) {
    let Some((card, albums)) = ui.s.artists.get(uri) else { return absent(ui) };
    flow(ui, |f| {
        f.head(&card.name, style(Face::Heavy, 32));
        let kept = ui.s.is_kept(uri);
        let (words, action) = if ui.s.renew { (tr!("Войти снова, чтобы подписаться", "Log in again to follow"), Action::SignIn) } else { (if kept { tr!("В подписках", "Following") } else { tr!("Подписаться", "Follow") }, Action::Keep(uri.into())) };
        let right = profile::pill(f, words, columns(ui.s).left, f.y, !kept, action);
        if let Some(id) = uri.strip_prefix("spotify:artist:") {
            let right = profile::pill(f, tr!("Радио", "Radio"), right + 8.0, f.y, false, Action::Open(format!("{}{id}+", crate::mixes::MIX)));
            let words = if ui.s.blocked.iter().any(|b| b == uri) { tr!("Снова включать", "Play again") } else { tr!("Не включать", "Don't play") };
            profile::pill(f, words, right + 8.0, f.y, false, Action::Block(uri.into()));
        }
        f.y += 60.0;
        f.head(tr!("Альбомы и синглы", "Albums and singles"), HEAD);
        f.cards(albums, 156.0);
    });
}
