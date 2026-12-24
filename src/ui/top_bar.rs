use super::*;

pub fn draw(ui: &Ui) {
    let (d, middle) = (ui.d, 32.0);
    window_buttons(ui);
    if ui.s.starting() { return if ui.s.hello.is_none() { language(ui, ui.s.width - 162.87) }; }
    if ui.s.install.is_some() { return language(ui, ui.s.width - 118.0); }
    if ui.s.cinema { return; }
    if ui.s.mini { return ui.button("pip16", (24.0, middle), 16.0, 32.0, ui.dim(), Action::Mini); }
    if ui.s.update {
        let (area, words) = (rect(32.73, middle - 16.0, 132.0, 32.0), tr!("Доступно обновление", "Update available"));
        let [style, small] = [12, 11].map(|size| crate::assets::style(Face::Bold, size)); // Segoe UI is wider than the font of Spotify
        d.text(words, if d.width(words, style) <= area.w { style } else { small }, area, Color([0xff, 0x4d, 0x4d], 1.0).mix(Color([0xff, 0x8a, 0x8a], 1.0), ui.on(&Action::Update)));
        ui.hit(area, Action::Update);
    } else if ui.s.busy {
        for i in 0..8 {
            let turn = (i as f32 + (ui.s.now_ms / 125 % 8) as f32) * std::f32::consts::FRAC_PI_4;
            d.circle((145.1 + 8.0 * turn.cos(), middle + 8.0 * turn.sin()), 0.8 + i as f32 * 0.17, ui.text());
        }
    }

    // home and search stand in the middle of the window, but not under the buttons on the right
    let wide = (ui.s.width / 2.0).clamp(350.0, 546.0);
    let right = ((ui.s.width + wide) / 2.0).min(ui.s.width - 227.12);
    let left = ((ui.s.width - wide) / 2.0).max(244.41);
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
    ui.glass(Rect::around(account, 48.0, 48.0), 24.0, &Action::Account);
    // like Spotify: the letter stands for those who have no photo, and until it is there
    if d.image(&ui.s.me.cover, Rect::around(account, 32.0, 32.0), 16.0) != Shown::Yes {
        d.circle(account, 16.0, Color([0xff, 0x64, 0x37], 1.0));
        let letter = ui.s.me.name.chars().next().map_or(String::new(), |c| c.to_uppercase().to_string());
        d.text_at(&letter, BODY_BOLD, Rect::around(account, 32.0, 32.0), BLACK, Align::Center);
    }
    ui.hit(Rect::around(account, 48.0, 48.0), Action::Account);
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
