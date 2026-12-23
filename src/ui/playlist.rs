use super::*;
use crate::assets::{Face, style};

pub const ROW: f32 = 56.0;
pub const FIRST: f32 = 417.33; // where the rows start while nothing is scrolled
const HEAD: f32 = 36.0; // the line with "Название"
const PALE: Color = Color([0xf0, 0xc3, 0xbd], 1.0);

/// How Spotify calls the place from which a list plays.
pub fn context_of(uri: &str, me: &str) -> String { if uri == LIKED { format!("spotify:user:{me}:collection") } else { uri.to_string() } }

/// The rows that are seen: from, to (not included).
pub fn visible_rows(scroll: f32, height: f32, count: usize) -> (usize, usize) {
    let first = (scroll / ROW).floor().max(0.0) as usize;
    (first.min(count), (((scroll + height) / ROW).ceil().max(0.0) as usize).min(count))
}

pub fn draw(ui: &Ui) {
    let Some(list) = ui.s.list() else { return };
    ui.page_height.set(FIRST - TOP + ui.s.rows.len() as f32 * ROW + 24.0);
    let (d, c) = (ui.d, columns(ui.s));
    let bottom = ui.s.height - 8.0;
    let head = (FIRST - HEAD - 8.0 - ui.s.scroll).max(TOP); // the header of the table stays at the top
    let page = rect(8.0, TOP, c.right + 24.0 - 8.0, bottom - TOP);
    if head > TOP { d.clipped(rect(0.0, TOP, page.right(), head - TOP), || header(ui, list, -ui.s.scroll)); }

    d.text_at("#", NAME, rect(c.left, head, 32.9, HEAD), ui.dim(), Align::Right);
    d.text("Название", BODY, rect(82.14, head, 200.0, HEAD), ui.dim());
    d.icon("clock16", (c.right - 56.4, head + HEAD / 2.0 - 0.6), 16.0, ui.dim());
    d.fill(rect(c.left, head + HEAD - 0.9, c.right - c.left, 0.9), 0.0, ui.text().fade(0.1));

    let rows = rect(8.0, head + HEAD, page.w, bottom - head - HEAD);
    let start = FIRST - ui.s.scroll; // where row 0 is
    let paint = || {
        let (from, to) = visible_rows(rows.y - start, rows.h, ui.s.rows.len());
        for n in from..to { row(ui, &list.tracks[ui.s.rows[n]], n, start + n as f32 * ROW, rows); }
    };
    if head > TOP { d.clipped(rows, paint) } else { d.faded(rows, 32.0, 0.0, false, paint) }
}

pub fn row(ui: &Ui, track: &Track, n: usize, y: f32, seen: Rect) {
    let (d, c) = (ui.d, columns(ui.s));
    let area = rect(c.left, y, c.right - c.left, ROW);
    let mouse = seen.holds(ui.s.mouse.0, ui.s.mouse.1) && area.holds(ui.s.mouse.0, ui.s.mouse.1);
    let mouse = mouse && ui.s.menu.is_none() && !ui.s.dialog;
    ui.hit(area.cut(seen), Action::Row(n));
    if mouse { d.fill(area, 4.0, Color(ui.t.row, 1.0)); }
    let playing = if let Page::List(_) = ui.s.page { ui.s.playing_row == Some(n) } else { ui.s.now.track.as_ref().is_some_and(|t| t.uri == track.uri) };
    let pale = if ui.s.can_play(track) { 1.0 } else { 0.4 };
    let pale = if track.uri.starts_with("demo") { 1.0 } else { pale };

    let number = (57.7, y + 27.3);
    if mouse && pale == 1.0 {
        d.icon(if playing && ui.s.now.playing { "pause16" } else { "play16" }, number, 16.0, ui.text());
        ui.hit(Rect::around(number, 28.0, 28.0).cut(seen), Action::PlayRow(n));
    } else if playing && ui.s.now.playing {
        bars(ui.d, ui.s.now_ms, number);
        if seen.holds(number.0, y) && seen.holds(number.0, y + ROW - 1.0) { ui.bars.set(Some(number)); }
    } else {
        d.text_at(&(n + 1).to_string(), NAME.even(), rect(c.left - 10.0, y, 39.6, 53.9), if playing { ui.accent() } else { ui.dim() }, Align::Right);
    }
    let cover = rect(82.16, y + 8.0, 40.0, 40.0);
    ui.cover(&track.cover, cover, 4.0);
    let (left, right) = (134.2, c.right - 160.9);
    let name = rect(left, y + 6.4, right - left, 24.0);
    d.text(&track.name, NAME, name, if playing { ui.accent() } else { ui.text() }.fade(pale));
    let line = y + 39.0;
    let mut x = left;
    if track.explicit {
        d.fill(rect(x, line - 8.0, 16.0, 16.0), 4.0, ui.text().fade(0.1));
        d.text_at("E", style(Face::Bold, 12), rect(x, line - 8.0, 16.0, 16.0), ui.text(), Align::Center);
        x += 20.0;
    }
    for (i, artist) in track.artists.iter().enumerate() {
        if i > 0 { x += d.text(", ", BODY, rect(x, line - 10.0, 20.0, 20.0), ui.dim().fade(pale)) + 3.4; }
        let area = rect(x, line - 10.0, (right - x).max(0.0), 20.0);
        let action = Action::Open(artist.uri.clone());
        let on = !artist.uri.is_empty() && mouse && ui.on(&action) && rect(x, area.y, d.width(&artist.name, BODY), 20.0).holds(ui.s.mouse.0, ui.s.mouse.1);
        let w = d.text(&artist.name, BODY, area, if mouse { ui.text() } else { ui.dim() }.fade(pale));
        if on { d.fill(rect(x, line + 7.0, w, 0.9), 0.0, ui.text()); }
        if !artist.uri.is_empty() { ui.hit(rect(x, area.y, w, 20.0).cut(seen), action); }
        x += w;
    }
    d.text_at(&clock(track.ms + 500), BODY.even(), rect(c.right - 105.0, y, 59.6, 55.4), ui.dim().fade(pale), Align::Right);
    let adding = ui.s.page == Page::Search && ui.s.add_to.is_some();
    if mouse || adding {
        let (name, action) = if adding { ("plus16", Action::RowAdd(n)) } else { ("dots16", Action::RowMenu(n)) };
        let center = (c.right - 24.0, y + 28.0);
        d.icon(name, center, 16.0, if ui.on(&action) { ui.text() } else { ui.dim() });
        ui.hit(Rect::around(center, 32.0, 32.0).cut(seen), action);
    }
}

/// The green columns that jump next to the playing track.
pub fn bars(d: &Draw, now_ms: u64, center: (f32, f32)) {
    const GREEN: Color = Color([0x1e, 0xd7, 0x60], 1.0);
    for i in 0..4 {
        let wave = ((now_ms % 1_000_000) as f32 / (170.0 + 37.0 * i as f32) + i as f32 * 1.9).sin() * 0.5 + 0.5;
        let high = 3.0 + 9.0 * wave;
        d.fill(rect(center.0 - 7.0 + 3.7 * i as f32, center.1 + 6.0 - high, 2.7, high), 0.0, GREEN);
    }
}

/// The cover, the name and the buttons above the table.
fn header(ui: &Ui, list: &List, y: f32) {
    let (d, c) = (ui.d, columns(ui.s));
    let cover = rect(c.left, 105.89 + y, 128.13, 128.13);
    if list.uri == LIKED { d.fill(cover, 4.0, Color([0x50, 0x38, 0xa0], 1.0)); d.icon("heart24", cover.center(), 52.0, WHITE); } else { ui.cover(&list.cover, cover, 4.0); }
    let (x, wide) = (176.33, c.right - 176.33);
    d.text(&list.kind, BODY, rect(x, 129.13 + y, wide, 20.0), ui.text());
    d.text(&list.name, style(Face::Heavy, 32), rect(x, 146.61 + y, wide, 42.0), ui.text());
    let line = 204.45 + y;
    let mut at = x;
    if list.uri.contains(":playlist:") || list.uri == "demo" {
        at = 186.27;
        d.circle((at, line), 10.0, Color([0x1f; 3], 1.0));
        d.icon("plus16", (at, line), 12.0, ui.text());
        if list.mine { ui.hit(Rect::around((at, line), 20.0, 20.0), Action::Add); }
        at += 19.8;
        d.circle((at, line), 10.0, Color(ui.t.sky_top, 1.0));
        d.icon("person16", (at, line), 12.0, ui.dim());
        for face in &list.faces { at += 19.4; d.image(face, Rect::around((at, line), 20.0, 20.0), 10.0); }
        at += 13.4;
    }
    let known = |p: &Named| Named { name: ui.s.people.get(&p.uri).filter(|n| !n.is_empty()).unwrap_or(&p.name).clone(), uri: p.uri.clone() };
    let people: Vec<Named> = list.people.iter().map(known).filter(|p| !p.name.is_empty()).collect();
    for (i, person) in people.iter().enumerate() {
        if i > 0 { d.text("и", BODY, rect(at + 3.6, line - 9.2, 20.0, 20.0), ui.dim()); at += 7.2 + d.width("и", BODY); }
        let w = d.text(&person.name, BODY, rect(at, line - 9.2, wide, 20.0), if ui.on(&Action::Open(person.uri.clone())) { ui.text() } else { ui.dim() });
        if person.uri.contains(":artist:") { ui.hit(rect(at, line - 9.2, w, 20.0), Action::Open(person.uri.clone())); }
        at += w;
    }
    if list.followers > 0 { d.text(&format!("• {}", many(list.followers, "сохранение", "сохранения", "сохранений")), BODY, rect(at + 4.0, line - 9.2, wide, 20.0), PALE); }
    let minutes = list.tracks.iter().map(|t| t.ms as u64).sum::<u64>() / 60_000;
    let long = if minutes >= 60 { format!("{} ч. {} мин.", minutes / 60, minutes % 60) } else { format!("{minutes} мин.") };
    d.text(&format!("{}, {long}", many(list.total, "трек", "трека", "треков")), BODY, rect(x, 214.49 + y, wide, 20.0), PALE);

    let line = 290.7 + y;
    let here = ui.s.now.playing && ui.s.now.context == context_of(&list.uri, &ui.s.me.uri);
    let play = Action::PlayList(list.uri.clone());
    d.circle((56.8, line), if ui.on(&play) { 25.0 } else { 24.1 }, ui.accent());
    d.icon(if here { "pause24" } else { "play24" }, (56.8, line), 24.0, Color(ui.t.sky_bottom, 1.0));
    ui.hit(Rect::around((56.8, line), 48.0, 48.0), play);
    if let Some(track) = &ui.s.now.track {
        let frame = rect(96.76, 266.6 + y, 37.27, 47.3);
        ui.cover(&track.cover, frame.grow(-3.0), 4.0);
        d.border(frame, 6.0, 1.8, if ui.on(&Action::ShowPlaying) { ui.text() } else { ui.text().fade(0.7) });
        ui.hit(frame, Action::ShowPlaying);
    }
    ui.button("shuffle24", (162.97, line), 24.0, 36.0, if ui.s.now.shuffle { ui.accent() } else { ui.dim() }, Action::Shuffle);
    if ui.s.now.shuffle { d.circle((162.97, line + 17.6), 2.0, ui.accent()); }
    let kept = list.tracks.iter().filter(|t| ui.s.cached.contains(&t.uri)).count() * 2 > list.tracks.len();
    ui.button("downloaded24", (203.14, line), 24.0, 36.0, if kept { ui.accent() } else { ui.dim().fade(0.5) }, Action::ListArrow);
    ui.button("dots24", (241.9, line), 24.0, 36.0, ui.dim(), Action::ListMenu);
    let icon = c.right - 15.5;
    ui.button("list16", (icon, line - 0.9), 16.0, 28.0, ui.dim(), Action::OrderMenu);
    if ui.s.focus == Some(Field::Find) || !ui.s.typed(Field::Find).is_empty() {
        let field = rect(icon - 197.0, line - 16.9, 180.0, 32.0);
        d.fill(field, 4.0, ui.text().fade(0.1));
        ui.button("search16", (icon - 181.15, line - 0.9), 16.0, 32.0, ui.text(), Action::Focus(Field::Find));
        ui.field(Field::Find, rect(field.x + 32.0, field.y, field.w - 40.0, field.h), BODY, "Найти в плейлисте");
    } else {
        let words = ui.s.order.words();
        let order = d.width(words, BODY);
        d.text_at(words, BODY, rect(icon - 217.3, line - 10.4, 200.0, 20.0), if ui.on(&Action::OrderMenu) { ui.text() } else { ui.dim() }, Align::Right);
        ui.hit(rect(icon - 16.4 - order, line - 16.0, order + 28.0, 32.0), Action::OrderMenu);
        ui.button("search16", (icon - 181.15, line - 0.9), 16.0, 32.0, ui.dim(), Action::Focus(Field::Find));
    }

    let mut x = c.left;
    let row = rect(c.left, 330.47 + y, c.right + 13.6 - c.left, 31.9);
    d.faded(row, 0.0, 20.0, true, || for (icon, words, action) in [("plus16", "Добавить", Action::Add), ("mix16", "Создать микс", Action::Mix), ("pencil16", "Название и сведения", Action::Details)] {
        if !list.mine && action != Action::Mix { continue; }
        let wide = 36.0 + d.width(words, BODY_BOLD) + 16.0;
        let chip = rect(x, row.y, wide, row.h);
        d.fill(chip, 16.0, ui.text().fade(if ui.on(&action) { 0.16 } else { 0.1 }));
        d.icon(icon, (x + 19.6, chip.center().1), 16.0, ui.text());
        d.text(words, BODY_BOLD, rect(x + 35.9, chip.y, wide, chip.h), ui.text());
        ui.hit(chip, action);
        x += wide + 8.0;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_seen_rows() {
        assert_eq!(visible_rows(0.0, 514.0, 457), (0, 10));
        assert_eq!(visible_rows(-100.0, 514.0, 457), (0, 8));
        assert_eq!(visible_rows(56.0, 112.0, 457), (1, 3));
        assert_eq!(visible_rows(57.0, 112.0, 457), (1, 4));
        assert_eq!(visible_rows(25_500.0, 514.0, 457), (455, 457));
        assert_eq!(visible_rows(0.0, 514.0, 0), (0, 0));
    }
}
