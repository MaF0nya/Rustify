//! The lyrics over the whole window, after Beautiful Lyrics: the turning cover and the player beside them, or above and below in a narrow window.
use super::*;
use crate::assets::{Face, style};
use crate::verses::Look;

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
pub fn title(state: &State) -> Rect { plan(state).title }

pub fn draw(ui: &Ui) {
    let (d, plan) = (ui.d, plan(ui.s));
    let Some(track) = &ui.s.now.track else { return };
    let (side, large) = if plan.center { (Align::Center, 28) } else { (Align::Left, 22) };
    d.text_at(&track.name, style(Face::Title, large), rect(plan.title.x, plan.title.y, plan.title.w, 32.0), WHITE, side);
    d.text_at(&track.artist_names(), NAME, rect(plan.title.x, plan.title.y + 32.0, plan.title.w, 22.0), WHITE.fade(0.7), side);
    player::times(ui, plan.progress);
    player::buttons(ui, plan.progress.center().0, plan.buttons);
    let (x, line) = if plan.center { (plan.progress.center().0, plan.buttons + 38.0) } else { (plan.title.x, 158.0) };
    if line < ui.s.height - 12.0 { player::away(ui, x, line, plan.center); }
    ui.button("cross16", (32.7, 32.0), 16.0, 40.0, WHITE, Action::Cinema);
    lyrics(ui);
}

pub fn lyrics(ui: &Ui) {
    let area = words(ui.s);
    let note = |words: &str| { ui.d.text_at(words, style(Face::Title, 24), area, WHITE.fade(0.6), Align::Center); };
    match &ui.s.lyrics {
        Lyrics::None => {}
        Lyrics::Loading => note(tr!("Ищу текст…", "Looking for lyrics…")),
        Lyrics::Missing => note(tr!("Текста этого трека нет", "No lyrics for this track")),
        Lyrics::Timed(_) | Lyrics::Plain(_) => ui.hit(area, Action::Words),
    }
}

/// How the lyrics look in the large view.
pub fn look(state: &State, scale: f32) -> Look {
    let large = if state.width < 1100.0 { 30 } else { 38 };
    Look { area: words(state), style: style(Face::Title, large), line: large as f32 * 1.24, gap: large as f32 * 0.55, top: 40.0, light: WHITE, dim: 0.45, large: true, scale }
}
