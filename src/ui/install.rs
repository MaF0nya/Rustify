//! The window of the file that was given away: where the program goes, where the music is kept, and what else is wanted.
use super::*;
use super::front::{field, pill};
use crate::assets::{Face, style};

pub fn draw(ui: &Ui, plan: &Install) {
    let (d, left, wide) = (ui.d, 44.0, ui.s.width - 88.0);
    let mut page = setup::Page { ui, seen: rect(0.0, 0.0, ui.s.width, ui.s.height), left, wide, y: 72.0 };
    d.text(tr!("Установка Rustify", "Install Rustify"), style(Face::Heavy, 32), rect(left, page.y, wide, 42.0), ui.text());
    page.y += 58.0;
    if let Some(home) = &plan.found {
        page.y += d.paragraph(tr!("Rustify уже есть на этом компьютере. Он обновится на том же месте, а вход, настройки и музыка в кэше останутся.", "Rustify is already on this computer. It will be updated in the same place, and your login, settings and cached music will stay."), BODY, 21.0, left, page.y, wide, ui.dim()) + 14.0;
        d.text(home, BODY, rect(left, page.y, wide, 22.0), ui.text());
    } else {
        for (what, words, hint, note) in [
            (Field::Place, tr!("Папка программы", "Program folder"), "", tr!("Нужно около 50 МБ", "Needs about 50 MB")),
            (Field::Cache, tr!("Папка для кэша музыки", "Folder for cached music"), tr!("Вместе с программой", "Together with the program"), tr!("Сыгранные треки лежат здесь, чтобы не качать их заново. До 10 ГБ", "Played tracks are kept here, so that they are not downloaded again. Up to 10 GB")),
        ] {
            page.head(words);
            let next = pill(ui, tr!("Обзор", "Browse"), left + wide, page.y, false, Action::Browse(what));
            field(ui, what, rect(left, page.y, next - left, 40.0), hint);
            page.y += 46.0;
            page.note(note);
            page.y += 10.0;
        }
        page.switch(tr!("Ярлык на рабочем столе", "Desktop shortcut"), plan.desktop, Action::WantDesktop);
        page.switch(tr!("Запускать вместе с Windows", "Start with Windows"), plan.autostart, Action::WantAutostart);
    }
    let y = ui.s.height - 64.0;
    let words = if plan.busy { tr!("Устанавливаю…", "Installing…") } else if plan.found.is_some() { tr!("Обновить", "Update") } else { tr!("Установить", "Install") };
    let end = pill(ui, words, left + wide, y, true, if plan.busy { Action::Nothing } else { Action::PutHere });
    d.paragraph(&plan.wrong, BODY, 20.0, left, y, end - left - 12.0, setup::RED);
}
