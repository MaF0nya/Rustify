use super::*;

pub fn draw(ui: &Ui) {
    let (d, middle) = (ui.d, 32.0);
    window_buttons(ui);
    if ui.s.mini { return ui.button("pip16", (24.0, middle), 16.0, 32.0, ui.dim(), Action::Mini); }
    ui.button("dots16", (32.7, middle), 20.0, 40.0, ui.text(), Action::WindowMenu);
    if ui.s.update {
        let (area, words) = (rect(51.0, middle - 16.0, 132.0, 32.0), "Доступно обновление");
        let [style, small] = [12, 11].map(|size| crate::assets::style(Face::Bold, size)); // Segoe UI is wider than the font of Spotify
        d.text(words, if d.width(words, style) <= area.w { style } else { small }, area, Color(if ui.on(&Action::Update) { [0xff, 0x8a, 0x8a] } else { [0xff, 0x4d, 0x4d] }, 1.0));
        ui.hit(area, Action::Update);
    } else if ui.s.busy {
        for i in 0..8 {
            let turn = (i as f32 + (ui.s.now_ms / 125 % 8) as f32) * std::f32::consts::FRAC_PI_4;
            d.circle((145.1 + 8.0 * turn.cos(), middle + 8.0 * turn.sin()), 0.8 + i as f32 * 0.17, ui.text());
        }
    }

    // home and search stand in the middle of the window, but not under the buttons on the right
    let wide = (ui.s.width / 2.0).clamp(350.0, 546.0);
    let right = ((ui.s.width + wide) / 2.0).min(ui.s.width - 282.97);
    let left = ((ui.s.width - wide) / 2.0).max(244.41);
    let round = |x, name, size, action: Action| {
        d.circle((x, middle), if ui.on(&action) { 25.0 } else { 24.0 }, ui.t.card.into());
        ui.button(name, (x, middle), size, 48.0, ui.dim(), action);
    };
    round(left - 31.95, "cart24", 24.0, Action::Themes);
    round(left + 23.9, if ui.s.page == Page::Home { "homefull24" } else { "home24" }, 24.0, Action::Home);
    let field = rect(left + 55.7, middle - 24.0, right - left - 55.7, 48.0);
    d.fill(field, 24.0, ui.t.card.into());
    let focused = ui.s.focus == Some(Field::Search);
    if focused { d.border(field, 24.0, 1.8, ui.text()); }
    d.icon("search24", (field.x + 23.6, middle), 24.0, if focused || ui.on(&Action::Focus(Field::Search)) { ui.text() } else { ui.dim() });
    ui.hit(field, Action::Focus(Field::Search));
    ui.field(Field::Search, rect(field.x + 47.3, field.y, field.w - 145.0, 48.0), NAME, "Что хочешь включить?");
    d.fill(rect(field.right() - 52.6, middle - 12.0, 0.9, 24.0), 0.0, ui.dim().fade(0.5));
    ui.button("browse24", (field.right() - 28.2, middle), 24.0, 40.0, ui.dim(), Action::Browse);

    let account = (ui.s.width - 162.87, middle);
    d.circle(account, if ui.on(&Action::Account) { 25.0 } else { 24.0 }, ui.t.card.into());
    d.circle(account, 16.0, Color([0xff, 0x64, 0x37], 1.0));
    let letter = ui.s.me.name.chars().next().map_or(String::new(), |c| c.to_uppercase().to_string());
    d.text_at(&letter, BODY_BOLD, Rect::around(account, 32.0, 32.0), BLACK, Align::Center);
    ui.hit(Rect::around(account, 48.0, 48.0), Action::Account);

}

fn window_buttons(ui: &Ui) {
    let d = ui.d;
    // the buttons of the window do not grow with the page: 10 pixels
    let pixel = 1.0 / d.scale;
    for (from_right, action) in [(112.0, Action::Minimize), (68.0, Action::Maximize), (23.0, Action::Close)] {
        let center = (ui.s.width - from_right / ZOOM, 35.0 / ZOOM);
        let area = Rect::around(center, 40.9, 32.0);
        if ui.on(&action) { d.fill(rect(area.x, 0.0, area.w, 48.0), 0.0, if action == Action::Close { Color([0xe8, 0x11, 0x23], 1.0) } else { ui.text().fade(0.1) }); }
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
