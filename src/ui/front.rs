//! What lies over the pages: menus, the window for the name of a playlist, the short message, the first sign-in.
use super::*;

const SHADOW: f32 = 8.0; // around a menu

pub fn menu_area(state: &State, assets: &Assets, menu: &Menu) -> Rect {
    let ticks = menu.items.iter().any(|i| i.on);
    let wide = menu.items.iter().map(|i| assets.width(&i.words, BODY)).fold(120.0, f32::max).min(320.0) + 62.0 + if ticks { 24.0 } else { 0.0 };
    let high = menu.items.len() as f32 * 40.0 + 8.0;
    rect(menu.at.0.min(state.width - wide - 8.0).max(8.0), menu.at.1.min(state.height - high - 8.0).max(8.0), wide, high).grow(SHADOW)
}

pub fn menu(ui: &Ui, menu: &Menu) {
    let d = ui.d;
    let ticks = menu.items.iter().any(|i| i.on);
    let area = menu_area(ui.s, d.assets, menu).grow(-SHADOW);
    let wide = area.w;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::CloseMenu);
    for i in 1..=4 { d.fill(area.grow(i as f32 * 2.0), 6.0 + i as f32 * 2.0, BLACK.fade(0.12)); }
    d.fill(area, 6.0, ui.t.card.into());
    for (i, item) in menu.items.iter().enumerate() {
        let line = rect(area.x + 4.0, area.y + 4.0 + i as f32 * 40.0, wide - 8.0, 40.0);
        let on = if item.action == Action::Nothing { 0.0 } else { ui.on(&item.action) };
        if item.action != Action::Nothing { ui.glass(line, 4.0, &item.action); }
        let color = if item.action == Action::Nothing { ui.dim() } else { ui.text() };
        if !item.icon.is_empty() { d.icon(item.icon, (line.x + 20.0, line.center().1), 16.0, ui.dim().mix(ui.text(), on)); }
        let left = if menu.items.iter().any(|i| matches!(i.action, Action::Column(_))) { 14.0 } else { 40.0 };
        d.text(&item.words, BODY, rect(line.x + left, line.y, wide - 60.0 - if ticks { 24.0 } else { 0.0 }, 40.0), color);
        if let Action::Column(_) = item.action {
            let place = Rect::around((line.right() - 20.0, line.center().1), 16.0, 16.0);
            if item.on { d.fill(place, 3.0, ui.accent()); d.icon("check16", place.center(), 10.0, ui.t.card.into()); } else { d.fill(place, 3.0, BLACK.fade(0.4)); d.border(place, 3.0, 1.0, ui.dim()); }
        }
        else if item.on { d.icon("check16", (line.right() - 18.0, line.center().1), 16.0, ui.accent()); }
        ui.hit(line, item.action.clone());
    }
}

/// One line at the bottom of the window.
pub fn message_area(state: &State, assets: &Assets) -> Rect {
    let room = if state.mini || state.cinema { state.width } else { columns(state).side - 16.0 };
    let wide = (assets.width(&state.message, BODY) + 36.0).min(room - 32.0);
    rect((room - wide) / 2.0 + 8.0, if state.cinema { 14.0 } else { state.height - 64.0 - if has_bar(state) { 52.0 } else { 0.0 } - if away(state).is_some() { 48.0 } else { 0.0 } }, wide, 40.0)
}

pub fn message(ui: &Ui) {
    let area = message_area(ui.s, ui.d.assets);
    let wide = area.w;
    ui.d.fill(area, 8.0, ui.accent());
    ui.d.text(&ui.s.message, BODY, rect(area.x + 16.0, area.y, wide - 32.0, 40.0), BLACK);
    ui.hit(area, Action::Nothing);
}

/// Whether something lies over the whole window.
fn covered(state: &State) -> bool { state.dialog || state.ask_update || state.editing.is_some() || state.finder.is_some() || state.cutter.as_ref().is_some_and(|c| c.open) }

/// What can be done with several chosen songs.
pub fn has_bar(state: &State) -> bool { !state.mini && !state.cinema && !covered(state) && (state.chosen.len() > 1 || state.doubles) }
pub fn bar_area(state: &State) -> Rect { let room = columns(state).side - 16.0; let wide = 440.0f32.min(room - 32.0); rect((room - wide) / 2.0 + 8.0, state.height - 68.0, wide, 48.0) }

pub fn bar(ui: &Ui) {
    let (d, area) = (ui.d, bar_area(ui.s));
    d.fill(area, 24.0, ui.t.card.into());
    d.border(area, 24.0, 1.0, ui.text().fade(0.12));
    ui.hit(area, Action::Nothing);
    let count = ui.s.chosen.len();
    let words = if ui.s.doubles { trf!("Лишних копий: {count}", "Duplicates: {count}") } else { trf!("Выбрано: {count}", "Selected: {count}") };
    let y = area.center().1;
    let mut x = area.right() - 28.0;
    let mut put = |icon: &str, action: Action| { ui.button(icon, (x, y), 16.0, 40.0, ui.dim(), action); x -= 44.0; };
    put("cross16", Action::ChooseNone);
    if ui.s.can_edit() && count > 0 { put("trash16", Action::RemoveChosen); }
    if !ui.s.doubles { put("addto16", Action::PickPlaylist(vec![])); put("addqueue16", Action::Enqueue(vec![])); }
    d.text(&words, BODY_BOLD, rect(area.x + 24.0, area.y, x - area.x, area.h), ui.text());
}

/// Whether the way to the song that plays is offered, and on which side it is.
pub fn away(state: &State) -> Option<bool> { state.away().filter(|_| !covered(state) && state.carry.is_none() && !state.doubles) }
fn to_song() -> &'static str { tr!("К текущему треку", "To the current track") }
pub fn away_area(state: &State, assets: &Assets) -> Rect {
    let (room, wide) = (columns(state).side - 16.0, assets.width(to_song(), BODY_BOLD) + 58.0);
    rect((room - wide) / 2.0 + 8.0, state.height - 60.0 - if has_bar(state) { 56.0 } else { 0.0 }, wide, 36.0)
}
pub fn away_pill(ui: &Ui, up: bool) {
    let (d, area) = (ui.d, away_area(ui.s, ui.d.assets));
    d.fill(area, 18.0, ui.t.card.into());
    d.border(area, 18.0, 1.0, ui.text().fade(0.12));
    ui.glass(area, 18.0, &Action::ShowPlaying);
    d.triangle((area.x + 24.0, area.center().1), 5.0, !up, ui.accent());
    d.text(to_song(), BODY_BOLD, rect(area.x + 38.0, area.y, area.w - 44.0, area.h), ui.text());
    ui.hit(area, Action::ShowPlaying);
}

/// The quick search: a field, and what is found in the own lists.
const FIELD: f32 = 60.0;
const FOUND_ROW: f32 = 52.0;
pub fn finder_area(state: &State, finder: &Finder) -> Rect {
    let wide = 560.0f32.min(state.width - 48.0);
    let rows = if state.typed(Field::Quick).trim().is_empty() { 0.8 } else { finder.found.len() as f32 + 1.0 };
    rect((state.width - wide) / 2.0, (state.height * 0.16).max(76.0), wide, FIELD + rows * FOUND_ROW + 10.0)
}
pub fn finder(ui: &Ui, finder: &Finder) {
    let (d, area) = (ui.d, finder_area(ui.s, finder));
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::Behind);
    d.fill(area, 10.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    d.icon("search24", (area.x + 30.0, area.y + FIELD / 2.0), 24.0, ui.dim());
    ui.field(Field::Quick, rect(area.x + 56.0, area.y, area.w - 80.0, FIELD), NAME, tr!("Трек, исполнитель или плейлист", "Track, artist or playlist"));
    d.fill(rect(area.x, area.y + FIELD, area.w, 1.0), 0.0, ui.text().fade(0.1));
    let words = ui.s.typed(Field::Quick).trim();
    if words.is_empty() { d.text(tr!("Ищет по твоим плейлистам, даже без интернета. Enter включает", "Searches your playlists, even offline. Enter plays"), SMALL, rect(area.x + 24.0, area.y + FIELD + 6.0, area.w - 48.0, 36.0), ui.dim()); return; }
    for n in 0..=finder.found.len() {
        let line = rect(area.x + 6.0, area.y + FIELD + 5.0 + n as f32 * FOUND_ROW, area.w - 12.0, FOUND_ROW);
        let lit = if finder.at == n { 1.0 } else { 0.5 * ui.on(&Action::Found(n)) };
        if lit > 0.0 { d.fill(line, 6.0, Color(ui.t.row, 0.2 * lit)); }
        let picture = rect(line.x + 10.0, line.y + 7.0, 38.0, 38.0);
        let (name, below) = match finder.found.get(n) {
            Some(Quick::List(card)) => { if card.uri == LIKED { d.fill(picture, 4.0, Color([0x50, 0x38, 0xa0], 1.0)); d.icon("heart16", picture.center(), 16.0, WHITE); } else { ui.cover(&card.cover, picture, 4.0); } (card.name.clone(), tr!("Плейлист", "Playlist").to_string()) }
            Some(Quick::Song(list, track)) => {
                ui.cover(&track.cover, picture, 4.0);
                let place = ui.s.lists.get(list).map_or("", |l| l.title());
                (track.name.clone(), if place.is_empty() { track.artist_names() } else { format!("{} • {place}", track.artist_names()) })
            }
            None => { d.icon("search16", picture.center(), 16.0, ui.dim()); (trf!("Искать «{words}» во всём Spotify", "Search all of Spotify for \"{words}\""), String::new()) }
        };
        let left = line.x + 62.0;
        d.text(&name, NAME, rect(left, line.y + if below.is_empty() { 15.0 } else { 5.0 }, line.w - 74.0, 22.0), ui.text());
        d.text(&below, SMALL, rect(left, line.y + 27.0, line.w - 74.0, 18.0), ui.dim());
        ui.hit(line, Action::Found(n));
    }
}

pub(super) fn field(ui: &Ui, field: Field, area: Rect, hint: &str) {
    ui.d.fill(area, 4.0, ui.text().fade(0.1));
    if ui.s.focus == Some(field) { ui.d.border(area, 4.0, 1.0, ui.dim()); }
    ui.field(field, rect(area.x + 12.0, area.y, area.w - 24.0, area.h), BODY, hint);
}

pub fn pill(ui: &Ui, words: &str, right: f32, y: f32, main: bool, action: Action) -> f32 {
    let wide = ui.d.width(words, BODY_BOLD) + 40.0;
    let area = rect(right - wide, y, wide, 40.0);
    if main { ui.d.fill(area, 20.0, ui.accent()); ui.bright_glass(area, 20.0, &action); } else { ui.glass(area, 20.0, &action); }
    ui.d.text_at(words, BODY_BOLD, area, if main { BLACK } else { ui.text() }, Align::Center);
    ui.hit(area, action);
    right - wide - 8.0
}

pub fn dialog_area(state: &State, high: f32) -> Rect { rect((state.width - 440.0) / 2.0, (state.height - high) / 2.0, 440.0, high) }

/// The name and the description of a playlist.
pub fn details(ui: &Ui) {
    let d = ui.d;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::Behind);
    let area = dialog_area(ui.s, 260.0);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let (x, wide) = (area.x + 24.0, area.w - 48.0);
    d.text(tr!("Название и сведения", "Name and details"), crate::assets::style(Face::Title, 24), rect(x, area.y + 20.0, wide, 32.0), ui.text());
    field(ui, Field::Name, rect(x, area.y + 68.0, wide, 44.0), tr!("Название", "Name"));
    field(ui, Field::About, rect(x, area.y + 124.0, wide, 44.0), tr!("Описание", "Description"));
    let next = pill(ui, tr!("Сохранить", "Save"), area.right() - 24.0, area.y + 196.0, true, Action::SaveDetails);
    pill(ui, tr!("Отмена", "Cancel"), next, area.y + 196.0, false, Action::CloseDialog);
}

pub const SONG: f32 = 312.0; // how high the window of a file is

/// The name, the artist and the cover of a file.
pub fn song(ui: &Ui, cover: &str) {
    let d = ui.d;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::Behind);
    let area = dialog_area(ui.s, SONG);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let x = area.x + 24.0;
    d.text(tr!("Локальный трек", "Local track"), crate::assets::style(Face::Title, 24), rect(x, area.y + 20.0, 380.0, 32.0), ui.text());
    let picture = rect(x, area.y + 68.0, 100.0, 100.0);
    ui.cover(cover, picture, 6.0);
    let on = ui.on(&Action::PickCover);
    if on > 0.0 { d.fill(picture, 6.0, BLACK.fade(0.55 * on)); d.icon("pencil16", picture.center(), 24.0, WHITE.fade(on)); }
    ui.hit(picture, Action::PickCover);
    let (left, wide) = (x + 116.0, area.right() - 24.0 - x - 116.0);
    field(ui, Field::Song, rect(left, area.y + 68.0, wide, 44.0), tr!("Название", "Title"));
    field(ui, Field::Singer, rect(left, area.y + 124.0, wide, 44.0), tr!("Исполнитель", "Artist"));
    let words = tr!("Скопируй картинку, её адрес или ссылку на страницу трека (SoundCloud, YouTube) и нажми Ctrl+V: обложка появится сама", "Copy a picture, its address or a link to the track's page (SoundCloud, YouTube) and press Ctrl+V: the cover appears by itself");
    d.paragraph(words, SMALL, 17.0, x, area.y + 182.0, area.w - 48.0, ui.dim());
    let y = area.bottom() - 64.0;
    let next = pill(ui, tr!("Сохранить", "Save"), area.right() - 24.0, y, true, Action::SaveSong);
    pill(ui, tr!("Отмена", "Cancel"), next, y, false, Action::CloseDialog);
    pill(ui, tr!("Вставить обложку", "Paste cover"), x - 20.0 + d.width(tr!("Вставить обложку", "Paste cover"), BODY_BOLD) + 40.0, y, false, Action::PasteCover);
}

/// The question before a new version is put in place.
pub fn update(ui: &Ui) {
    let d = ui.d;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::Behind);
    let area = dialog_area(ui.s, 168.0);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let (x, wide) = (area.x + 24.0, area.w - 48.0);
    d.text(tr!("Установить новое обновление?", "Install the new update?"), crate::assets::style(Face::Title, 24), rect(x, area.y + 20.0, wide, 32.0), ui.text());
    d.text(tr!("Rustify закроется и сразу откроется снова", "Rustify will close and open again right away"), BODY, rect(x, area.y + 58.0, wide, 24.0), ui.dim());
    let next = pill(ui, tr!("Установить", "Install"), area.right() - 24.0, area.y + 104.0, true, Action::InstallUpdate);
    pill(ui, tr!("Отмена", "Cancel"), next, area.y + 104.0, false, Action::CloseDialog);
}

/// A step of the first start: what it is about and what to do. Returns the height at which it ends.
fn step(ui: &Ui, number: u8, title: &str, words: &str) -> f32 {
    let (d, c) = (ui.d, columns(ui.s));
    let words = if ui.s.first { trf!("Шаг {number} из 3. {words}", "Step {number} of 3. {words}") } else { words.to_string() };
    d.text(title, crate::assets::style(Face::Heavy, 32), rect(c.left, 110.0, c.right - c.left, 42.0), ui.text());
    168.0 + d.paragraph(&words, BODY, 21.0, c.left, 168.0, c.right - c.left, ui.dim())
}

/// Soloist has no key yet.
pub fn key(ui: &Ui) {
    let c = columns(ui.s);
    let y = step(ui, 1, tr!("Ключ для звука", "A key for the sound"), tr!("Музыку играет движок самого Spotify. Ему нужен твой личный ключ, а аккаунту Premium. Нажми «Открыть сайт», войди в свой Spotify, создай ключ, скопируй его и вернись сюда: Rustify подставит его сам. Никому его не показывай.", "The music is played by Spotify's own engine. It needs your personal key and a Premium account. Press \"Open the site\", log in to your Spotify, create a key, copy it and come back: Rustify fills it in by itself. Don't show it to anyone."));
    field(ui, Field::Key, rect(c.left, y + 20.0, c.right - c.left, 44.0), tr!("Ключ Soloist", "Soloist key"));
    let next = pill(ui, tr!("Дальше", "Next"), c.right, y + 80.0, true, Action::SaveKey);
    pill(ui, tr!("Открыть сайт", "Open the site"), next, y + 80.0, false, Action::Dashboard);
}

/// Soloist waits until it is chosen in Spotify.
pub fn pair(ui: &Ui) {
    let (d, c) = (ui.d, columns(ui.s));
    let words = if ui.s.spotify { tr!("Это нужно один раз: так Spotify разрешает Rustify играть музыку. Открой Spotify, нажми внизу на значок устройств и выбери Rustify.", "You only do this once: this is how Spotify lets Rustify play music. Open Spotify, press the devices icon at the bottom and choose Rustify.") }
        else { tr!("Это нужно один раз: так Spotify разрешает Rustify играть музыку. Открой Spotify на телефоне в той же сети, нажми на значок устройств и выбери Rustify.", "You only do this once: this is how Spotify lets Rustify play music. Open Spotify on a phone in the same network, press the devices icon and choose Rustify.") };
    let mut y = step(ui, 3, tr!("Выбери Rustify в Spotify", "Choose Rustify in Spotify"), words) + 20.0;
    if ui.s.spotify { pill(ui, tr!("Открыть Spotify", "Open Spotify"), c.right, y, true, Action::OpenSpotify); y += 64.0; }
    if !ui.s.slow { return; }
    y += d.paragraph(tr!("Rustify нет в списке? Spotify и Rustify должны быть в одной сети, а если Windows спросит о доступе к сети, разреши. Rustify есть, но не включается? Проверь ключ.", "Rustify is not in the list? Spotify and Rustify must be in the same network, and if Windows asks about network access, allow it. Rustify is there but doesn't start? Check the key."), BODY, 21.0, c.left, y, c.right - c.left, ui.dim());
    pill(ui, tr!("Ввести ключ заново", "Enter the key again"), c.right, y + 12.0, false, Action::ForgetKey);
}

/// The first start, and after the user has signed out.
pub fn welcome(ui: &Ui) {
    let c = columns(ui.s);
    let wide = c.right - c.left;
    let words = if ui.s.typed(Field::Client).trim().len() == 32 { tr!("Client ID уже на месте. Осталось нажать «Войти»: откроется браузер, согласись там и вернись сюда.", "The Client ID is already here. Just press \"Log in\": the browser opens, agree there and come back.") }
        else { tr!("Плейлисты и поиск Rustify берёт через личное приложение Spotify. Если друг прислал приглашение, скопируй его сообщение и вернись сюда. Если нет, нажми «Открыть сайт»: имя впиши любое без слова Spotify, в Redirect URI вставь адрес, он уже скопирован, и поставь галочку Web API. Потом скопируй Client ID и вернись, вход начнётся сам.", "Rustify gets playlists and search through a personal Spotify app. If a friend sent you an invitation, copy the message and come back. If not, press \"Open the site\": enter any name without the word Spotify, paste the address into Redirect URI, it is already copied, and check Web API. Then copy the Client ID and come back, the login starts by itself.") };
    let y = step(ui, 2, tr!("Вход в Spotify", "Log in to Spotify"), words);
    field(ui, Field::Client, rect(c.left, y + 20.0, wide, 44.0), "Client ID");
    let next = pill(ui, tr!("Войти", "Log in"), c.right, y + 80.0, true, Action::SignIn);
    pill(ui, tr!("Открыть сайт", "Open the site"), next, y + 80.0, false, Action::Dashboard);
}
