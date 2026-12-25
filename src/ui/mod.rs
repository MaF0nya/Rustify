//! The interface. Every part draws itself and notes in `hits` what can be pressed where; the last note wins.
pub mod cinema;
pub mod cut;
pub mod front;
pub mod hello;
mod install;
pub mod pages;
pub mod player;
pub mod playlist;
mod profile;
pub mod setup;
pub mod side;
pub mod strip;
mod top_bar;

use crate::assets::{Assets, Face, Style, style};
use crate::draw::*;
use crate::model::*;
use crate::theme::Theme;
use std::cell::{Cell, RefCell};

pub const SMALL: Style = style(Face::Text, 12);
pub const BODY: Style = style(Face::Text, 14);
pub const BODY_BOLD: Style = style(Face::Bold, 14);
pub const NAME: Style = style(Face::Text, 16);

pub struct Ui<'a> {
    pub d: &'a Draw<'a>, pub s: &'a State, pub t: &'a Theme, pub hits: RefCell<Vec<(Rect, Action)>>,
    side_height: Cell<f32>, page_height: Cell<f32>, bars: Cell<Option<((f32, f32), Rect)>>, fields: RefCell<Vec<Written>>, glass: RefCell<Vec<Rect>>,
}

/// The text in a field: where it begins, how it looks, and what it is.
pub type Written = (Field, f32, Style, String);

/// What the picture tells about itself: what can be pressed, how high its parts are, where the jumping bars are and in which part they are seen, the texts in the fields, and where the light follows the mouse.
pub struct Drawn { pub hits: Vec<(Rect, Action)>, pub side_height: f32, pub page_height: f32, pub bars: Option<((f32, f32), Rect)>, pub fields: Vec<Written>, pub glass: Vec<Rect> }

/// Where the columns are, in units. The right column keeps its width, the left one takes the rest.
#[derive(Clone, Copy)]
pub struct Columns { pub left: f32, pub right: f32, pub side: f32, pub shift: f32 }

/// "110 %" in Spotify: one half step of Chromium, the square root of 1.2.
pub const ZOOM: f32 = 1.095_445_1;
pub const DESIGN_WIDTH: f32 = 960.0 / ZOOM; // the window on the user's screenshot
pub const TOP: f32 = 64.0; // the height of the top bar

impl<'a> Ui<'a> {
    fn new(state: &'a State, d: &'a Draw<'a>, theme: &'a Theme) -> Ui<'a> {
        Ui { d, s: state, t: theme, hits: RefCell::new(Vec::new()), side_height: Cell::new(0.0), page_height: Cell::new(0.0), bars: Cell::new(None), fields: Default::default(), glass: Default::default() }
    }
    fn drawn(self) -> Drawn { Drawn { hits: self.hits.into_inner(), side_height: self.side_height.get(), page_height: self.page_height.get(), bars: self.bars.get(), fields: self.fields.into_inner(), glass: self.glass.into_inner() } }
    pub fn text(&self) -> Color { self.t.text.into() }
    pub fn dim(&self) -> Color { self.t.subtext.into() }
    pub fn accent(&self) -> Color { self.t.button.into() }
    /// How much something is lit because the mouse is over it: 0 to 1, it comes and goes softly.
    pub fn on(&self, action: &Action) -> f32 { on(self.s, action) }
    /// A colour that becomes the one of the text under the mouse.
    pub fn lit(&self, action: &Action) -> Color { self.dim().mix(self.text(), self.on(action)) }
    pub fn hit(&self, area: Rect, action: Action) { if area.w > 0.0 && area.h > 0.0 { self.hits.borrow_mut().push((area, action)); } }

    /// The glass on a button, under its icon or words.
    pub fn glass(&self, area: Rect, radius: f32, action: &Action) { self.shine(area, radius, action, false); }
    /// The same on a button that is bright itself.
    pub fn bright_glass(&self, area: Rect, radius: f32, action: &Action) { self.shine(area, radius, action, true); }
    fn shine(&self, area: Rect, radius: f32, action: &Action, bright: bool) {
        self.glass.borrow_mut().push(area);
        let (on, (x, y)) = (self.on(action), self.s.mouse);
        if on > 0.0 && area.grow(30.0).holds(x, y) { self.d.glass(area, radius, (x, y), on, self.text(), bright); } // two buttons can do the same: only the one at the mouse shines
    }

    /// An icon to press: brighter under the mouse.
    pub fn button(&self, name: &str, center: (f32, f32), size: f32, reach: f32, color: Color, action: Action) {
        let color = if color == self.dim() { self.lit(&action) } else { color };
        let area = Rect::around(center, reach, reach);
        self.glass(area, reach / 2.0, &action);
        self.d.icon(name, center, size, color);
        self.hit(area, action);
    }

    /// The cover, or a plate with a note.
    pub fn cover(&self, address: &str, area: Rect, radius: f32) {
        let shown = self.d.image(address, area, radius);
        if shown == Shown::Yes { return; }
        self.d.fill(area, radius, self.t.card.into());
        if shown == Shown::Missing { self.d.icon(if area.w > 60.0 { "note24" } else { "note16" }, area.center(), (area.w * 0.4).round(), self.dim()); }
    }

    /// Somebody's photo. Like Spotify: the letter stands for those who have none, and until it is there.
    pub fn face(&self, cover: &str, name: &str, center: (f32, f32), radius: f32) {
        let area = Rect::around(center, radius * 2.0, radius * 2.0);
        if self.d.image(cover, area, radius) == Shown::Yes { return; }
        self.d.circle(center, radius, Color([0xff, 0x64, 0x37], 1.0));
        let letter = name.chars().next().map_or(String::new(), |c| c.to_uppercase().to_string());
        self.d.text_at(&letter, if radius > 30.0 { style(Face::Heavy, 32) } else { BODY_BOLD }, area, BLACK, Align::Center);
    }

    /// A line of a slider with its filled part.
    pub fn slider(&self, area: Rect, part: f32, bar: Bar) {
        let on = self.on(&Action::Slide(bar));
        self.d.fill(area, area.h / 2.0, self.text().fade(0.3));
        let filled = rect(area.x, area.y, area.w * part.clamp(0.0, 1.0), area.h);
        if filled.w > 0.0 { self.d.fill(filled, area.h / 2.0, self.text().mix(self.accent(), on)); }
        if on > 0.0 { self.d.circle((filled.right(), area.center().1), 6.0 * on, WHITE); }
        self.hit(area.grow(6.0), Action::Slide(bar));
    }

    /// The text of a field with its caret; `hint` while it is empty.
    pub fn field(&self, field: Field, area: Rect, style: Style, hint: &str) {
        let d = self.d;
        let empty = Input::default();
        let input = self.s.inputs.get(&field).unwrap_or(&empty);
        let hidden = Input { text: "•".repeat(input.text.chars().count()), ..input.clone() };
        let input = if field == Field::Key { &hidden } else { input };
        let focused = self.s.focus == Some(field);
        self.hit(area, Action::Focus(field));
        let caret_seen = focused && !self.s.caret_hidden;
        if input.text.is_empty() { d.text(hint, style, area, self.dim()); if caret_seen { self.caret(area, area.x, style); } return; }
        // the text moves to the left when its caret would leave the field
        let to = |letter: usize| d.width(&format!("{}|", input.part(0, letter)), style) - d.width("|", style);
        let left = if focused { (to(input.caret) - area.w + 4.0).max(0.0) } else { 0.0 };
        self.fields.borrow_mut().push((field, area.x - left, style, input.text.clone()));
        if !focused { d.text(&input.text, style, area, self.text()); return; }
        let (from, end) = input.selected();
        d.clipped(area, || {
            if from < end { d.fill(rect(area.x + to(from) - left, area.center().1 - 11.0, to(end) - to(from), 22.0), 2.0, self.accent().fade(0.35)); }
            d.text(&input.text, style, rect(area.x - left, area.y, d.width(&input.text, style) + 20.0, area.h), self.text());
            if from == end && caret_seen { self.caret(area, area.x + to(end) - left, style); }
        });
    }
    fn caret(&self, area: Rect, x: f32, style: Style) { self.d.fill(rect(x, area.center().1 - style.size() * 0.65, 1.0, style.size() * 1.3), 0.0, self.text()); }
}

pub fn columns(state: &State) -> Columns {
    let shift = if state.mini { 14.6 - 528.55 } else { state.width - DESIGN_WIDTH };
    Columns { left: 32.73, right: 488.42 + shift, side: 528.55 + shift, shift }
}

/// The part of the window with the page.
pub fn page_area(state: &State) -> Rect { let c = columns(state); rect(8.0, TOP, c.right + 16.0, state.height - 8.0 - TOP) }

pub fn draw(state: &State, d: &Draw, theme: &Theme) -> Drawn {
    let ui = Ui::new(state, d, theme);
    if state.strip { strip::draw(&ui); return ui.drawn(); }
    if let Some(plan) = &state.install { install::draw(&ui, plan); } else if state.cinema { cinema::draw(&ui); } else { window(&ui); }
    top_bar::draw(&ui);
    ui.drawn()
}

/// How many sheets can lie over the window: the message, the two dialogs, the window of a cut, the one of a file, the quick search, what is chosen, the way to the song that plays, the choice of the first page, the menu, the song of a friend.
pub const SHEETS: usize = 11;
pub const CUT: usize = 3; // the window of a cut is this one
pub const MENU: usize = 9;
pub const MATE: usize = 10; // what the friend under the mouse listens to
pub const FOUND: usize = 8; // rows of the quick search

/// Where a sheet lies while it is open, and whether everything behind it is dark.
pub fn sheet_area(state: &State, assets: &Assets, n: usize) -> Option<(Rect, bool)> {
    match n {
        0 => (!state.message.is_empty()).then(|| (front::message_area(state, assets), false)),
        1 => state.dialog.then(|| (front::dialog_area(state, 260.0), true)),
        2 => state.ask_update.then(|| (front::update_area(state, assets), true)),
        3 => state.cutter.as_ref().filter(|c| c.open).map(|_| (cut::window_area(state), true)),
        4 => state.editing.as_ref().map(|_| (front::dialog_area(state, front::SONG), true)),
        5 => state.finder.as_ref().map(|finder| (front::finder_area(state, finder), true)),
        6 => front::has_bar(state).then(|| (front::bar_area(state), false)),
        7 => front::away(state).map(|_| (front::away_area(state, assets), false)),
        8 => front::picks(state).then(|| (front::pick_area(state, assets), false)),
        MATE => front::mate(state).map(|friend| (front::mate_area(state, assets, friend), false)),
        _ => state.menu.as_ref().map(|menu| (front::menu_area(state, assets, menu), false)),
    }
}

pub fn sheet(state: &State, d: &Draw, theme: &Theme, n: usize) -> Drawn {
    let ui = Ui::new(state, d, theme);
    match n {
        0 => front::message(&ui),
        1 => front::details(&ui),
        2 => front::update(&ui),
        3 => if let Some(cutter) = &state.cutter { cut::window(&ui, cutter) },
        4 => if let Some((_, cover)) = &state.editing { front::song(&ui, cover) },
        5 => if let Some(finder) = &state.finder { front::finder(&ui, finder) },
        6 => front::bar(&ui),
        7 => if let Some(up) = front::away(state) { front::away_pill(&ui, up) },
        8 => front::pick(&ui),
        MATE => if let Some(friend) = front::mate(state) { front::mate_song(&ui, friend) },
        _ => if let Some(menu) = &state.menu { front::menu(&ui, menu) },
    }
    ui.drawn()
}

pub fn on(state: &State, action: &Action) -> f32 { state.hover.iter().find(|h| h.0 == *action).map_or(0.0, |h| h.1 * h.1 * (3.0 - 2.0 * h.1)) }

/// The bar of the song as if it was over, and the picture of a song in the window of a cut as if all of it was heard: they are shown up to where the song is.
pub fn filled(state: &State, d: &Draw, theme: &Theme) { cut::line(&Ui::new(state, d, theme), player::progress(state), true); }
pub fn heard(state: &State, d: &Draw, theme: &Theme) { if let Some(cutter) = &state.cutter { cut::heard(&Ui::new(state, d, theme), cutter); } }

/// The parts of the window that change on their own: the top bar, the page, the cover, the name of the song, the buttons, the lyrics or a list, the next song.
/// In the large view: what is above the name, the name, what is below it, the lyrics, and nothing else.
pub fn panes(state: &State) -> [Rect; 7] {
    let (w, h) = (state.width, state.height);
    if state.strip || state.install.is_some() { let none = rect(0.0, 0.0, 0.0, 0.0); return [none, none, rect(0.0, 0.0, w, h), none, none, none, none]; }
    if state.cinema {
        let title = cinema::title(state);
        let left = if w < 1100.0 { w } else { w * 0.45 };
        let none = rect(0.0, 0.0, 0.0, 0.0);
        return [rect(0.0, 0.0, left, title.y), none, none, rect(0.0, title.y, left, title.h + 2.0), rect(0.0, title.bottom() + 2.0, left, h - title.bottom() - 2.0), rect(left, 0.0, w - left, h), none];
    }
    if state.starting() { let none = rect(0.0, 0.0, 0.0, 0.0); return [rect(0.0, 0.0, w, TOP), rect(0.0, TOP, w, h - TOP), none, none, none, none, none]; }
    let x = if state.mini { 0.0 } else { columns(state).side - 14.5 };
    let part = |from: f32, to: f32| rect(x, from, w - x, (to - from).max(0.0));
    let below = (h - 80.0).max(448.0);
    [rect(0.0, 0.0, w, TOP), rect(0.0, TOP, x, h - TOP), part(TOP, 291.0), part(291.0, 334.0), part(334.0, 448.0), part(448.0, below), part(below, h)]
}

/// The page, the lyrics and the player.
fn window(ui: &Ui) {
    let state = ui.s;
    if !state.mini {
        if let Some(time) = state.hello { hello::draw(ui, time); }
        else if state.no_key { front::key(ui); }
        else if !state.signed_in { front::welcome(ui); }
        else if state.unpaired { front::pair(ui); }
        else { match &state.page { Page::List(_) => playlist::draw(ui), Page::Home => pages::home(ui), Page::Search => pages::search(ui), Page::Artist(uri) => pages::artist(ui, uri), Page::Setup => setup::draw(ui), Page::Profile => profile::draw(ui) } }
    }
    if state.starting() { return; }
    side::draw(ui);
    player::draw(ui);
}

pub fn hit(state: &State, x: f32, y: f32) -> Option<Action> { state.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| h.1.clone()) }

/// What the mouse lights up: the thing itself and the row it is in.
pub fn under(state: &State) -> Vec<Action> {
    let mut found: Vec<Action> = Vec::new();
    for (_, action) in state.hits.iter().rev().filter(|h| h.0.holds(state.mouse.0, state.mouse.1)) {
        if found.is_empty() || matches!(action, Action::Row(_)) { found.push(action.clone()); }
        if matches!(action, Action::CloseMenu | Action::Behind | Action::MovePick | Action::Nothing) { break; }
    }
    found
}
