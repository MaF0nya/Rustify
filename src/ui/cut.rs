//! The bar of the song with its parts and the pieces that are skipped, and the window in which such a piece is chosen.
use super::*;
use crate::assets::{Face, style};
use crate::cuts;
use crate::listen;

const CUT: Color = Color([0xff, 0x5c, 0x7a], 1.0);

/// The bar in the player. The parts are apart by a small gap.
pub fn bar(ui: &Ui, area: Rect) {
    let (d, s) = (ui.d, ui.s);
    let length = s.length();
    let (on, x) = (ui.on(&Action::Slide(Bar::Progress)), |ms: u32| area.x + area.w * ms.min(length) as f32 / length as f32);
    let area = Rect { y: area.y - 0.5 * on, h: area.h + on, ..area };
    let now = x(s.position());
    let ends: Vec<u32> = s.parts.marks.iter().copied().filter(|m| *m < length).chain([length]).collect();
    let mut left = area.x;
    for (n, end) in ends.iter().enumerate() {
        let right = x(*end) - if n + 1 < ends.len() { 1.0 } else { 0.0 };
        if right > left {
            let radius = (area.h / 2.0).min((right - left) / 2.0);
            d.fill(rect(left, area.y, right - left, area.h), radius, ui.text().fade(0.3));
            if now > left { d.fill(rect(left, area.y, now.min(right) - left, area.h), radius.min((now.min(right) - left) / 2.0), ui.text().mix(ui.accent(), on)); }
        }
        left = x(*end) + 1.0;
    }
    for (from, to) in &s.cuts { d.fill(rect(x(*from), area.y, (x(*to) - x(*from)).max(2.0), area.h), 1.0, CUT); }
    if let Some(cutter) = s.cutter.as_ref().filter(|c| !c.open) {
        let chosen = rect(x(cutter.from), area.y - 3.0, (x(cutter.to) - x(cutter.from)).max(1.0), area.h + 6.0);
        d.fill(chosen, 2.0, CUT);
        let words = format!("{} – {}", cuts::time(cutter.from), cuts::time(cutter.to));
        let wide = d.width(&words, SMALL.even()) + 16.0;
        let plate = rect((chosen.center().0 - wide / 2.0).clamp(4.0, s.width - wide - 4.0), area.y - 34.0, wide, 24.0);
        d.fill(plate, 4.0, ui.t.card.into());
        d.text_at(&words, SMALL.even(), plate, ui.text(), Align::Center);
    }
    if on > 0.0 { d.circle((now, area.center().1), 6.0 * on, WHITE); }
    ui.hit(area.grow(6.0), Action::Slide(Bar::Progress));
}

pub fn window_area(state: &State) -> Rect { let wide = (state.width - 48.0).min(760.0); rect((state.width - wide) / 2.0, (state.height - 366.0) / 2.0, wide, 366.0) }
/// The picture of the song, and below it the narrow one that shows which part of the song that is.
pub fn wave(state: &State) -> Rect { let area = window_area(state); rect(area.x + 24.0, area.y + 92.0, area.w - 48.0, 112.0) }
pub fn whole(state: &State) -> Rect { let wave = wave(state); rect(wave.x, wave.bottom() + 10.0, wave.w, 10.0) }

pub fn window(ui: &Ui, cutter: &cuts::Cutter) {
    let (d, s) = (ui.d, ui.s);
    ui.hit(rect(0.0, 0.0, s.width, s.height), Action::CloseCut);
    let area = window_area(s);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let (left, wide) = (area.x + 24.0, area.w - 48.0);
    d.text("Пропускать этот кусок", style(Face::Title, 24), rect(left, area.y + 16.0, wide, 32.0), ui.text());
    d.text("Тяни за края. Колесо приближает, щелчок включает с этого места, двойной берёт целую часть песни", SMALL, rect(left, area.y + 50.0, wide, 20.0), ui.dim());

    let (wave, length) = (wave(s), s.length());
    let x = |ms: u32| wave.x + wave.w * cutter.part(ms).clamp(0.0, 1.0);
    let seen = |ms: u32| (0.0..=1.0).contains(&cutter.part(ms));
    d.fill(wave, 4.0, BLACK.fade(0.25));
    for (n, (from, to)) in s.cuts.iter().enumerate() { if Some(n) != cutter.old && x(*to) > x(*from) { d.fill(rect(x(*from), wave.y, x(*to) - x(*from), wave.h), 0.0, CUT.fade(0.2)); } }
    if x(cutter.to) > x(cutter.from) { d.fill(rect(x(cutter.from), wave.y, x(cutter.to) - x(cutter.from), wave.h), 0.0, CUT.fade(0.3)); }
    let count = (wave.w / 4.0) as u32;
    let sound = s.wave.lock().unwrap();
    let mut silent = 0;
    for n in 0..count {
        let (from, to) = (cutter.at(n as f32 / count as f32), cutter.at((n + 1) as f32 / count as f32));
        // the fine picture where it was heard already, else the coarse one
        let level = listen::loudest(&sound, from, to).unwrap_or_else(|| { silent += 1; s.parts.loud.get(from as usize / 1000).copied().unwrap_or(0) }) as f32 / 255.0;
        let high = 3.0 + (wave.h - 18.0) * level * level;
        let color = if from >= cutter.from && from < cutter.to { CUT } else if from < s.position() { ui.text() } else { ui.text().fade(0.45) };
        d.fill(rect(wave.x + n as f32 * 4.0 + 1.0, wave.center().1 - high / 2.0, 2.0, high), 1.0, color);
    }
    drop(sound);
    for mark in s.parts.marks.iter().filter(|m| **m < length && seen(**m)) { d.fill(rect(x(*mark) - 0.5, wave.y, 1.0, wave.h), 0.0, ui.accent().fade(0.55)); }
    if seen(s.position()) { d.fill(rect(x(s.position()) - 0.75, wave.y - 3.0, 1.5, wave.h + 6.0), 0.0, WHITE); }
    for (end, ms) in [(false, cutter.from), (true, cutter.to)] {
        if !seen(ms) { continue; }
        d.fill(rect(x(ms) - 1.0, wave.y, 2.0, wave.h), 0.0, CUT);
        d.fill(rect(x(ms) - 4.0, wave.center().1 - 14.0, 8.0, 28.0), 4.0, if end == cutter.end { WHITE } else { CUT });
    }
    ui.hit(wave.grow(6.0), Action::Wave);

    let whole = whole(s);
    let place = |ms: u32| whole.x + whole.w * ms.min(length) as f32 / length as f32;
    d.fill(whole, 5.0, BLACK.fade(0.25));
    d.fill(rect(place(cutter.from), whole.y + 3.0, (place(cutter.to) - place(cutter.from)).max(2.0), 4.0), 1.0, CUT);
    let window = rect(place(cutter.view.0), whole.y, (place(cutter.view.1) - place(cutter.view.0)).max(8.0), whole.h);
    d.fill(window, 5.0, ui.text().fade(0.16 + 0.1 * ui.on(&Action::Look)));
    d.border(window, 5.0, 1.0, ui.text().fade(0.5));
    ui.hit(whole.grow(4.0), Action::Look);

    // the two ends: a press goes near to one of them
    let below = whole.bottom() + 12.0;
    let mut at = left;
    for (end, words, ms) in [(false, "Начало", cutter.from), (true, "Конец", cutter.to)] {
        let words = format!("{words}  {}", cuts::exact(ms));
        let action = Action::CutEnd(end);
        let chip = rect(at, below, d.width(&words, BODY.even()) + 28.0, 30.0);
        d.fill(chip, 15.0, ui.text().fade(0.08 + 0.08 * ui.on(&action)));
        if end == cutter.end { d.border(chip, 15.0, 1.0, CUT); }
        d.text_at(&words, BODY.even(), chip, ui.text(), Align::Center);
        ui.hit(chip, action);
        at = chip.right() + 8.0;
    }
    let step = cutter.step();
    let skipped = cutter.to - cutter.from;
    d.text(&format!("пропустится {},{:03} с", skipped / 1000, skipped % 1000), SMALL.even(), rect(at + 4.0, below + 5.0, 180.0, 20.0), ui.dim());
    d.text_at(&format!("← → по {step} мс"), SMALL, rect(left, below + 5.0, wide, 20.0), ui.dim(), Align::Right);
    // from far the coarse picture is as good
    if silent > count / 2 && cutter.view.1 - cutter.view.0 < 60_000 { d.text("Точный график появится, когда это место хоть раз прозвучит", SMALL, rect(left, below + 38.0, wide, 20.0), ui.dim()); }
    let y = area.bottom() - 60.0;
    let next = front::pill(ui, "Сохранить", area.right() - 24.0, y, true, Action::SaveCut);
    front::pill(ui, "Отмена", next, y, false, Action::CloseCut);
    let try_wide = d.width("Послушать стык", BODY_BOLD) + 40.0;
    front::pill(ui, "Послушать стык", left - 16.0 + try_wide, y, false, Action::TryCut);
    if cutter.old.is_some() { front::pill(ui, "Удалить", left - 16.0 + try_wide + 8.0 + d.width("Удалить", BODY_BOLD) + 40.0, y, false, Action::DeleteCut); }
}
