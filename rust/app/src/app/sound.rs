//! What is done to the sound: volume, limiter and the room heard in headphones.

use astra_core::dsp::DspConfig;
use astra_core::spatial::{Mode, Room};

use super::*;

impl App {
    pub(super) fn connect_sound(self: &Rc<Self>) {
        let preferences = self.window.global::<Preferences>();
        on!(self, preferences, on_choose_spatial, |app, mode| app.change_room(|s| {
            s.spatial = [Mode::Off, Mode::Speakers, Mode::Surround][mode as usize];
        }));
        on!(self, preferences, on_set_spatial_angle, |app, angle| app.change_room(|s| s.spatial_angle = angle));
    }

    pub(super) fn apply_sound(&self) {
        self.changed.set(true);
        let settings = self.settings.borrow();
        let config = DspConfig {
            volume: settings.volume,
            muted: settings.muted,
            limiter: settings.limiter,
            ..Default::default()
        };
        self.send(move |engine| drop(engine.call(Command::SetDsp(config))));
    }

    fn change_room(&self, change: impl FnOnce(&mut Settings)) {
        let room = |s: &Settings| (s.spatial, s.spatial_angle);
        let before = room(&self.settings.borrow());
        change(&mut self.settings.borrow_mut());
        if room(&self.settings.borrow()) != before {
            self.changed.set(true);
            self.show_preferences();
            self.apply_room();
        }
    }

    pub(super) fn apply_room(&self) {
        let settings = self.settings.borrow();
        let room = Room { mode: settings.spatial, angle: settings.spatial_angle };
        self.send(move |engine| drop(engine.call(Command::SetRoom(room))));
    }
}
