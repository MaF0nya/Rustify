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
        if on > 0.0 { d.fill(line, 4.0, ui.text().fade(0.1 * on)); }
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
    let words = if ui.s.doubles { format!("Лишних копий: {count}") } else { format!("Выбрано: {count}") };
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
const AWAY: &str = "К текущему треку";
pub fn away_area(state: &State, assets: &Assets) -> Rect {
    let (room, wide) = (columns(state).side - 16.0, assets.width(AWAY, BODY_BOLD) + 58.0);
    rect((room - wide) / 2.0 + 8.0, state.height - 60.0 - if has_bar(state) { 56.0 } else { 0.0 }, wide, 36.0)
}
pub fn away_pill(ui: &Ui, up: bool) {
    let (d, area) = (ui.d, away_area(ui.s, ui.d.assets));
    let on = ui.on(&Action::ShowPlaying);
    d.fill(area, 18.0, Color(ui.t.card, 1.0).mix(ui.text(), 0.12 * on));
    d.border(area, 18.0, 1.0, ui.text().fade(0.12));
    d.triangle((area.x + 24.0, area.center().1), 5.0, !up, ui.accent());
    d.text(AWAY, BODY_BOLD, rect(area.x + 38.0, area.y, area.w - 44.0, area.h), ui.text());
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
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::CloseDialog);
    d.fill(area, 10.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    d.icon("search24", (area.x + 30.0, area.y + FIELD / 2.0), 24.0, ui.dim());
    ui.field(Field::Quick, rect(area.x + 56.0, area.y, area.w - 80.0, FIELD), NAME, "Трек, исполнитель или плейлист");
    d.fill(rect(area.x, area.y + FIELD, area.w, 1.0), 0.0, ui.text().fade(0.1));
    let words = ui.s.typed(Field::Quick).trim();
    if words.is_empty() { d.text("Ищет по твоим плейлистам, даже без интернета. Enter включает", SMALL, rect(area.x + 24.0, area.y + FIELD + 6.0, area.w - 48.0, 36.0), ui.dim()); return; }
    for n in 0..=finder.found.len() {
        let line = rect(area.x + 6.0, area.y + FIELD + 5.0 + n as f32 * FOUND_ROW, area.w - 12.0, FOUND_ROW);
        let lit = if finder.at == n { 1.0 } else { 0.5 * ui.on(&Action::Found(n)) };
        if lit > 0.0 { d.fill(line, 6.0, Color(ui.t.row, 0.2 * lit)); }
        let picture = rect(line.x + 10.0, line.y + 7.0, 38.0, 38.0);
        let (name, below) = match finder.found.get(n) {
            Some(Quick::List(card)) => { if card.uri == LIKED { d.fill(picture, 4.0, Color([0x50, 0x38, 0xa0], 1.0)); d.icon("heart16", picture.center(), 16.0, WHITE); } else { ui.cover(&card.cover, picture, 4.0); } (card.name.clone(), "Плейлист".to_string()) }
            Some(Quick::Song(list, track)) => {
                ui.cover(&track.cover, picture, 4.0);
                let place = ui.s.lists.get(list).map_or("", |l| l.name.as_str());
                (track.name.clone(), if place.is_empty() { track.artist_names() } else { format!("{} • {place}", track.artist_names()) })
            }
            None => { d.icon("search16", picture.center(), 16.0, ui.dim()); (format!("Искать «{words}» во всём Spotify"), String::new()) }
        };
        let left = line.x + 62.0;
        d.text(&name, NAME, rect(left, line.y + if below.is_empty() { 15.0 } else { 5.0 }, line.w - 74.0, 22.0), ui.text());
        d.text(&below, SMALL, rect(left, line.y + 27.0, line.w - 74.0, 18.0), ui.dim());
        ui.hit(line, Action::Found(n));
    }
}

fn field(ui: &Ui, field: Field, area: Rect, hint: &str) {
    ui.d.fill(area, 4.0, ui.text().fade(0.1));
    if ui.s.focus == Some(field) { ui.d.border(area, 4.0, 1.0, ui.dim()); }
    ui.field(field, rect(area.x + 12.0, area.y, area.w - 24.0, area.h), BODY, hint);
}

pub fn pill(ui: &Ui, words: &str, right: f32, y: f32, main: bool, action: Action) -> f32 {
    let wide = ui.d.width(words, BODY_BOLD) + 40.0;
    let area = rect(right - wide, y, wide, 40.0);
    let area = area.grow(ui.on(&action));
    if main { ui.d.fill(area, 20.0, ui.accent()); }
    ui.d.text_at(words, BODY_BOLD, area, if main { BLACK } else { ui.text() }, Align::Center);
    ui.hit(area, action);
    right - wide - 8.0
}

pub fn dialog_area(state: &State, high: f32) -> Rect { rect((state.width - 440.0) / 2.0, (state.height - high) / 2.0, 440.0, high) }

/// The name and the description of a playlist.
pub fn details(ui: &Ui) {
    let d = ui.d;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::CloseDialog);
    let area = dialog_area(ui.s, 260.0);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let (x, wide) = (area.x + 24.0, area.w - 48.0);
    d.text("Название и сведения", crate::assets::style(Face::Title, 24), rect(x, area.y + 20.0, wide, 32.0), ui.text());
    field(ui, Field::Name, rect(x, area.y + 68.0, wide, 44.0), "Название");
    field(ui, Field::About, rect(x, area.y + 124.0, wide, 44.0), "Описание");
    let next = pill(ui, "Сохранить", area.right() - 24.0, area.y + 196.0, true, Action::SaveDetails);
    pill(ui, "Отмена", next, area.y + 196.0, false, Action::CloseDialog);
}

pub const SONG: f32 = 312.0; // how high the window of a file is

/// The name, the artist and the cover of a file.
pub fn song(ui: &Ui, cover: &str) {
    let d = ui.d;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::CloseDialog);
    let area = dialog_area(ui.s, SONG);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let x = area.x + 24.0;
    d.text("Локальный трек", crate::assets::style(Face::Title, 24), rect(x, area.y + 20.0, 380.0, 32.0), ui.text());
    let picture = rect(x, area.y + 68.0, 100.0, 100.0);
    ui.cover(cover, picture, 6.0);
    let on = ui.on(&Action::PickCover);
    if on > 0.0 { d.fill(picture, 6.0, BLACK.fade(0.55 * on)); d.icon("pencil16", picture.center(), 24.0, WHITE.fade(on)); }
    ui.hit(picture, Action::PickCover);
    let (left, wide) = (x + 116.0, area.right() - 24.0 - x - 116.0);
    field(ui, Field::Song, rect(left, area.y + 68.0, wide, 44.0), "Название");
    field(ui, Field::Singer, rect(left, area.y + 124.0, wide, 44.0), "Исполнитель");
    let words = "Скопируй картинку, её адрес или ссылку на страницу трека (SoundCloud, YouTube) и нажми Ctrl+V: обложка появится сама";
    d.paragraph(words, SMALL, 17.0, x, area.y + 182.0, area.w - 48.0, ui.dim());
    let y = area.bottom() - 64.0;
    let next = pill(ui, "Сохранить", area.right() - 24.0, y, true, Action::SaveSong);
    pill(ui, "Отмена", next, y, false, Action::CloseDialog);
    pill(ui, "Вставить обложку", x - 20.0 + d.width("Вставить обложку", BODY_BOLD) + 40.0, y, false, Action::PasteCover);
}

/// The question before a new version is put in place.
pub fn update(ui: &Ui) {
    let d = ui.d;
    ui.hit(rect(0.0, 0.0, ui.s.width, ui.s.height), Action::CloseDialog);
    let area = dialog_area(ui.s, 168.0);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let (x, wide) = (area.x + 24.0, area.w - 48.0);
    d.text("Установить новое обновление?", crate::assets::style(Face::Title, 24), rect(x, area.y + 20.0, wide, 32.0), ui.text());
    d.text("Rustify закроется и сразу откроется снова", BODY, rect(x, area.y + 58.0, wide, 24.0), ui.dim());
    let next = pill(ui, "Установить", area.right() - 24.0, area.y + 104.0, true, Action::InstallUpdate);
    pill(ui, "Отмена", next, area.y + 104.0, false, Action::CloseDialog);
}

/// A step of the first start: what it is about and what to do. Returns the height at which it ends.
fn step(ui: &Ui, number: u8, title: &str, words: &str) -> f32 {
    let (d, c) = (ui.d, columns(ui.s));
    let words = if ui.s.first { format!("Шаг {number} из 3. {words}") } else { words.to_string() };
    d.text(title, crate::assets::style(Face::Heavy, 32), rect(c.left, 110.0, c.right - c.left, 42.0), ui.text());
    168.0 + d.paragraph(&words, BODY, 21.0, c.left, 168.0, c.right - c.left, ui.dim())
}

/// Soloist has no key yet.
pub fn key(ui: &Ui) {
    let c = columns(ui.s);
    let y = step(ui, 1, "Ключ для звука", "Музыку играет движок самого Spotify. Ему нужен твой личный ключ, а аккаунту Premium. Открой сайт Spotify для разработчиков, войди, выбери Spotify Soloist API Key, создай ключ и вставь его сюда. Никому его не показывай.");
    field(ui, Field::Key, rect(c.left, y + 20.0, c.right - c.left, 44.0), "Ключ Soloist");
    let next = pill(ui, "Дальше", c.right, y + 80.0, true, Action::SaveKey);
    pill(ui, "Открыть сайт", next, y + 80.0, false, Action::Dashboard);
}

/// Soloist waits until it is chosen in Spotify.
pub fn pair(ui: &Ui) {
    let y = step(ui, 3, "Выбери Rustify в Spotify", "Открой Spotify на телефоне или компьютере в той же сети, включи любой трек, нажми на значок устройств и выбери Rustify. Если Windows спросит о доступе к сети, разреши. Rustify нет в списке или он не включается: проверь ключ.");
    pill(ui, "Ввести ключ заново", columns(ui.s).right, y + 20.0, false, Action::ForgetKey);
}

/// The first start, and after the user has signed out.
pub fn welcome(ui: &Ui) {
    let c = columns(ui.s);
    let wide = c.right - c.left;
    let y = step(ui, 2, "Вход в Spotify", "Плейлисты и поиск Rustify берёт через твоё личное приложение Spotify. Создай его на сайте Spotify для разработчиков: имя любое без слова Spotify, адрес возврата (Redirect URI) http://127.0.0.1:8989/login, галочка Web API. Потом вставь сюда его Client ID и нажми «Войти», откроется браузер.");
    field(ui, Field::Client, rect(c.left, y + 20.0, wide, 44.0), "Client ID");
    let next = pill(ui, "Войти", c.right, y + 80.0, true, Action::SignIn);
    let next = pill(ui, "Открыть сайт", next, y + 80.0, false, Action::Dashboard);
    pill(ui, "Скопировать адрес", next, y + 80.0, false, Action::CopyRedirect);
}
