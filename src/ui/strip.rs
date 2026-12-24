//! The narrow player over all windows: the cover, the name, three buttons and the bar of the song. Everything else of it moves the window.
use super::*;

pub const SIZE: (f32, f32) = (400.0, 76.0);

pub fn seat() -> ((f32, f32), f32) { ((39.0, 38.0), 27.0) }
pub fn progress() -> Rect { rect(82.0, 62.0, 300.0, 4.0) }

pub fn draw(ui: &Ui) {
    let (d, line) = (ui.d, 31.0);
    if let Some(track) = &ui.s.now.track {
        d.text(&track.name, BODY_BOLD, rect(82.0, 12.0, 136.0, 20.0), ui.text());
        d.text(&track.artist_names(), SMALL, rect(82.0, 31.0, 136.0, 18.0), ui.dim());
        cut::bar(ui, progress());
    }
    ui.button("previous16", (240.0, line), 16.0, 32.0, ui.dim(), Action::Previous);
    let radius = 16.0 + 0.8 * ui.on(&Action::PlayPause);
    d.circle((274.0, line), radius, WHITE);
    ui.bright_glass(Rect::around((274.0, line), 2.0 * radius, 2.0 * radius), radius, &Action::PlayPause);
    d.icon(if ui.s.now.playing { "pause16" } else { "play16" }, (274.0, line), 16.0, Color(ui.t.sky_bottom, 1.0));
    ui.hit(Rect::around((274.0, line), 32.0, 32.0), Action::PlayPause);
    ui.button("next16", (308.0, line), 16.0, 32.0, ui.dim(), Action::Next);
    ui.button("microphone16", (344.0, line), 16.0, 32.0, ui.dim(), Action::Large);
    ui.button("pip16", (376.0, line), 16.0, 32.0, ui.dim(), Action::Mini);
}
