//! What the first start does by itself: it takes over what the user has copied on Spotify's site and goes on to the next step.
use super::*;
use crate::setup::is_client;
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, RemoveClipboardFormatListener};

const SITE: &str = "https://developer.spotify.com/dashboard/";

/// Whether it can be a key: Spotify does not say how one looks.
fn like_key(words: &str) -> bool { (20..=400).contains(&words.len()) && words.bytes().all(|b| b.is_ascii_graphic()) && !words.contains("://") && words.bytes().any(|b| b.is_ascii_digit()) && words.bytes().any(|b| b.is_ascii_alphabetic()) }
/// The Client ID in the address of the page of a Spotify app. The secret beside it looks the same, so the address goes before the words.
fn of_page(page: &str) -> Option<&str> { page.strip_prefix(SITE)?.get(..32).filter(|w| is_client(w)) }

impl App {
    /// Opens the page that belongs to the step.
    pub(super) fn open_site(&mut self) {
        if !self.state.no_key { system::copy(crate::web_api::REDIRECT); }
        self.watch_copies();
        system::open(&format!("{SITE}{}", if self.state.no_key { "soloist" } else { "create" }));
    }

    /// From now on what is copied is looked at, until this step is done.
    pub(super) fn watch_copies(&mut self) {
        if std::mem::replace(&mut self.state.site, true) { return; }
        self.taken = system::paste().trim().to_string(); // it was there before
        unsafe { let _ = AddClipboardFormatListener(self.window); }
    }
    pub(super) fn stop_watching(&mut self) {
        if std::mem::take(&mut self.state.site) { unsafe { let _ = RemoveClipboardFormatListener(self.window); } }
        self.taken.clear();
    }

    /// Something was copied, or the user has come back to the window.
    pub fn take_copied(&mut self) {
        if !self.state.site || system::copied_secretly() { return; }
        let (words, page) = (system::paste().trim().to_string(), system::copied_from());
        if words.is_empty() || words == self.taken { return; }
        if self.state.no_key && like_key(&words) {
            self.state.inputs.insert(Field::Key, Input::with(&words));
            self.dirty = true;
            // what comes from anywhere else may be a password: the user decides
            if page.starts_with(&format!("{SITE}soloist")) { self.act(Action::SaveKey); } else { self.raise(); }
        } else if !self.state.no_key && let Some(client) = of_page(&page).or(Some(words.as_str()).filter(|w| is_client(w))) {
            self.state.inputs.insert(Field::Client, Input::with(client));
            self.act(Action::SignIn);
        } else { return; }
        self.taken = words;
    }

    /// The sound has its key. With the invitation of a friend the browser opens at once, only to agree.
    pub(super) fn after_key(&mut self) {
        self.stop_watching();
        if !self.state.signed_in && is_client(self.state.typed(Field::Client).trim()) { self.act(Action::SignIn); } else { self.raise(); }
    }

    /// Brings the window above the browser. Windows does not let a program take the keyboard from another one.
    pub(super) fn raise(&self) {
        if self.demo.is_some() || self.state.mini || !self.state.first { return; }
        unsafe {
            if IsIconic(self.window).as_bool() { let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE); }
            for order in [HWND_TOPMOST, HWND_NOTOPMOST] { let _ = SetWindowPos(self.window, Some(order), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE); }
        }
    }

    /// Makes the file for a friend, ready to be put into a chat, and opens the page where the friend's account is allowed to use this Spotify app.
    pub(super) fn invite(&mut self) {
        let client = self.settings.client.clone();
        if !is_client(&client) { return; }
        match crate::setup::invitation(&client) {
            Ok(file) if system::copy_file(&file) => {
                self.say(tr!("Файл скопирован: вставь его другу в чат. А на сайте впиши почту его Spotify", "The file is copied: paste it into a chat with your friend. On the site, add the email of their Spotify"));
                system::open(&format!("{SITE}{client}/users"));
            }
            _ => self.say(tr!("Приглашение не получилось, попробуй ещё раз", "The invitation didn't work, try again")),
        }
    }

    /// The mixes that the normal Spotify on this computer has shown are found without any links.
    pub(super) fn find_mixes(&mut self) {
        let user = self.state.me.uri.clone();
        if user.is_empty() || !self.state.signed_in || self.fetched.get("mixes").is_some_and(|t| t.elapsed() < Duration::from_secs(3600)) { return; }
        self.fetched.insert("mixes".into(), Instant::now());
        let (since, renew, known) = (self.state.shelves.seen, self.state.shelves.renewed != mixes::today(), self.state.shelves.mixes.iter().map(|c| c.uri.clone()).collect::<Vec<_>>());
        self.ask(move |api| api.remembered(&user, since, &known, renew), |(cards, seen)| Event::Mixes(cards, seen));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_words_are_told_apart() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!((of_page(&format!("{SITE}{id}")), of_page(&format!("{SITE}{id}/settings")), of_page(&format!("{SITE}create"))), (Some(id), Some(id), None));
        assert_eq!(of_page(&format!("https://example.com/dashboard/{id}")), None);
        assert!(like_key("Ab1-Ab1-Ab1-Ab1-Ab1-Ab1") && !like_key(crate::web_api::REDIRECT) && !like_key("just some words that were copied 1") && !like_key("short1"));
    }
}
