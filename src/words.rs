//! The language of the window. Both texts stand side by side where they are shown: `tr!("Сохранить", "Save")`, and `trf!` for those with something inside.
#[cfg(not(test))]
mod chosen {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static ENGLISH: AtomicBool = AtomicBool::new(false);
    pub fn english() -> bool { ENGLISH.load(Relaxed) }
    pub fn choose(english: bool) { ENGLISH.store(english, Relaxed); }
}
/// Tests run at the same time, so each has a language of its own.
#[cfg(test)]
mod chosen {
    thread_local! { static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
    pub fn english() -> bool { ENGLISH.get() }
    pub fn choose(english: bool) { ENGLISH.set(english); }
}
pub use chosen::*;

/// The language for the first start: Russian where Windows speaks it.
pub fn of_windows() -> bool { unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff != 0x19 } }

macro_rules! tr { ($ru:expr, $en:expr) => { if crate::words::english() { $en } else { $ru } }; }
macro_rules! trf { ($ru:literal, $en:literal $(, $what:expr)* $(,)?) => { if crate::words::english() { format!($en $(, $what)*) } else { format!($ru $(, $what)*) } }; }
