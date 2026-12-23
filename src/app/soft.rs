//! The pause that fades, and the keys that work while another program is in front.
use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const LONG: f32 = 0.26; // seconds that the sound takes to go or to come
const REST: f32 = 0.45; // after a pause: until the sound stands still for sure

/// The sound on its way to silence or back. `level` is where it is, `from` where it began; `quiet`: the pause is told already.
pub struct Fade { begin: Instant, up: bool, from: f32, level: f32, quiet: bool }

impl Fade {
    /// Whether the sound still fades out: what Soloist says of its own state meanwhile is old.
    pub fn goes(&self) -> bool { !self.up && !self.quiet }
}

/// The level after a part of the way: soft at the end that is loud.
fn level(from: f32, up: bool, part: f32) -> f32 { let t = part.clamp(0.0, 1.0); if up { from + (1.0 - from) * (1.0 - (1.0 - t) * (1.0 - t)) } else { from * (1.0 - t * t) } }

/// The keys together with Ctrl and Alt: which key, its name, what it does.
pub const KEYS: [(VIRTUAL_KEY, &str, &str); 6] = [(VK_SPACE, "Пробел", "пауза"), (VK_RIGHT, "→", "следующий трек"), (VK_LEFT, "←", "предыдущий трек"), (VK_UP, "↑", "громче"), (VK_DOWN, "↓", "тише"), (VK_L, "L", "в любимые")];

impl App {
    /// Lets the sound come (`up`) or go; at the end of going it is paused.
    pub(super) fn soften(&mut self, up: bool) {
        let from = self.fade.as_ref().map_or(if up { 0.0 } else { 1.0 }, |f| f.level);
        self.fade = Some(Fade { begin: Instant::now(), up, from, level: from, quiet: false });
        self.loudly();
        unsafe { SetTimer(Some(self.window), SOFT, 25, None); }
    }

    /// Tells the sound how loud it has to be just now.
    fn loudly(&mut self) {
        let volume = (self.settings.volume as f32 * self.fade.as_ref().map_or(1.0, |f| f.level)).round() as u8;
        if let Some(file) = &self.file { file.volume(volume); } else { self.loud = Instant::now(); self.send(Command::Volume(volume)); }
    }

    /// The timer of a fade.
    pub fn softer(&mut self) {
        let Some(fade) = &mut self.fade else { unsafe { let _ = KillTimer(Some(self.window), SOFT); } return };
        let time = fade.begin.elapsed().as_secs_f32();
        if fade.quiet { if time > REST { self.unsoften(); } return; }
        fade.level = level(fade.from, fade.up, time / LONG);
        let (up, over) = (fade.up, time >= LONG);
        if over && !up { fade.quiet = true; }
        self.loudly();
        if !over { return; }
        if up { return self.unsoften(); }
        if let Some(file) = &self.file { file.pause(); } else { self.send(Command::Pause); }
    }

    /// The volume as it is set, at once: the fade is over, or something else plays now.
    pub(super) fn unsoften(&mut self) {
        if self.fade.take().is_none() { return; }
        unsafe { let _ = KillTimer(Some(self.window), SOFT); }
        self.loudly();
    }

    /// Asks Windows for the keys. Which of them another program has already is said once.
    pub fn take_keys(&mut self) {
        let taken: Vec<&str> = KEYS.iter().enumerate().filter(|(n, key)| unsafe {
            let again = if matches!(key.0, VK_UP | VK_DOWN) { MOD_CONTROL | MOD_ALT } else { MOD_CONTROL | MOD_ALT | MOD_NOREPEAT };
            RegisterHotKey(Some(self.window), *n as i32, again, key.0.0 as u32).is_err()
        }).map(|(_, key)| key.1).collect();
        if !taken.is_empty() { self.say(&format!("Другая программа уже заняла Ctrl+Alt и {}", taken.join(", "))); }
    }

    pub fn hotkey(&mut self, n: usize) {
        let volume = self.state.now.volume;
        self.dirty = true;
        match KEYS.get(n).map(|k| k.0) {
            Some(VK_SPACE) => self.play_pause(),
            Some(VK_RIGHT) => self.skip(false),
            Some(VK_LEFT) => self.skip(true),
            Some(VK_UP) => self.volume((volume + 5).min(100)),
            Some(VK_DOWN) => self.volume(volume.saturating_sub(5)),
            Some(VK_L) => if let Some(track) = self.state.now.track.clone().filter(|t| !t.local) { self.act(Action::SaveTrack(vec![track.uri])); }, // it never takes a song out by accident
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_goes_and_comes() {
        for from in [0.0, 0.4, 1.0] {
            assert_eq!([level(from, false, 0.0), level(from, false, 2.0), level(from, true, 0.0), level(from, true, 1.0)], [from, 0.0, from, 1.0]);
            for n in 0..20 { let at = |up, n: i32| level(from, up, n as f32 / 20.0); assert!(at(true, n) <= at(true, n + 1) && at(false, n) >= at(false, n + 1)); }
        }
    }
}
