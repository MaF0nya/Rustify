//! Another device plays, such as the phone: its song is shown here as in Spotify itself, and what is pressed here is done there.
use super::*;

impl App {
    /// Whether something of Spotify plays that is shown here, on this computer or elsewhere.
    pub(super) fn follows(&self) -> bool { self.active || self.state.away.is_some() }

    /// Another device has begun to play.
    pub(super) fn follow(&mut self) {
        if self.state.away.is_some() { return; }
        (self.fade, self.next_waits, self.faded, self.mute) = (None, false, false, None);
        self.state.away = Some(String::new());
        self.find_devices();
    }

    /// The music is on this computer again, or nowhere.
    pub(super) fn here(&mut self) {
        if self.state.away.take().is_none() { return; }
        (self.state.now.volume, self.mute, self.dirty) = (self.settings.volume, None, true);
        self.find_next();
    }

    /// Asks for the devices. Spotify's list can be a moment behind: then once more.
    pub(super) fn find_devices(&mut self) {
        let own = self.device.clone();
        self.ask(move |api| {
            for _ in 0..3 {
                let found = api.devices()?;
                if found.iter().any(|d| d.active && d.id != own) { return Ok(found); }
                std::thread::sleep(Duration::from_secs(1));
            }
            api.devices()
        }, Event::Devices);
    }

    pub(super) fn devices(&mut self, devices: Vec<Device>) {
        self.state.devices = devices;
        let Some(there) = self.state.devices.iter().find(|d| d.active && d.id != self.device).filter(|_| self.state.away.is_some()) else { return };
        self.state.away = Some(there.name.clone());
        if self.drag != Some(Bar::Volume) && self.loud.elapsed() > Duration::from_secs(2) { self.state.now.volume = there.volume.unwrap_or(100); }
    }

    /// Does it on the other device. Of many volumes in a row, as while the slider is pulled, only the last one is sent.
    pub(super) fn steer(&self, command: Command) {
        let (api, post, louder) = (self.api.clone(), self.post.clone(), self.louder.clone());
        let number = matches!(command, Command::Volume(_)).then(|| louder.fetch_add(1, Ordering::Relaxed) + 1);
        self.player.run(move || {
            let old = || number.is_some_and(|n| louder.load(Ordering::Relaxed) != n);
            if old() { return; }
            if number.is_some() { std::thread::sleep(Duration::from_millis(250)); if old() { return; } }
            let answer = api.steer(&command);
            post.send(Event::Steered(command, answer));
        });
    }

    /// It did not work there. When the device is gone, the song goes on here if it was to be played.
    pub(super) fn unsteered(&mut self, command: Command, error: ApiError) {
        if self.state.away.is_none() { return; }
        if !matches!(error, ApiError::Http(404, _)) { return self.say(&error.to_string()); }
        self.here();
        self.stop_clock();
        if let (Command::Play(_), Some(track)) = (command, &self.state.now.track) { self.start(self.state.now.context.clone(), Some(track.uri.clone()), self.state.position()); }
    }

    /// The volume of the other device. Some, such as the iPhone, let nobody else change it.
    pub(super) fn volume_there(&mut self, volume: u8) {
        self.dirty = true;
        if self.state.devices.iter().any(|d| d.active && d.id != self.device && d.volume.is_none()) { return self.say(tr!("Громкость этого устройства меняется только на нём самом", "This device's volume can only be changed on the device itself")); }
        (self.state.now.volume, self.loud) = (volume, Instant::now());
        self.steer(Command::Volume(volume));
    }

    /// Messages as Soloist sends them, one in a line of a file that grows: to try a phone that is not there.
    #[cfg(feature = "demo")]
    pub(super) fn hear_file(&self, file: String) {
        let post = self.post.clone();
        std::thread::spawn(move || { let mut heard = 0; loop {
            let all = std::fs::read_to_string(&file).unwrap_or_default();
            for line in all.lines().skip(heard) { heard += 1; if let Some(news) = crate::soloist::parse(line) { post.send(Event::Sound(news)); } }
            std::thread::sleep(Duration::from_millis(100));
        } });
    }
}
