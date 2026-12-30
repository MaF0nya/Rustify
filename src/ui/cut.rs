//! The bar of the song with its parts and the pieces that are skipped, and the window in which such a piece is chosen.
use super::*;
use crate::assets::{Face, style};
use crate::cuts;
use crate::listen;

const CUT: Color = Color([0xff, 0x5c, 0x7a], 1.0);

/// The bar in the player. The parts are apart by a small gap.
pub fn bar(ui: &Ui, area: Rect) {
    let d = ui.d;
    line(ui, area, false);
    if let Some(cutter) = ui.s.cutter.as_ref().filter(|c| !c.open) {
        let x = |ms: u32| area.x + area.w * ms as f32 / ui.s.length() as f32;
        let words = format!("{} – {}", cuts::time(cutter.from), cuts::time(cutter.to));
        let wide = d.width(&words, SMALL.even()) + 16.0;
        let plate = rect(((x(cutter.from) + x(cutter.to)) / 2.0 - wide / 2.0).clamp(4.0, ui.s.width - wide - 4.0), area.y - 34.0, wide, 24.0);
        d.fill(plate, 4.0, ui.t.card.into());
        d.text_at(&words, SMALL.even(), plate, ui.text(), Align::Center);
    }
    ui.hit(area.grow(6.0), Action::Slide(Bar::Progress));
}

/// Where the bar is: under the mouse it is a little higher.
pub fn swollen(state: &State, area: Rect) -> Rect { let on = on(state, &Action::Slide(Bar::Progress)); Rect { y: area.y - 0.5 * on, h: area.h + on, ..area } }

/// Its parts, all of them still to come or all of them over, and what is skipped.
pub fn line(ui: &Ui, area: Rect, over: bool) {
    let (d, s) = (ui.d, ui.s);
    let length = s.length();
    let x = |ms: u32| area.x + area.w * ms.min(length) as f32 / length as f32;
    let area = swollen(s, area);
    let color = if over { ui.text().mix(ui.accent(), ui.on(&Action::Slide(Bar::Progress))) } else { ui.text().fade(0.3) };
    let ends: Vec<u32> = s.parts.marks.iter().copied().filter(|m| *m < length).chain([length]).collect();
    let mut left = area.x;
    // the chorus stands out: thicker, and what has played covers only its middle
    if !over && let Some((from, to)) = s.chorus { d.fill(rect(x(from), area.y - 2.5, (x(to) - x(from)).max(3.0), area.h + 5.0), (area.h + 5.0) / 2.0, ui.accent().fade(0.75)); }
    for (n, end) in ends.iter().enumerate() {
        let right = x(*end) - if n + 1 < ends.len() { 1.0 } else { 0.0 };
        if right > left { d.fill(rect(left, area.y, right - left, area.h), (area.h / 2.0).min((right - left) / 2.0), color); }
        left = x(*end) + 1.0;
    }
    for (from, to) in &s.cuts { d.fill(rect(x(*from), area.y, (x(*to) - x(*from)).max(2.0), area.h), 1.0, CUT); }
    if let Some(cutter) = s.cutter.as_ref().filter(|c| !c.open) { d.fill(rect(x(cutter.from), area.y - 3.0, (x(cutter.to) - x(cutter.from)).max(1.0), area.h + 6.0), 2.0, CUT); }
}

pub fn window_area(state: &State) -> Rect { let wide = (state.width - 48.0).min(760.0); rect((state.width - wide) / 2.0, (state.height - 366.0) / 2.0, wide, 366.0) }
/// The columns of the picture. They stand at their moments of the song, so they move apart when it comes nearer, and new ones grow between them.
/// `color` tells how a moment looks, if at all. True if most of it is not known exactly.
fn sound(ui: &Ui, cutter: &cuts::Cutter, color: impl Fn(f32) -> Option<Color>) -> bool {
    let (d, s, wave) = (ui.d, ui.s, wave(ui.s));
    let length = s.length() as f32;
    let step = (4.0 * cutter.wide() / wave.w).log2().ceil().exp2().max(1.0);
    let apart = step / cutter.wide() * wave.w; // 4 to 8 units
    let grown = { let t = (apart / 4.0 - 1.0).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let known = s.wave.lock().unwrap();
    let (mut silent, mut count) = (0, 0);
    // the fine picture where it was heard already, else the coarse one
    let mut level = |from: f32, to: f32| { count += 1; listen::loudest(&known, from as u32, (to as u32).max(from as u32 + 1)).or_else(|| s.rough.get((from as u32 / listen::COARSE) as usize..((to as u32).div_ceil(listen::COARSE) as usize).min(s.rough.len())).and_then(|r| r.iter().copied().max()).filter(|l| *l > 0)).unwrap_or_else(|| { silent += 1; s.parts.loud.get(from as usize / 1000).copied().unwrap_or(0) }) as f32 / 255.0 };
    d.clipped(wave, || {
        let mut at = (cutter.view.0 / step).floor() * step;
        while at < cutter.view.1.min(length) {
            let (first, second) = (level(at, at + step / 2.0), level(at + step / 2.0, at + step));
            for (ms, level, grown) in [(at, first.max(second) + (first - first.max(second)) * grown, 1.0), (at + step / 2.0, second * grown, grown)] {
                let Some(color) = color(ms).filter(|_| grown > 0.02 && ms < length) else { continue };
                let high = 3.0 + (wave.h - 18.0) * level * level;
                d.bar(rect(wave.x + (ms - cutter.view.0) / cutter.wide() * wave.w + 1.0, wave.center().1 - high / 2.0, 2.0, high), color.fade(grown));
            }
            at += step;
        }
    });
    silent > count / 2
}

/// The borders of the parts, and the two ends that can be pulled.
fn ends(ui: &Ui, cutter: &cuts::Cutter) {
    let (d, s, wave) = (ui.d, ui.s, wave(ui.s));
    let seen = |ms: f32| Some(cutter.part(ms)).filter(|p| (0.0..=1.0).contains(p)).map(|p| wave.x + wave.w * p);
    for x in s.parts.marks.iter().filter(|m| **m < s.length()).filter_map(|m| seen(*m as f32)) { d.bar(rect(x - 0.5, wave.y, 1.0, wave.h), ui.accent().fade(0.55)); }
    for (ms, lit) in [(cutter.shown.0, 1.0 - cutter.lit), (cutter.shown.1, cutter.lit)] {
        let Some(x) = seen(ms) else { continue };
        d.bar(rect(x - 1.0, wave.y, 2.0, wave.h), CUT);
        d.bar(rect(x - 4.0, wave.center().1 - 14.0, 8.0, 28.0), CUT.mix(WHITE, lit));
    }
}

/// The picture as if all of it was heard already.
pub fn heard(ui: &Ui, cutter: &cuts::Cutter) {
    let (from, to) = cutter.shown;
    sound(ui, cutter, |ms| (ms < from || ms >= to).then(|| ui.text()));
    ends(ui, cutter);
}

/// The picture of the song, and below it the narrow one that shows which part of the song that is.
pub fn wave(state: &State) -> Rect { let area = window_area(state); rect(area.x + 24.0, area.y + 92.0, area.w - 48.0, 112.0) }
pub fn whole(state: &State) -> Rect { let wave = wave(state); rect(wave.x, wave.bottom() + 10.0, wave.w, 10.0) }

pub fn window(ui: &Ui, cutter: &cuts::Cutter) {
    let (d, s) = (ui.d, ui.s);
    ui.hit(rect(0.0, 0.0, s.width, s.height), Action::Behind);
    let area = window_area(s);
    d.fill(area, 8.0, ui.t.card.into());
    ui.hit(area, Action::Nothing);
    let (left, wide) = (area.x + 24.0, area.w - 48.0);
    d.text(tr!("Пропускать этот кусок", "Skip this part"), style(Face::Title, 24), rect(left, area.y + 16.0, wide, 32.0), ui.text());
    d.text(tr!("Тяни за края. Колесо приближает, щелчок включает с этого места, двойной берёт целую часть песни", "Drag the edges. The wheel zooms, a click plays from there, a double click takes a whole section"), SMALL, rect(left, area.y + 50.0, wide, 20.0), ui.dim());

    let (wave, length) = (wave(s), s.length());
    let x = |ms: f32| wave.x + wave.w * cutter.part(ms).clamp(0.0, 1.0);
    let (from, to) = cutter.shown;
    d.fill(wave, 4.0, BLACK.fade(0.25));
    for (n, cut) in s.cuts.iter().enumerate() { let (from, to) = (x(cut.0 as f32), x(cut.1 as f32)); if Some(n) != cutter.old && to > from { d.fill(rect(from, wave.y, to - from, wave.h), 0.0, CUT.fade(0.2)); } }
    if x(to) > x(from) { d.fill(rect(x(from), wave.y, x(to) - x(from), wave.h), 0.0, CUT.fade(0.3)); }
    let silent = sound(ui, cutter, |ms| Some(if ms >= from && ms < to { CUT } else { ui.text().fade(0.45) }));
    ends(ui, cutter);
    ui.hit(wave.grow(6.0), Action::Wave);

    let whole = whole(s);
    let place = |ms: f32| whole.x + whole.w * (ms / length as f32).min(1.0);
    d.fill(whole, 5.0, BLACK.fade(0.25));
    d.fill(rect(place(from), whole.y + 3.0, (place(to) - place(from)).max(2.0), 4.0), 1.0, CUT);
    let window = rect(place(cutter.view.0), whole.y, (place(cutter.view.1) - place(cutter.view.0)).max(8.0), whole.h);
    d.fill(window, 5.0, ui.text().fade(0.16 + 0.1 * ui.on(&Action::Look)));
    d.border(window, 5.0, 1.0, ui.text().fade(0.5));
    ui.hit(whole.grow(4.0), Action::Look);

    // the two ends: a press goes near to one of them
    let below = whole.bottom() + 12.0;
    let mut at = left;
    for (end, words, ms) in [(false, tr!("Начало", "Start"), cutter.from), (true, tr!("Конец", "End"), cutter.to)] {
        let words = format!("{words}  {}", cuts::exact(ms));
        let action = Action::CutEnd(end);
        let chip = rect(at, below, d.width(&words, BODY.even()) + 28.0, 30.0);
        d.fill(chip, 15.0, ui.text().fade(0.08));
        ui.glass(chip, 15.0, &action);
        d.border(chip, 15.0, 1.0, CUT.fade(if end { cutter.lit } else { 1.0 - cutter.lit }));
        d.text_at(&words, BODY.even(), chip, ui.text(), Align::Center);
        ui.hit(chip, action);
        at = chip.right() + 8.0;
    }
    let step = cutter.step();
    let skipped = cutter.to - cutter.from;
    d.text(&trf!("пропустится {},{:03} с", "{}.{:03} s skipped", skipped / 1000, skipped % 1000), SMALL.even(), rect(at + 4.0, below + 5.0, 180.0, 20.0), ui.dim());
    d.text_at(&trf!("← → по {step} мс", "← → by {step} ms"), SMALL, rect(left, below + 5.0, wide, 20.0), ui.dim(), Align::Right);
    // from far the coarse picture is as good
    if silent && cutter.wide() < 60_000.0 { d.text(tr!("Точный график появится, когда это место хоть раз прозвучит", "The exact graph appears once this place has been played"), SMALL, rect(left, below + 38.0, wide, 20.0), ui.dim()); }
    let y = area.bottom() - 60.0;
    let next = front::pill(ui, tr!("Сохранить", "Save"), area.right() - 24.0, y, true, Action::SaveCut);
    front::pill(ui, tr!("Отмена", "Cancel"), next, y, false, Action::CloseCut);
    let try_wide = d.width(tr!("Послушать стык", "Preview"), BODY_BOLD) + 40.0;
    front::pill(ui, tr!("Послушать стык", "Preview"), left - 16.0 + try_wide, y, false, Action::TryCut);
    if cutter.old.is_some() { front::pill(ui, tr!("Удалить", "Delete"), left - 16.0 + try_wide + 8.0 + d.width(tr!("Удалить", "Delete"), BODY_BOLD) + 40.0, y, false, Action::DeleteCut); }
}
