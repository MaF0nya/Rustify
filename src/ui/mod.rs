//! The interface. Every part draws itself and notes in `hits` what can be pressed where; the last note wins.
pub mod cinema;
pub mod cut;
mod front;
pub mod pages;
pub mod player;
pub mod playlist;
pub mod side;
mod top_bar;

use crate::assets::{Face, Style, style};
use crate::draw::*;
use crate::model::*;
use crate::theme::Theme;
use std::cell::{Cell, RefCell};

pub const SMALL: Style = style(Face::Text, 12);
pub const BODY: Style = style(Face::Text, 14);
pub const BODY_BOLD: Style = style(Face::Bold, 14);
pub const NAME: Style = style(Face::Text, 16);

pub struct Ui<'a> {
    pub d: &'a Draw<'a>, pub s: &'a State, pub t: &'a Theme, pub hits: RefCell<Vec<(Rect, Action)>>, hover: Option<Action>,
    side_height: Cell<f32>, page_height: Cell<f32>, line: Cell<Option<(usize, f32, f32)>>, only: Option<(usize, f32)>, bars: Cell<Option<(f32, f32)>>, fields: RefCell<Vec<Written>>,
}

/// The text in a field: where it begins, how it looks, and what it is.
pub type Written = (Field, f32, Style, String);

/// What the picture tells about itself: what can be pressed, how high its parts are, where the sung line and the jumping bars are, and the texts in the fields.
pub struct Drawn { pub hits: Vec<(Rect, Action)>, pub side_height: f32, pub page_height: f32, pub line: Option<(usize, f32, f32)>, pub bars: Option<(f32, f32)>, pub fields: Vec<Written> }

/// Where the columns are, in units. The right column keeps its width, the left one takes the rest.
#[derive(Clone, Copy)]
pub struct Columns { pub left: f32, pub right: f32, pub side: f32, pub shift: f32 }

/// "110 %" in Spotify: one half step of Chromium, the square root of 1.2.
pub const ZOOM: f32 = 1.095_445_1;
pub const DESIGN_WIDTH: f32 = 960.0 / ZOOM; // the window on the user's screenshot
pub const TOP: f32 = 64.0; // the height of the top bar

impl<'a> Ui<'a> {
    fn new(state: &'a State, d: &'a Draw<'a>, theme: &'a Theme) -> Ui<'a> {
        Ui { d, s: state, t: theme, hits: RefCell::new(Vec::new()), hover: hit(state, state.mouse.0, state.mouse.1), side_height: Cell::new(0.0), page_height: Cell::new(0.0), line: Cell::new(None), only: None, bars: Cell::new(None), fields: Default::default() }
    }
    pub fn text(&self) -> Color { self.t.text.into() }
    pub fn dim(&self) -> Color { self.t.subtext.into() }
    pub fn accent(&self) -> Color { self.t.button.into() }
    pub fn on(&self, action: &Action) -> bool { self.hover.as_ref() == Some(action) }
    pub fn hit(&self, area: Rect, action: Action) { if area.w > 0.0 && area.h > 0.0 { self.hits.borrow_mut().push((area, action)); } }

    /// An icon to press: brighter under the mouse.
    pub fn button(&self, name: &str, center: (f32, f32), size: f32, reach: f32, color: Color, action: Action) {
        let color = if self.on(&action) && color == self.dim() { self.text() } else { color };
        self.d.icon(name, center, size, color);
        self.hit(Rect::around(center, reach, reach), action);
    }

    /// The cover, or a plate with a note.
    pub fn cover(&self, address: &str, area: Rect, radius: f32) {
        let shown = self.d.image(address, area, radius);
        if shown == Shown::Yes { return; }
        self.d.fill(area, radius, self.t.card.into());
        if shown == Shown::Missing { self.d.icon(if area.w > 60.0 { "note24" } else { "note16" }, area.center(), (area.w * 0.4).round(), self.dim()); }
    }

    /// A line of a slider with its filled part.
    pub fn slider(&self, area: Rect, part: f32, bar: Bar) {
        let on = self.on(&Action::Slide(bar));
        self.d.fill(area, area.h / 2.0, self.text().fade(0.3));
        let filled = rect(area.x, area.y, area.w * part.clamp(0.0, 1.0), area.h);
        if filled.w > 0.0 { self.d.fill(filled, area.h / 2.0, if on { self.accent() } else { self.text() }); }
        if on { self.d.circle((filled.right(), area.center().1), 6.0, WHITE); }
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
    if state.cinema { cinema::draw(&ui); } else { window(&ui); }
    top_bar::draw(&ui);
    front::message(&ui);
    if state.dialog { front::details(&ui); }
    if state.ask_update { front::update(&ui); }
    if let Some(cutter) = state.cutter.as_ref().filter(|c| c.open) { cut::window(&ui, cutter); }
    if let Some(menu) = &state.menu { front::menu(&ui, menu); }
    Drawn { hits: ui.hits.into_inner(), side_height: ui.side_height.get(), page_height: ui.page_height.get(), line: ui.line.get(), bars: ui.bars.get(), fields: ui.fields.into_inner() }
}

/// The page, the lyrics and the player.
fn window(ui: &Ui) {
    let state = ui.s;
    if !state.mini {
        if state.no_key { front::key(ui); }
        else if !state.signed_in { front::welcome(ui); }
        else if state.unpaired { front::pair(ui); }
        else { match &state.page { Page::List(_) => playlist::draw(ui), Page::Home => pages::home(ui), Page::Search => pages::search(ui), Page::Artist(uri) => pages::artist(ui, uri) } }
    }
    side::draw(ui);
    player::draw(ui);
}

/// Draws only the lyrics; with `only` (the number of a line and its place) not more than that line and its neighbours.
pub fn lyrics(state: &State, d: &Draw, theme: &Theme, only: Option<(usize, f32)>) { let ui = Ui { only, ..Ui::new(state, d, theme) }; if state.cinema { cinema::lyrics(&ui) } else { side::lyrics(&ui) } }

pub fn hit(state: &State, x: f32, y: f32) -> Option<Action> { state.hits.iter().rev().find(|h| h.0.holds(x, y)).map(|h| h.1.clone()) }
