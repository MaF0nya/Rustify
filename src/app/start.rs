//! What the first start does by itself: it takes over what the user has copied on Spotify's site, or the invitation of a friend.
use super::*;

const INVITATION: &str = "rustify-invite-";

/// A Client ID as Spotify writes it.
fn is_client(words: &str) -> bool { words.len() == 32 && words.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) }
/// The Client ID in the message of a friend.
fn invitation(words: &str) -> Option<String> { words.split_once(INVITATION).and_then(|w| w.1.get(..32)).filter(|w| is_client(w)).map(str::to_string) }
/// Whether it can be a key: Spotify does not say how one looks, so the user confirms it.
fn like_key(words: &str) -> bool { (20..=400).contains(&words.len()) && words.bytes().all(|b| b.is_ascii_graphic()) && !words.contains("://") && words.bytes().any(|b| b.is_ascii_digit()) && words.bytes().any(|b| b.is_ascii_alphabetic()) }

impl App {
    /// Opens the page that belongs to the step.
    pub(super) fn open_site(&mut self) {
        self.site = true;
        if self.state.no_key { return system::open("https://developer.spotify.com/dashboard/soloist"); }
        system::copy(crate::web_api::REDIRECT);
        self.say(tr!("Адрес для поля Redirect URI уже скопирован, вставь его там", "The address for the Redirect URI field is copied, paste it there"));
        system::open("https://developer.spotify.com/dashboard/create");
    }

    /// The user has come back to the window during the first steps.
    pub(super) fn take_copied(&mut self) {
        if !self.state.no_key && self.state.signed_in || system::copied_secretly() { return; }
        let words = system::paste().trim().to_string();
        if words.is_empty() || words == self.taken { return; }
        if let Some(client) = invitation(&words) {
            self.taken = words;
            self.state.inputs.insert(Field::Client, Input::with(&client));
            self.settings.client = client;
            self.keep_settings();
            self.say(tr!("Приглашение друга принято", "Your friend's invitation is accepted"));
        } else if self.site && self.state.no_key && like_key(&words) {
            self.state.inputs.insert(Field::Key, Input::with(&words));
            self.taken = words;
            self.say(tr!("Подставил то, что ты скопировал. Если это ключ, нажми «Дальше»", "Filled in what you copied. If it is the key, press \"Next\""));
        } else if self.site && !self.state.no_key && is_client(&words) {
            self.state.inputs.insert(Field::Client, Input::with(&words));
            self.taken = words;
            self.act(Action::SignIn);
        }
    }

    /// Copies a message for a friend and opens the page where the friend's account is allowed to use this Spotify app.
    pub(super) fn invite(&mut self) {
        let client = self.settings.client.clone();
        if !is_client(&client) { return; }
        system::copy(&trf!("Слушай Spotify в Rustify: https://github.com/Midasikkk/Rustify/releases/latest/download/Rustify-Setup.exe\r\nСкопируй это сообщение целиком и открой Rustify, он сам найдёт приглашение: {INVITATION}{client}", "Listen to Spotify in Rustify: https://github.com/Midasikkk/Rustify/releases/latest/download/Rustify-Setup.exe\r\nCopy this whole message and open Rustify, it finds the invitation by itself: {INVITATION}{client}"));
        self.say(tr!("Приглашение скопировано. На открытой странице добавь почту друга", "The invitation is copied. Add your friend's email on the page that opened"));
        system::open(&format!("https://developer.spotify.com/dashboard/{client}/users"));
    }

    /// The mixes that the normal Spotify on this computer has shown are found without any links.
    pub(super) fn find_mixes(&mut self) {
        let user = self.state.me.uri.clone();
        if user.is_empty() || !self.state.signed_in || self.fetched.get("mixes").is_some_and(|t| t.elapsed() < Duration::from_secs(3600)) { return; }
        self.fetched.insert("mixes".into(), Instant::now());
        let (since, known) = (self.state.shelves.seen, self.state.shelves.mixes.iter().map(|c| c.uri.clone()).collect::<Vec<_>>());
        self.ask(move |api| api.remembered(&user, since, &known), |(cards, seen)| Event::Mixes(cards, seen));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_words_are_told_apart() {
        let id = "0123456789abcdef0123456789abcdef";
        assert!(is_client(id) && !is_client(&id[1..]) && !is_client(&id.to_uppercase()));
        assert_eq!(invitation(&format!("Слушай: https://x\r\nприглашение: rustify-invite-{id} ")), Some(id.into()));
        assert_eq!((invitation("rustify-invite-кто-то там, очень длинные слова"), invitation(id)), (None, None));
        assert!(like_key("Ab1-Ab1-Ab1-Ab1-Ab1-Ab1") && !like_key(crate::web_api::REDIRECT) && !like_key("just some words that were copied 1") && !like_key("short1"));
    }
}
