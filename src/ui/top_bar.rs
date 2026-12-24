use super::*;

const MATE: f32 = 34.0; // from one friend to the next

/// Where home and search begin: they stand in the middle of the window, but not under the buttons on the right.
fn middle(s: &State) -> (f32, f32) {
    let wide = (s.width / 2.0).clamp(350.0, 546.0);
    (((s.width - wide) / 2.0).max(244.41), ((s.width + wide) / 2.0).min(s.width - 227.12))
}

/// The friends at the left, each with the middle of the circle, and how many more there are than places.
pub fn mates(s: &State) -> (Vec<(f32, &Friend)>, usize) {
    if s.mini || s.cinema || s.strip || s.starting() || s.install.is_some() { return (vec![], 0); }
    let all = s.circle.mates(s.now_ms);
    let places = ((middle(s).0 - 106.0) / MATE).clamp(1.0, 8.0) as usize; // between the edge and the ring that turns while something loads
    let shown = if all.len() > places { places - 1 } else { all.len() };
    let more = all.len() - shown;
    (all.into_iter().take(shown).enumerate().map(|(n, f)| (30.0 + MATE * n as f32, f)).collect(), more)
}

/// Their photos, with a green ring while they listen. Tells where the next one would be.
fn friends(ui: &Ui, line: f32) -> f32 {
    let (d, (shown, more)) = (ui.d, mates(ui.s));
    let next = 30.0 + MATE * shown.len() as f32;
    for (x, friend) in shown {
        let (at, action) = ((x, line), Action::Mate(friend.id.clone()));
        let (on, plays) = (ui.on(&action), friend.plays(ui.s.now_ms.max(friend.at)));
        ui.face(&friend.cover, &friend.name, at, 13.0);
        if plays { d.border(Rect::around(at, 32.0, 32.0), 16.0, 1.8, profile::GREEN); } else { d.circle(at, 13.0, Color(ui.t.sky_top, 0.5 * (1.0 - on))); }
        if on > 0.0 && friend.track.is_some() { d.circle(at, 13.0, BLACK.fade(0.6 * on)); d.icon("play16", at, 12.0, WHITE.fade(on)); }
        ui.hit(Rect::around(at, MATE, 40.0), action);
    }
    if more > 0 {
        let area = Rect::around((next, line), 26.0, 26.0);
        d.fill(area, 13.0, ui.t.card.into());
        ui.glass(area, 13.0, &Action::Profile);
        d.text_at(&format!("+{more}"), SMALL, area.grow(4.0), ui.lit(&Action::Profile), Align::Center);
        ui.hit(Rect::around((next, line), MATE, 40.0), Action::Profile);
        return next + MATE;
    }
    next
}

pub fn draw(ui: &Ui) {
    let (d, middle) = (ui.d, 32.0);
    window_buttons(ui);
    if ui.s.starting() { return if ui.s.hello.is_none() { language(ui, ui.s.width - 162.87) }; }
    if ui.s.install.is_some() { return language(ui, ui.s.width - 118.0); }
    if ui.s.cinema { return; }
    if ui.s.mini { return ui.button("pip16", (24.0, middle), 16.0, 32.0, ui.dim(), Action::Mini); }
    let alone = ui.s.circle.all.is_empty();
    let next = friends(ui, if ui.s.update { 22.0 } else { middle }); // the news about a version is below them
    if ui.s.update {
        let (area, words) = (if alone { rect(32.73, middle - 16.0, 132.0, 32.0) } else { rect(16.0, 41.0, 132.0, 20.0) }, tr!("Доступно обновление", "Update available"));
        let [style, small] = [12, 11].map(|size| crate::assets::style(Face::Bold, size)); // Segoe UI is wider than the font of Spotify
        d.text(words, if alone && d.width(words, style) <= area.w { style } else { small }, area, Color([0xff, 0x4d, 0x4d], 1.0).mix(Color([0xff, 0x8a, 0x8a], 1.0), ui.on(&Action::Update)));
        ui.hit(area, Action::Update);
    } else if ui.s.busy {
        for i in 0..8 {
            let turn = (i as f32 + (ui.s.now_ms / 125 % 8) as f32) * std::f32::consts::FRAC_PI_4;
            d.circle((if alone { 145.1 } else { next + 2.0 } + 8.0 * turn.cos(), middle + 8.0 * turn.sin()), 0.8 + i as f32 * 0.17, ui.text());
        }
    }

    let (left, right) = self::middle(ui.s);
    let round = |x, name, size, action: Action| {
        d.circle((x, middle), 24.0, ui.t.card.into());
        ui.button(name, (x, middle), size, 48.0, ui.dim(), action);
    };
    round(left - 31.95, "gear24", 24.0, Action::Settings);
    round(left + 23.9, if ui.s.page == Page::Home { "homefull24" } else { "home24" }, 24.0, Action::Home);
    let field = rect(left + 55.7, middle - 24.0, right - left - 55.7, 48.0);
    d.fill(field, 24.0, ui.t.card.into());
    let focused = ui.s.focus == Some(Field::Search);
    ui.glass(field, 24.0, &Action::Focus(Field::Search));
    if focused { d.border(field, 24.0, 1.8, ui.text()); }
    d.icon("search24", (field.x + 23.6, middle), 24.0, if focused { ui.text() } else { ui.lit(&Action::Focus(Field::Search)) });
    ui.hit(field, Action::Focus(Field::Search));
    ui.field(Field::Search, rect(field.x + 47.3, field.y, field.w - 71.0, 48.0), NAME, tr!("Что хочешь включить?", "What do you want to play?"));

    let account = (ui.s.width - 162.87, middle);
    d.circle(account, 24.0, ui.t.card.into());
    ui.glass(Rect::around(account, 48.0, 48.0), 24.0, &Action::Profile);
    ui.face(&ui.s.me.cover, &ui.s.me.name, account, 16.0);
    ui.hit(Rect::around(account, 48.0, 48.0), Action::Profile);
}

/// Only in the window of the installation and in the first steps; later it is in the settings.
fn language(ui: &Ui, x: f32) {
    let (d, center) = (ui.d, (x, 32.0));
    d.circle(center, 24.0, ui.t.card.into());
    ui.glass(Rect::around(center, 48.0, 48.0), 24.0, &Action::Language);
    d.text_at(tr!("RU", "EN"), BODY_BOLD, Rect::around(center, 48.0, 32.0), ui.lit(&Action::Language), Align::Center);
    ui.hit(Rect::around(center, 48.0, 48.0), Action::Language);
}

fn window_buttons(ui: &Ui) {
    let d = ui.d;
    // the buttons of the window do not grow with the page: 10 pixels
    let pixel = 1.0 / d.scale;
    for (from_right, action) in [(112.0, Action::Minimize), (68.0, Action::Maximize), (23.0, Action::Close)] {
        let from_right = match (ui.s.install.is_some(), &action) { (true, Action::Maximize) => continue, (true, Action::Minimize) => 68.0, _ => from_right };
        let center = (ui.s.width - from_right / ZOOM, 35.0 / ZOOM);
        let area = Rect::around(center, 40.9, 32.0);
        let on = ui.on(&action);
        if on > 0.0 { d.fill(rect(area.x, 0.0, area.w, 48.0), 0.0, if action == Action::Close { Color([0xe8, 0x11, 0x23], on) } else { ui.text().fade(0.1 * on) }); }
        let (l, t) = (d.snap(center.0 - 5.0 * pixel), d.snap(center.1 - 5.0 * pixel));
        let half = pixel / 2.0;
        match action {
            Action::Minimize => d.fill(rect(l, t + 5.0 * pixel, 10.0 * pixel, pixel), 0.0, ui.text()),
            Action::Maximize => for r in [rect(l, t, 10.0 * pixel, pixel), rect(l, t + 9.0 * pixel, 10.0 * pixel, pixel), rect(l, t, pixel, 10.0 * pixel), rect(l + 9.0 * pixel, t, pixel, 10.0 * pixel)] { d.fill(r, 0.0, ui.text()) },
            _ => {
                d.line((l + half, t + half), (l + 10.0 * pixel - half, t + 10.0 * pixel - half), pixel * 0.85, ui.text());
                d.line((l + 10.0 * pixel - half, t + half), (l + half, t + 10.0 * pixel - half), pixel * 0.85, ui.text());
            }
        }
        ui.hit(rect(area.x, 0.0, area.w, 48.0), action);
    }
}
