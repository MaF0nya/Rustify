//! The page of the user, and the friends on it: when the server is asked, and what its answers change.
use super::*;
use crate::friends::{self, Ask, Told};
use serde_json::{Value, json};

const SOON: u32 = 1000; // songs that are only skipped are not told
const RARELY: u32 = 60_000; // after a failure

impl App {
    fn friends_name() -> String { format!("{} friends", system::name()) }

    pub(super) fn begin_friends(&mut self) {
        let circle = &mut self.state.circle;
        circle.there = friends::server().is_some();
        circle.on = circle.there && self.settings.friends.is_some();
        circle.shown = self.settings.friends != Some(false);
        if circle.on { self.friends_key = system::read_secret(&App::friends_name()).unwrap_or_default(); }
        circle.on &= !self.friends_key.is_empty();
        self.watch_friends();
    }

    /// What the friends play comes by itself as long as they are on.
    fn watch_friends(&mut self) {
        let Some(server) = friends::server().filter(|_| self.state.circle.on && self.watching.is_none()) else { return };
        let (stop, key, post) = (Arc::new(AtomicBool::new(false)), self.friends_key.clone(), self.post.clone());
        self.watching = Some(stop.clone());
        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || friends::watch(&server, &key, &stop, |news| post.send(Event::Circle(news))));
    }

    /// It came by itself.
    pub(super) fn circle_came(&mut self, news: Option<Value>) {
        if !self.state.circle.on { return; } // they were turned off meanwhile
        self.state.circle.lost = news.is_none();
        if let Some(news) = news { self.see_friends(&news); }
    }
    fn see_friends(&mut self, news: &Value) {
        let circle = &mut self.state.circle;
        circle.owner = news["owner"] == true;
        circle.code = news["code"].as_str().unwrap_or("").into();
        circle.all = friends::friends(news, sky::now_ms() as u64);
        self.friend_ended();
    }
    /// The green ring goes out by itself when the song of a friend is over and nothing more was heard of them.
    pub fn friend_ended(&mut self) {
        self.state.now_ms = sky::now_ms() as u64;
        self.dirty = true;
        let wait = self.state.circle.next_end(self.state.now_ms).map(|end| (end - self.state.now_ms).min(3_600_000) as u32);
        unsafe { if let Some(wait) = wait { SetTimer(Some(self.window), ENDED, wait, None); } else { let _ = KillTimer(Some(self.window), ENDED); } }
    }

    /// Everything the page of the user shows, as far as it is not here yet.
    pub(super) fn ask_profile(&mut self) {
        if self.state.tops.iter().all(Option::is_none) && self.state.followed.is_empty() && let Some((tops, followed)) = self.store.read("lists", "profile") { (self.state.tops, self.state.followed) = (tops, followed); }
        let old = |app: &App, what: &str| app.fetched.get(what).is_none_or(|t| t.elapsed() > Duration::from_secs(3600));
        let span = self.state.span;
        let name = format!("tops{span}");
        if old(self, &name) { self.fetched.insert(name, Instant::now()); self.ask(move |api| api.tops(span), move |a| Event::Tops(span, a)); }
        if old(self, "followed") { self.fetched.insert("followed".into(), Instant::now()); self.ask(|api| api.followed(), Event::Followed); }
        if self.fetched.get("home").is_none_or(|t| t.elapsed() > Duration::from_secs(300)) { self.fetched.insert("home".into(), Instant::now()); self.ask_recent(); }
    }
    pub(super) fn keep_profile(&mut self) { self.store.keep("lists", "profile", &(&self.state.tops, &self.state.followed)); self.state.find_owned(); }

    // ---------- friends ----------

    /// Something may have changed: it is told a little later.
    pub(super) fn tell_friends(&mut self) {
        if !self.state.circle.on || !self.state.circle.shown || self.telling || self.state.me == Card::default() || Told::news(&self.state.now, self.told.as_ref()).is_none() { return; }
        self.telling = true;
        unsafe { SetTimer(Some(self.window), FRIENDS, SOON, None); }
    }

    /// The timer: there is something to tell.
    pub fn friends_time(&mut self) {
        unsafe { let _ = KillTimer(Some(self.window), FRIENDS); }
        if self.telling { self.ask_friends(Ask::News, Value::Null); }
    }

    fn ask_friends(&mut self, what: Ask, more: Value) {
        let Some(server) = friends::server() else { return };
        if what == Ask::On && self.friends_key.is_empty() { self.friends_key = system::random_text(); system::keep_secret(&App::friends_name(), &self.friends_key); }
        let me = &self.state.me;
        let mut body = json!({ "key": self.friends_key, "name": me.name, "cover": me.cover });
        let told = Told::news(&self.state.now, self.told.as_ref()).filter(|_| self.state.circle.shown && what != Ask::Hide && what != Ask::Off);
        if told.is_some() { body["song"] = friends::song(&self.state.now, sky::now_ms() as u64); }
        match what { Ask::Off => body["leave"] = true.into(), Ask::Hide => body["song"] = Value::Null, Ask::Add => body["add"] = more, Ask::Drop => body["drop"] = more, Ask::News | Ask::On => {} }
        self.telling = true;
        let (agent, post) = (self.agent.clone(), self.post.clone());
        self.social.run(move || post.send(Event::Friends(what, told, friends::ask(&agent, &server, &body))));
    }

    pub(super) fn friends_came(&mut self, what: Ask, told: Option<Told>, answer: Option<Value>) {
        let circle = &mut self.state.circle;
        let Some(answer) = answer else {
            if what != Ask::News { self.say(tr!("Сервер друзей не отвечает, попробуй чуть позже", "The friends server doesn't answer, try again a little later")); }
            if self.state.circle.on { unsafe { SetTimer(Some(self.window), FRIENDS, RARELY, None); } } else { self.telling = false; }
            return;
        };
        self.telling = false;
        match what {
            Ask::Off => {
                if let Some(watching) = self.watching.take() { watching.store(true, Ordering::Relaxed); }
                self.state.circle = Circle { there: true, shown: true, ..Default::default() };
                (self.told, self.settings.friends) = (None, None);
                self.friends_key.clear();
                system::keep_secret(&App::friends_name(), "");
                self.keep_settings();
                return self.say(tr!("Друзья выключены, на сервере о тебе ничего не осталось", "Friends are off, the server keeps nothing about you"));
            }
            Ask::On => { circle.on = true; self.settings.friends = Some(circle.shown); self.keep_settings(); self.see_friends(&answer); self.watch_friends(); }
            Ask::Hide => { circle.shown = false; self.told = None; self.settings.friends = Some(false); self.keep_settings(); }
            Ask::Add => {
                let words = match answer["wrong"].as_str() {
                    Some("self") => tr!("Это твой собственный код, нужен код друга", "That's your own code, you need your friend's"),
                    Some("full") => tr!("Слишком много друзей", "Too many friends"),
                    Some(_) => tr!("Такого кода нет, проверь его", "There is no such code, check it"),
                    None => { self.state.inputs.remove(&Field::Friend); self.state.focus = None; tr!("Готово, теперь вы видите друг друга", "Done, now you see each other") }
                };
                if self.state.inputs.contains_key(&Field::Friend) { self.act(Action::Focus(Field::Friend)); } // the next one takes its place
                self.say(words);
            }
            Ask::News | Ask::Drop => {}
        }
        if told.is_some() { self.told = told; }
    }

    fn friend(&self, id: &str) -> Option<&Friend> { self.state.circle.all.iter().find(|f| f.id == id) }

    /// What is pressed on the page of the user.
    pub(super) fn social(&mut self, action: Action) {
        match action {
            Action::Profile if self.state.no_key || !self.state.signed_in || self.state.unpaired => self.act(Action::Account), // its page cannot be seen now
            Action::Profile => if self.state.page == Page::Profile { self.history(true) } else { self.go(Page::Profile) },
            Action::Span(span) => { self.state.span = span; self.ask_profile(); self.state.find_owned(); }
            Action::FriendsOn => self.ask_friends(Ask::On, Value::Null),
            Action::FriendsOff => self.ask_friends(Ask::Off, Value::Null),
            Action::FriendsShown => if self.state.circle.shown { self.ask_friends(Ask::Hide, Value::Null) } else {
                self.state.circle.shown = true;
                self.settings.friends = Some(true);
                self.keep_settings();
            },
            Action::CopyCode => { system::copy(&friends::code(&self.state.circle.code)); self.say(tr!("Код скопирован, отправь его другу", "The code is copied, send it to your friend")); }
            Action::AddFriend => {
                let code = self.state.typed(Field::Friend).trim().to_string();
                if code.is_empty() { self.state.inputs.entry(Field::Friend).or_default(); self.state.focus = Some(Field::Friend); } else { self.ask_friends(Ask::Add, code.into()); }
            }
            Action::AddOwner => self.ask_friends(Ask::Add, "owner".into()),
            Action::DropFriend(id) => self.ask_friends(Ask::Drop, id.into()),
            Action::FriendMenu(id) => if let Some(friend) = self.friend(&id).cloned() {
                let mut items = vec![];
                if let Some(track) = &friend.track {
                    if let Some(artist) = track.artists.first().filter(|a| !a.uri.is_empty()) { items.push((tr!("Исполнитель", "Artist"), "artist16", false, Action::Open(artist.uri.clone()))); }
                    if !track.album.uri.is_empty() { items.push((tr!("Альбом", "Album"), "album16", false, Action::Open(track.album.uri.clone()))); }
                }
                items.push((tr!("Убрать из друзей", "Remove from friends"), "trash16", false, Action::DropFriend(friend.id.clone())));
                self.open_menu(items);
            },
            Action::Mate(id) => self.act(if self.friend(&id).is_some_and(|f| f.track.is_some()) { Action::PlayFriend(id) } else { Action::Profile }),
            Action::PlayFriend(id) => if let Some(track) = self.friend(&id).and_then(|f| f.track.clone()) {
                if self.state.now.track.as_ref().is_some_and(|t| t.uri == track.uri && !t.uri.is_empty()) { if !self.state.now.playing { self.play_pause(); } }
                else if track.uri.is_empty() { // a file of theirs: perhaps Spotify has it too
                    let words = format!("{} {}", track.name, track.artist_names());
                    self.go(Page::Search);
                    self.state.inputs.insert(Field::Search, Input::with(words.trim()));
                    self.search();
                } else { self.start(track.album.uri.clone(), Some(track.uri), 0); }
            },
            _ => {}
        }
    }
}
