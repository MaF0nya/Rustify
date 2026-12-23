//! What the interface is drawn with: the fonts and icons copied from Spotify to assets/spotify (else free ones), and
//! the pictures from the net, scaled to the size in which they are shown.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face { Text, Bold, Title, Heavy }

impl Face {
    fn family(self) -> (&'static str, DWRITE_FONT_WEIGHT) {
        match self {
            Face::Text => ("SpotifyMixUI", DWRITE_FONT_WEIGHT_REGULAR),
            Face::Bold => ("SpotifyMixUI", DWRITE_FONT_WEIGHT_BOLD),
            Face::Title => ("SpotifyMixUITitle", DWRITE_FONT_WEIGHT_BOLD),
            Face::Heavy => ("SpotifyMixUITitle", DWRITE_FONT_WEIGHT_EXTRA_BOLD),
        }
    }
    /// How far the letters go above and below the base line, for a size of 1.
    pub fn reach(self) -> (f32, f32) { if matches!(self, Face::Text | Face::Bold) { (1.042, 0.333) } else { (0.954, 0.246) } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style { pub face: Face, tenths: u32, even: bool }
pub const fn style(face: Face, size: u32) -> Style { Style { face, tenths: size * 10, even: false } }
impl Style {
    pub fn size(self) -> f32 { self.tenths as f32 / 10.0 }
    /// All digits are equally wide, for columns of numbers and running clocks.
    pub const fn even(self) -> Style { Style { even: true, ..self } }
}

pub struct Icon { pub area: [f32; 4], pub shapes: Vec<ID2D1PathGeometry>, pub stroke: f32 } // `stroke`: width of the line, 0 = filled

pub enum Picture { Asked, Pixels(Vec<u8>), Ready(ID2D1Bitmap1), Missing }
pub type PictureKey = (String, u32, u32); // address, width and height in pixels

type LayoutKey = (String, Style, u32, bool);

pub struct Assets {
    pub factory: ID2D1Factory1,
    write: IDWriteFactory5,
    fonts: Option<IDWriteFontCollection1>,
    fallback: [IDWriteFontFallback; 2],
    formats: RefCell<HashMap<Style, (IDWriteTextFormat, IDWriteInlineObject)>>,
    layouts: RefCell<HashMap<LayoutKey, IDWriteTextLayout>>,
    pub icons: HashMap<String, Icon>,
    pub pictures: RefCell<HashMap<PictureKey, (Picture, u64)>>,
    pub wanted: RefCell<Vec<PictureKey>>,
    pub frame: Cell<u64>,
}

// the scripts that Spotify keeps in fonts of their own
const SCRIPTS: [(&str, &[(u32, u32)]); 5] = [
    ("-Cyrl", &[(0x400, 0x52f), (0x20b4, 0x20b4), (0x20bd, 0x20bd)]), ("-Grek", &[(0x370, 0x3ff)]), ("-Hebr", &[(0x590, 0x5ff)]),
    ("-Arab", &[(0x600, 0x6ff), (0x750, 0x77f), (0xfb50, 0xfdff), (0xfe70, 0xfeff)]), ("-Thai", &[(0xe00, 0xe7f)]),
];

impl Assets {
    pub fn load(folder: &Path) -> Result<Assets> {
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let builder = write.CreateFontSetBuilder()?;
            let mut count = 0;
            for file in std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "ttf")) {
                // the name of the file counts: the names inside are others when the font comes straight from Spotify
                let path = file.path();
                let Some((family, weight)) = path.file_stem().and_then(|s| s.to_str()?.rsplit_once('-')) else { continue };
                let [family, weight] = [family, match weight { "Regular" => "400", "Bold" => "700", "Extrabold" => "800", _ => continue }].map(HSTRING::from);
                let property = |id, value: PCWSTR| DWRITE_FONT_PROPERTY { propertyId: id, propertyValue: value, localeName: PCWSTR::null() };
                let properties = [property(DWRITE_FONT_PROPERTY_ID_WEIGHT_STRETCH_STYLE_FAMILY_NAME, PCWSTR(family.as_ptr())), property(DWRITE_FONT_PROPERTY_ID_WEIGHT, PCWSTR(weight.as_ptr())), property(DWRITE_FONT_PROPERTY_ID_STRETCH, w!("5")), property(DWRITE_FONT_PROPERTY_ID_STYLE, w!("0"))];
                let font = write.CreateFontFaceReference(&write.CreateFontFileReference(&HSTRING::from(path.as_os_str()), None)?, 0, DWRITE_FONT_SIMULATIONS_NONE)?;
                if builder.AddFontFaceReference(&font, &properties).is_ok() { count += 1; }
            }
            // without the fonts of Spotify the text is shown in Segoe UI
            let fonts = if count > 0 { Some(write.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?) } else { None };
            let fallback = |family: &str| -> Result<IDWriteFontFallback> {
                let builder = write.CreateFontFallbackBuilder()?;
                if let Some(fonts) = &fonts {
                    for (script, ranges) in SCRIPTS {
                        let ranges: Vec<_> = ranges.iter().map(|r| DWRITE_UNICODE_RANGE { first: r.0, last: r.1 }).collect();
                        let name = HSTRING::from(format!("{family}{script}"));
                        builder.AddMapping(&ranges, &[name.as_ptr()], fonts, PCWSTR::null(), PCWSTR::null(), 1.0)?;
                    }
                }
                builder.AddMappings(&write.GetSystemFontFallback()?)?;
                builder.CreateFontFallback()
            };
            let fallback = [fallback("SpotifyMixUI")?, fallback("SpotifyMixUITitle")?];
            let mut icons: HashMap<String, Icon> = HashMap::new();
            let spotify = std::fs::read_to_string(folder.join("icons.txt")).unwrap_or_default();
            let given: std::collections::HashSet<&str> = spotify.lines().filter_map(|l| Some(l.split_once('\t')?.0)).collect();
            let free = include_str!("../assets/icons.txt").lines().filter(|l| l.split_once('\t').is_some_and(|l| !given.contains(l.0)));
            for line in spotify.lines().chain(free) {
                let parts: Vec<&str> = line.split('\t').collect();
                let [name, area, rule, path] = parts[..] else { continue };
                let area: Vec<f32> = area.split(' ').filter_map(|n| n.parse().ok()).collect();
                let Ok(area) = <[f32; 4]>::try_from(area) else { continue };
                let shape = shape(&factory, path, rule == "e")?;
                icons.entry(name.to_string()).or_insert(Icon { area, shapes: Vec::new(), stroke: 0.0 }).shapes.push(shape);
            }
            // the arrow of the lyrics card
            icons.insert("fold".into(), Icon { area: [0.0, 0.0, 16.0, 16.0], shapes: vec![shape(&factory, "M3 11l5-5 5 5", false)?], stroke: 2.0 });
            icons.insert("unfold".into(), Icon { area: [0.0, 0.0, 16.0, 16.0], shapes: vec![shape(&factory, "M3 6l5 5 5-5", false)?], stroke: 2.0 });
            for (name, path) in [("bar up", "M0 5h6L3.4 0h-.8z"), ("bar down", "M0 0h6L3.4 5h-.8z")] {
                icons.insert(name.into(), Icon { area: [0.0, 0.0, 6.0, 5.0], shapes: vec![shape(&factory, path, false)?], stroke: 0.0 });
            }
            Ok(Assets { factory, write, fonts, fallback, formats: Default::default(), layouts: Default::default(), icons, pictures: Default::default(), wanted: Default::default(), frame: Cell::new(0) })
        }
    }

    fn format(&self, style: Style) -> Result<(IDWriteTextFormat, IDWriteInlineObject)> {
        if let Some(format) = self.formats.borrow().get(&style) { return Ok(format.clone()); }
        unsafe {
            let (family, weight) = style.face.family();
            let family = HSTRING::from(if self.fonts.is_some() { family } else { "Segoe UI" });
            let fonts: Option<IDWriteFontCollection> = self.fonts.as_ref().and_then(|f| f.cast().ok());
            let format = self.write.CreateTextFormat(&family, fonts.as_ref(), weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, style.size(), w!("ru"))?;
            let dots = self.write.CreateEllipsisTrimmingSign(&format)?;
            self.formats.borrow_mut().insert(style, (format.clone(), dots.clone()));
            Ok((format, dots))
        }
    }

    /// The text in one line that ends with dots, or (`wrap`) in as many lines as it needs.
    pub fn layout(&self, text: &str, style: Style, width: f32, wrap: Option<f32>) -> Result<IDWriteTextLayout> {
        let key = (text.to_string(), style, width.to_bits(), wrap.is_some());
        if let Some(layout) = self.layouts.borrow().get(&key) { return Ok(layout.clone()); }
        let (format, dots) = self.format(style)?;
        let letters: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.write.CreateTextLayout(&letters, &format, width.max(0.0), 100_000.0)?;
            layout.cast::<IDWriteTextLayout2>()?.SetFontFallback(&self.fallback[!matches!(style.face, Face::Text | Face::Bold) as usize])?;
            if style.even {
                let digits = self.write.CreateTypography()?;
                digits.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
                layout.SetTypography(&digits, DWRITE_TEXT_RANGE { startPosition: 0, length: letters.len() as u32 })?;
            }
            let (up, down) = style.face.reach();
            let line = wrap.unwrap_or((up + down) * style.size());
            layout.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, (line + (up - down) * style.size()) / 2.0)?;
            if wrap.is_none() {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            let mut layouts = self.layouts.borrow_mut();
            if layouts.len() > 600 { layouts.clear(); }
            layouts.insert(key, layout.clone());
            Ok(layout)
        }
    }

    pub fn width(&self, text: &str, style: Style) -> f32 {
        let mut size = DWRITE_TEXT_METRICS::default();
        if let Ok(layout) = self.layout(text, style, 10_000.0, None) { unsafe { let _ = layout.GetMetrics(&mut size); } }
        size.width
    }

    /// In how many rows a text stands.
    pub fn rows(&self, text: &str, style: Style, width: f32, line: f32) -> u32 {
        let mut size = DWRITE_TEXT_METRICS::default();
        if let Ok(layout) = self.layout(text, style, width, Some(line)) { unsafe { let _ = layout.GetMetrics(&mut size); } }
        size.lineCount.max(1)
    }

    /// Where some letters of a text in several rows stand: one place, or more when they go on in the next row.
    pub fn places(&self, text: &str, style: Style, width: f32, line: f32, first: u32, count: u32) -> Vec<crate::draw::Rect> {
        let (mut pieces, mut found) = ([DWRITE_HIT_TEST_METRICS::default(); 8], 0);
        if let Ok(layout) = self.layout(text, style, width, Some(line)) { unsafe { let _ = layout.HitTestTextRange(first, count, 0.0, 0.0, Some(&mut pieces), &mut found); } }
        pieces[..(found as usize).min(8)].iter().map(|p| crate::draw::rect(p.left, p.top, p.width, p.height)).collect()
    }

    /// The letter of a one-line text before which a caret would stand at `x`.
    pub fn letter_at(&self, text: &str, style: Style, x: f32) -> usize {
        let Ok(layout) = self.layout(text, style, 10_000.0, None) else { return 0 };
        let (mut behind, mut inside, mut place) = Default::default();
        let mut about = DWRITE_HIT_TEST_METRICS::default();
        unsafe { if layout.HitTestPoint(x, 1.0, &mut behind, &mut inside, &mut about).is_err() { return 0; } }
        place += about.textPosition as usize + if behind.as_bool() { about.length as usize } else { 0 };
        text.chars().scan(0, |units, c| { *units += c.len_utf16(); Some(*units) }).take_while(|units| *units <= place).count()
    }

    /// Forgets pictures that were not shown lately when they take more than 32 MB.
    pub fn tidy(&self) {
        let mut pictures = self.pictures.borrow_mut();
        let bytes: u64 = pictures.keys().map(|k| k.1 as u64 * k.2 as u64 * 4).sum();
        if bytes > 32 << 20 { let now = self.frame.get(); pictures.retain(|_, p| p.1 + 2 >= now || matches!(p.0, Picture::Asked)); }
    }
}

/// The numbers of an SVG path, where "1.5.5-3" are three of them and the two flags of an arc need no space.
struct Numbers<'a> { text: &'a [u8], at: usize }

impl Numbers<'_> {
    fn skip(&mut self) { while self.text.get(self.at).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') { self.at += 1; } }
    fn more(&mut self) -> bool { self.skip(); self.text.get(self.at).is_some_and(|c| c.is_ascii_digit() || b"+-.".contains(c)) }
    fn flag(&mut self) -> bool { self.skip(); self.at += 1; self.text[self.at - 1] == b'1' }
    fn next(&mut self) -> f32 {
        self.skip();
        let start = self.at;
        let (mut dot, mut power) = (false, false);
        while let Some(c) = self.text.get(self.at) {
            let fits = match c {
                b'0'..=b'9' => true,
                b'+' | b'-' => self.at == start || matches!(self.text[self.at - 1], b'e' | b'E'),
                b'.' if !dot && !power => { dot = true; true }
                b'e' | b'E' if !power => { power = true; true }
                _ => false,
            };
            if !fits { break; }
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at]).ok().and_then(|n| n.parse().ok()).unwrap_or(0.0)
    }
}

/// Turns the path of an SVG picture into a shape.
fn shape(factory: &ID2D1Factory1, path: &str, evenodd: bool) -> Result<ID2D1PathGeometry> {
    unsafe {
        let shape: ID2D1PathGeometry = factory.CreatePathGeometry()?.cast()?;
        let sink = shape.Open()?;
        sink.SetFillMode(if evenodd { D2D1_FILL_MODE_ALTERNATE } else { D2D1_FILL_MODE_WINDING });
        let mut numbers = Numbers { text: path.as_bytes(), at: 0 };
        let (mut at, mut start, mut bend, mut last, mut open) = ((0f32, 0f32), (0f32, 0f32), (0f32, 0f32), b' ', false);
        let v = |p: (f32, f32)| Vector2 { X: p.0, Y: p.1 };
        let mut command = b' ';
        loop {
            numbers.skip();
            let Some(&c) = path.as_bytes().get(numbers.at) else { break };
            if c.is_ascii_alphabetic() { command = c; numbers.at += 1; } else if command == b'M' { command = b'L' } else if command == b'm' { command = b'l' }
            let base = if command.is_ascii_lowercase() { at } else { (0.0, 0.0) };
            let kind = command.to_ascii_uppercase();
            if kind == b'Z' {
                if open { sink.EndFigure(D2D1_FIGURE_END_CLOSED); open = false; }
                (at, last) = (start, kind);
                continue;
            }
            if !numbers.more() { break; }
            let point = |n: &mut Numbers| (base.0 + n.next(), base.1 + n.next());
            if kind == b'M' {
                if open { sink.EndFigure(D2D1_FIGURE_END_OPEN); open = false; }
                at = point(&mut numbers);
                (start, last) = (at, kind);
                continue;
            }
            if !open { sink.BeginFigure(v(at), D2D1_FIGURE_BEGIN_FILLED); start = at; open = true; }
            let mirrored = |bend: (f32, f32)| (2.0 * at.0 - bend.0, 2.0 * at.1 - bend.1);
            let to = match kind {
                b'H' => (base.0 + numbers.next(), at.1),
                b'V' => (at.0, base.1 + numbers.next()),
                b'C' | b'S' => {
                    let first = if kind == b'C' { point(&mut numbers) } else if matches!(last, b'C' | b'S') { mirrored(bend) } else { at };
                    bend = point(&mut numbers);
                    let to = point(&mut numbers);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(first), point2: v(bend), point3: v(to) });
                    to
                }
                b'Q' | b'T' => {
                    bend = if kind == b'Q' { point(&mut numbers) } else if matches!(last, b'Q' | b'T') { mirrored(bend) } else { at };
                    let to = point(&mut numbers);
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(bend), point2: v(to) });
                    to
                }
                b'A' => {
                    let (rx, ry, turn, large, sweep) = (numbers.next(), numbers.next(), numbers.next(), numbers.flag(), numbers.flag());
                    let to = point(&mut numbers);
                    sink.AddArc(&D2D1_ARC_SEGMENT { point: v(to), size: D2D_SIZE_F { width: rx, height: ry }, rotationAngle: turn,
                        sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                        arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
                    to
                }
                _ => point(&mut numbers),
            };
            if matches!(kind, b'H' | b'V' | b'L') { sink.AddLine(v(to)); }
            (at, last) = (to, kind);
        }
        if open { sink.EndFigure(D2D1_FIGURE_END_OPEN); }
        sink.Close()?;
        Ok(shape)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_numbers_without_spaces() {
        let mut n = Numbers { text: b"1.5.5-3 1e-2,+4 0 01-.25", at: 0 };
        assert_eq!([n.next(), n.next(), n.next(), n.next(), n.next(), n.next()], [1.5, 0.5, -3.0, 0.01, 4.0, 0.0]);
        assert!(!n.flag() && n.flag());
        assert_eq!(n.next(), -0.25);
        assert!(!n.more());
    }

    #[test]
    fn shapes_have_their_size() {
        let factory: ID2D1Factory1 = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let size = |path: &str| unsafe { let r = shape(&factory, path, false).unwrap().GetBounds(None).unwrap(); [r.left, r.top, r.right, r.bottom].map(|x| (x * 100.0).round() / 100.0) };
        assert_eq!(size("M1 2h3v4h-3z"), [1.0, 2.0, 4.0, 6.0]);
        assert_eq!(size("M1 2 4 2 4 6zm10 0l1 1 0 1z"), [1.0, 2.0, 12.0, 6.0]);
        assert_eq!(size("M8 0a8 8 0 1 1 0 16A8 8 0 018 0"), [0.0, 0.0, 16.0, 16.0]);
        assert_eq!(size("M0 0c0 2 2 2 2 0s2-2 2 0"), [0.0, -1.5, 4.0, 1.5]);
    }
}
