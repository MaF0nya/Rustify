//! The lyrics over the whole window, after Beautiful Lyrics: the turning cover and the player beside them, or above and below in a narrow window.
use super::*;
use crate::assets::{Face, style};

/// Where everything stands.
struct Plan { cover: ((f32, f32), f32), words: Rect, title: Rect, center: bool, progress: Rect, buttons: f32 }

fn plan(state: &State) -> Plan {
    let (w, h) = (state.width, state.height);
    if w < 1100.0 {
        let x = 40.0;
        return Plan { cover: ((x + 36.0, 116.0), 36.0), words: rect(x, 176.0, w - 2.0 * x, (h - 176.0 - 108.0).max(0.0)), title: rect(x + 90.0, 92.0, w - 2.0 * x - 90.0, 48.0), center: false,
            progress: rect(x + 60.0, h - 82.0, w - 2.0 * x - 120.0, 4.0), buttons: h - 42.0 };
    }
    let radius = (w * 0.15).min(h * 0.25);
    let (x, y) = (w * 0.24, h * 0.42);
    let long = radius * 2.2;
    Plan { cover: ((x, y), radius), words: rect(w * 0.46, 80.0, w * 0.5, h - 140.0), title: rect(x - long / 2.0, y + radius + 34.0, long, 56.0), center: true,
        progress: rect(x - long / 2.0, y + radius + 116.0, long, 4.0), buttons: y + radius + 156.0 }
}

pub fn cover(state: &State) -> ((f32, f32), f32) { plan(state).cover }
pub fn progress(state: &State) -> Rect { plan(state).progress }
pub fn words(state: &State) -> Rect { plan(state).words }

pub fn draw(ui: &Ui) {
    let (d, plan) = (ui.d, plan(ui.s));
    let Some(track) = &ui.s.now.track else { return };
    d.halo(plan.cover.0, plan.cover.1, WHITE);
    if track.cover_large.is_empty() { d.icon("note24", plan.cover.0, plan.cover.1 * 0.6, ui.dim()); }
    let (side, large) = if plan.center { (Align::Center, 28) } else { (Align::Left, 22) };
    d.text_at(&track.name, style(Face::Title, large), rect(plan.title.x, plan.title.y, plan.title.w, 32.0), WHITE, side);
    d.text_at(&track.artist_names(), NAME, rect(plan.title.x, plan.title.y + 32.0, plan.title.w, 22.0), WHITE.fade(0.7), side);
    player::times(ui, plan.progress);
    player::buttons(ui, plan.progress.center().0, plan.buttons);
    ui.button("cross16", (32.7, 32.0), 16.0, 40.0, WHITE, Action::Cinema);
    lyrics(ui);
}

/// The lines around the one that is sung; the farther away, the fainter.
pub fn lyrics(ui: &Ui) {
    let (d, area) = (ui.d, words(ui.s));
    let large = if ui.s.width < 1100.0 { 30 } else { 38 };
    let (look, line) = (style(Face::Title, large), large as f32 * 1.24);
    let note = |words: &str| { d.text_at(words, style(Face::Title, 24), area, WHITE.fade(0.6), Align::Center); };
    let lines = match &ui.s.lyrics {
        Lyrics::None => return,
        Lyrics::Loading => return note("Ищу текст…"),
        Lyrics::Missing => return note("Текста этого трека нет"),
        Lyrics::Timed(lines) => lines,
        Lyrics::Plain(lines) => {
            d.faded(area, 40.0, 60.0, false, || {
                let mut y = area.y + 30.0 - ui.s.side_scroll;
                for words in lines { y += d.paragraph(words, look, line, area.x, y, area.w, WHITE.fade(if y > area.bottom() || y < area.y - 300.0 { 0.0 } else { 0.85 })) + 14.0; }
                ui.side_height.set(y + 60.0 + ui.s.side_scroll - area.y);
            });
            return;
        }
    };
    let at = ui.s.position();
    let current = crate::lyrics::line_at(lines, at);
    let gap = large as f32 * 0.55;
    let (first, last, mut y) = side::some_lines(ui, lines, area, area.y + 40.0, look, line, gap);
    // the soft edges are not needed for a line in the middle
    let middle = ui.only.is_some() && y > area.y + 60.0 && y + 6.0 * line < area.bottom() - 110.0;
    let paint = || {
        for (i, sung) in lines.iter().enumerate().take(last).skip(first) {
            let away = (i as f32 - current.map_or(-1.0, |c| c as f32)).abs();
            let action = Action::Lyric(sung.from);
            let light = if ui.on(&action) { 0.9 } else { (0.52 - 0.06 * (away - 1.0)).max(0.2) };
            let high = side::verse(ui, sung, (Some(i) == current).then_some(at), look, line, rect(area.x, y, area.w, 0.0), (WHITE, WHITE.fade(light)), y > area.y - 300.0 && y < area.bottom());
            if Some(i) == current { ui.line.set(Some((i, y + ui.s.side_scroll - area.y, high))); }
            if y + high > area.y && y < area.bottom() { ui.hit(rect(area.x, y, area.w, high).cut(area), action); }
            y += high + gap;
        }
        // the last lines can stand in the middle too
        ui.side_height.set(y + area.h * 0.5 + ui.s.side_scroll - area.y);
    };
    if middle { d.clipped(area, paint) } else { d.faded(area, 60.0, 110.0, false, paint) }
}
