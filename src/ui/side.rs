use super::*;
use crate::assets::{Face, style};

const HEAD: Style = style(Face::Bold, 16);
const WORDS: Style = style(Face::Bold, 18);
const LINE: f32 = 24.3; // a line of the lyrics
const GAP: f32 = 12.0; // between two lines

/// The part of the right column in which the lyrics move.
pub fn lyrics_area(state: &State) -> Rect { if state.cinema { return cinema::words(state); } let c = columns(state); rect(c.side, 486.01, 326.0, (state.height - 94.99 - 486.01).max(0.0)) }

pub fn draw(ui: &Ui) {
    match ui.s.side { crate::model::Side::Lyrics => {} side => return list(ui, side) }
    let (d, c) = (ui.d, columns(ui.s));
    d.text("Текст трека", HEAD, rect(c.side, 455.49, 280.0, 22.0), ui.text());
    ui.button(if ui.s.lyrics_folded { "unfold" } else { "fold" }, (c.side + 315.41, 466.53), 16.0, 32.0, ui.text(), Action::FoldLyrics);
    if !ui.s.lyrics_folded { lyrics(ui); }
    if let Some(track) = &ui.s.next {
        let y = ui.s.height - 71.19;
        let cover = rect(c.side, y, 47.5, 47.5);
        ui.cover(&track.cover, cover, 4.0);
        let x = c.side + 59.5;
        d.text("Следующий трек", SMALL, rect(x, y - 4.0, 260.0, 18.0), ui.dim());
        d.text(&track.name, HEAD, rect(x, y + 13.7, 270.0, 20.0), ui.text());
        d.text(&track.artist_names(), SMALL, rect(x, y + 33.6, 270.0, 18.0), ui.dim());
        ui.hit(rect(c.side, y, 330.0, 47.5), Action::Next);
    }
}

/// The middle of the bar on the right edge of the lyrics.
fn c_bar(state: &State) -> f32 { state.width - 13.0 }


pub fn lyrics(ui: &Ui) {
    let (d, area) = (ui.d, lyrics_area(ui.s));
    let note = |words: &str| { d.text(words, BODY, rect(area.x, area.y, area.w, 24.0), ui.dim()); };
    let lines = match &ui.s.lyrics {
        Lyrics::None => return,
        Lyrics::Loading => return note("Ищу текст…"),
        Lyrics::Missing => return note("Текста этого трека нет"),
        Lyrics::Timed(lines) => lines,
        Lyrics::Plain(lines) => {
            d.clipped(area, || {
                let mut y = area.y + 4.0 - ui.s.side_scroll;
                for words in lines { y += d.paragraph(words, WORDS, LINE, area.x, y, area.w, if y < area.bottom() && y > area.y - 200.0 { ui.dim() } else { ui.dim().fade(0.0) }) + GAP; }
                ui.side_height.set(y + 20.0 + ui.s.side_scroll - area.y);
            });
            return bar(ui, area);
        }
    };
    let at = ui.s.position();
    let current = crate::lyrics::line_at(lines, at);
    d.clipped(area, || {
        let (first, last, mut y) = some_lines(ui, lines, area, area.y + 4.0, WORDS, LINE, GAP);
        for (i, sung) in lines.iter().enumerate().take(last).skip(first) {
            let action = Action::Lyric(sung.from);
            let seen = y < area.bottom() && y > area.y - 200.0;
            let high = verse(ui, sung, (Some(i) == current).then_some(at), WORDS, LINE, rect(area.x, y, area.w, 0.0), (ui.text(), if ui.on(&action) { ui.text() } else { ui.dim() }), seen);
            if Some(i) == current { ui.line.set(Some((i, y + ui.s.side_scroll - area.y, high))); }
            if seen { ui.hit(rect(area.x, y, area.w, high).cut(area), action); }
            y += high + GAP;
        }
        ui.side_height.set(y + 20.0 + ui.s.side_scroll - area.y);
    });
    if ui.only.is_none() { bar(ui, area); }
}

/// The lines that have to be drawn, and where the first of them stands; `top` is the place of the first line of the song.
pub fn some_lines(ui: &Ui, lines: &[Line], area: Rect, top: f32, look: Style, line: f32, gap: f32) -> (usize, usize, f32) {
    let Some((n, y)) = ui.only.filter(|o| o.0 < lines.len()) else { return (0, lines.len(), top - ui.s.side_scroll) };
    let y = area.y + y - ui.s.side_scroll;
    if n == 0 { return (0, lines.len().min(2), y); }
    let before = verse(ui, &lines[n - 1], None, look, line, rect(area.x, y, area.w, 0.0), (WHITE, WHITE), false);
    (n - 1, lines.len().min(n + 2), y - gap - before)
}

/// One line of the lyrics, `at` is given for the one that is sung: its words fill with light one after the other. Returns its height.
/// A pause is three dots that light up one after the other.
#[allow(clippy::too_many_arguments)]
pub fn verse(ui: &Ui, sung: &Line, at: Option<u32>, look: Style, line: f32, place: Rect, (light, dim): (Color, Color), seen: bool) -> f32 {
    let (d, size) = (ui.d, look.size());
    if sung.words.is_empty() {
        let over = at.map_or(0.0, |at| (at - sung.from) as f32 / sung.to.saturating_sub(sung.from).max(1) as f32 * 3.0);
        if seen { for n in 0..3 {
            let part = (over - n as f32).clamp(0.0, 1.0);
            let center = (place.x + size * (0.3 + 0.62 * n as f32), place.y + line / 2.0);
            d.circle(center, size * 0.2, dim);
            if part > 0.0 { d.circle(center, size * (0.2 + 0.04 * (part * std::f32::consts::PI).sin()), light.fade(part)); }
        } }
        return line;
    }
    let text = sung.text();
    let Some((n, part)) = at.filter(|_| seen).and_then(|at| sung.word_at(at)) else { return d.paragraph(&text, look, line, place.x, place.y, place.w, if seen { dim } else { dim.fade(0.0) }) };
    let glow = light.fade(0.5);
    if sung.words.len() == 1 {
        d.glow(&text, look, line, place.x, place.y, place.w, glow, None);
        return d.paragraph(&text, look, line, place.x, place.y, place.w, light);
    }
    let units = |words: &[(u32, String)]| words.iter().map(|w| w.1.encode_utf16().count() as u32).sum::<u32>();
    d.sweep(&text, look, line, place, (units(&sung.words[..n]), units(&sung.words[n..=n])), part, light, dim, glow)
}

fn bar(ui: &Ui, area: Rect) {
    let (d, whole) = (ui.d, ui.side_height.get());
    if whole <= area.h { return; }
    let x = c_bar(ui.s);
    let grey = ui.text().fade(if ui.on(&Action::Slide(Bar::Side)) { 0.5 } else { 0.25 });
    d.icon("bar up", (x, area.y + 10.3), 5.5, grey);
    d.icon("bar down", (x, area.bottom() - 4.9), 5.5, grey);
    let track = rect(x - 2.75, area.y + 15.5, 5.5, area.h - 26.5);
    let part = track.h * area.h / whole;
    let y = track.y + (track.h - part) * (ui.s.side_scroll / (whole - area.h)).clamp(0.0, 1.0);
    d.fill(rect(track.x, y, track.w, part), 2.75, grey);
    ui.hit(rect(track.x - 3.0, track.y, 12.0, track.h), Action::Slide(Bar::Side));
}

/// The queue or the devices in the place of the lyrics.
fn list(ui: &Ui, side: crate::model::Side) {
    let (d, c) = (ui.d, columns(ui.s));
    let devices = side == crate::model::Side::Devices;
    d.text(if devices { "Где играет" } else { "Очередь" }, HEAD, rect(c.side, 455.49, 280.0, 22.0), ui.text());
    ui.button("cross16", (c.side + 315.41, 466.53), 16.0, 32.0, ui.dim(), Action::ShowLyrics);
    let area = rect(c.side - 8.0, 486.01, 340.0, (ui.s.height - 16.0 - 486.01).max(0.0));
    let count = if devices { ui.s.devices.len() } else { ui.s.upcoming.len() };
    if count == 0 { d.text(if devices { "Ищу устройства…" } else { "Дальше пусто" }, BODY, rect(c.side, area.y, 300.0, 24.0), ui.dim()); }
    d.clipped(area, || {
        for n in 0..count {
            let line = rect(area.x, area.y + 4.0 - ui.s.side_scroll + n as f32 * 56.0, area.w - 8.0, 56.0);
            if line.bottom() < area.y || line.y > area.bottom() { continue; }
            let action = if devices { Action::Device(ui.s.devices[n].id.clone()) } else { Action::QueueRow(n) };
            if ui.on(&action) { d.fill(line, 4.0, Color(ui.t.row, 1.0)); }
            let picture = rect(line.x + 8.0, line.y + 8.0, 40.0, 40.0);
            let (name, below, color) = if devices {
                let device = &ui.s.devices[n];
                let icon = match device.kind.as_str() { "Smartphone" => "phone24", "Speaker" => "speaker24", _ => "computer24" };
                d.icon(icon, picture.center(), 24.0, if device.active { ui.accent() } else { ui.dim() });
                (device.name.clone(), if device.active { "Играет здесь" } else { "" }.to_string(), if device.active { ui.accent() } else { ui.text() })
            } else {
                let (track, own) = &ui.s.upcoming[n];
                ui.cover(&track.cover, picture, 4.0);
                (track.name.clone(), if *own { format!("В очереди • {}", track.artist_names()) } else { track.artist_names() }, ui.text())
            };
            let single = below.is_empty();
            d.text(&name, BODY, rect(line.x + 60.0, line.y + if single { 18.0 } else { 8.0 }, line.w - 68.0, 20.0), color);
            d.text(&below, SMALL, rect(line.x + 60.0, line.y + 29.0, line.w - 68.0, 18.0), ui.dim());
            ui.hit(line.cut(area), action);
        }
    });
    ui.side_height.set(count as f32 * 56.0 + 12.0);
    bar(ui, rect(c.side, area.y, 326.0, area.h));
}
