//! What can be done in the window of the installation.
use super::*;
use crate::setup;

impl App {
    /// Whether it was something of this window; the few buttons that it shares with the client go on as usual.
    pub(super) fn install(&mut self, action: &Action) -> bool {
        let Some(plan) = &mut self.state.install else { return false };
        match action {
            Action::WantDesktop => plan.desktop ^= true,
            Action::WantAutostart => plan.autostart ^= true,
            Action::Browse(field) => { let (field, post) = (*field, self.post.clone()); own::choose_folder(self.window.0 as isize, move |path| post.send(Event::Picked(field, path))); }
            Action::PutHere if !plan.busy => {
                plan.wrong.clear();
                let (plan, place, cache) = (plan.clone(), self.state.typed(Field::Place).to_string(), self.state.typed(Field::Cache).to_string());
                self.state.focus = None;
                if let Some(plan) = &mut self.state.install { plan.busy = true; }
                let post = self.post.clone();
                std::thread::spawn(move || post.send(Event::Installed(setup::install(&plan, &place, &cache))));
            }
            Action::Focus(Field::Place | Field::Cache) | Action::Language | Action::Minimize | Action::Close => return false,
            _ => {}
        }
        true
    }

    pub(super) fn picked(&mut self, field: Field, path: PathBuf) {
        self.state.inputs.insert(field, Input::with(&setup::inside(&path, field).to_string_lossy()));
        if let Some(plan) = &mut self.state.install { plan.wrong.clear(); }
    }

    pub(super) fn installed(&mut self, result: std::result::Result<(), String>) {
        let Some(plan) = &mut self.state.install else { return };
        plan.busy = false;
        match result { Ok(()) => self.act(Action::Close), Err(words) => plan.wrong = words }
    }
}
