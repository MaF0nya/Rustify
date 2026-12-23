//! Colours of a theme: a small text file, one `key = value` in a line, `;` starts a remark.
pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Theme { pub sky_top: Rgb, pub sky_bottom: Rgb, pub stars: bool, pub text: Rgb, pub subtext: Rgb, pub button: Rgb, pub card: Rgb, pub row: Rgb }

impl Default for Theme {
    fn default() -> Theme {
        Theme { sky_top: [0, 0, 0], sky_bottom: [0x14, 0x2b, 0x44], stars: true, text: [255; 3], subtext: [0xad, 0xb5, 0xbd], button: [0xff, 0xf3, 0xc4], card: [0x15, 0x22, 0x38], row: [0x8f, 0xbc, 0xff] }
    }
}

impl Theme {
    /// A key that is missing keeps the colour of the starry night. The error names the line.
    pub fn parse(text: &str) -> Result<Theme, String> {
        let mut theme = Theme::default();
        for (number, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.split(';').next().unwrap().trim();
            if line.is_empty() { continue; }
            let wrong = |what: &str| trf!("строка {}: {what}", "line {}: {what}", number + 1);
            let (key, value) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())).ok_or_else(|| wrong(tr!("нужно «ключ = значение»", "\"key = value\" expected")))?;
            let place = match key {
                "sky_top" => &mut theme.sky_top, "sky_bottom" => &mut theme.sky_bottom, "text" => &mut theme.text, "subtext" => &mut theme.subtext,
                "button" => &mut theme.button, "card" => &mut theme.card, "row" => &mut theme.row,
                "stars" => { theme.stars = match value { "on" => true, "off" => false, _ => return Err(wrong(tr!("у stars бывает on или off", "stars can be on or off"))) }; continue; }
                _ => return Err(wrong(&trf!("не знаю «{key}»", "unknown \"{key}\""))),
            };
            let hex = value.trim_start_matches('#');
            let number = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6).ok_or_else(|| wrong(&trf!("«{value}» не похоже на цвет", "\"{value}\" doesn't look like a color")))?;
            *place = [(number >> 16) as u8, (number >> 8) as u8, number as u8];
        }
        Ok(theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_base_values() {
        assert_eq!(Theme::parse(include_str!("../themes/Звёздная ночь.ini")), Ok(Theme::default()));
        for file in std::fs::read_dir("themes").unwrap() { Theme::parse(&std::fs::read_to_string(file.unwrap().path()).unwrap()).unwrap(); }
    }

    #[test]
    fn theme_bad_colour_names_line() {
        assert_eq!(Theme::parse("text = ffffff\n\nbutton = zzz ; x"), Err("строка 3: «zzz» не похоже на цвет".into()));
        assert_eq!(Theme::parse("text ffffff"), Err("строка 1: нужно «ключ = значение»".into()));
        assert_eq!(Theme::parse("stars = maybe"), Err("строка 1: у stars бывает on или off".into()));
    }

    #[test]
    fn theme_missing_key_uses_base() {
        let theme = Theme::parse("\u{feff}; only the sky\nsky_bottom = #ff0000\nstars = off").unwrap();
        assert_eq!(theme, Theme { sky_bottom: [255, 0, 0], stars: false, ..Theme::default() });
    }
}
