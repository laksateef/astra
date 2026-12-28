//! What the keys do, and the choice of other ones.

use slint::platform::Key;

use super::*;
use crate::{Page, Shortcut, Shortcuts};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    PlayPause,
    Forward,
    Backward,
    Next,
    Previous,
    Louder,
    Quieter,
    Mute,
    Shuffle,
    Repeat,
    Fullscreen,
    Lyrics,
    Queue,
    Info,
    Search,
    Finder,
    SelectAll,
    Locate,
    Back,
}

/// Each action with its name in the settings and its usual keys.
const ACTIONS: [(Action, &str, &str); 19] = [
    (Action::PlayPause, "Play or pause", "Space"),
    (Action::Forward, "Forward 5 seconds", "Right"),
    (Action::Backward, "Back 5 seconds", "Left"),
    (Action::Next, "Next track", "Ctrl+Right"),
    (Action::Previous, "Previous track", "Ctrl+Left"),
    (Action::Louder, "Volume up", "Up"),
    (Action::Quieter, "Volume down", "Down"),
    (Action::Mute, "Mute", "M"),
    (Action::Shuffle, "Shuffle", "S"),
    (Action::Repeat, "Repeat", "R"),
    (Action::Fullscreen, "Full screen (also F11)", "F"),
    (Action::Lyrics, "Lyrics", "L"),
    (Action::Queue, "Queue", "Q"),
    (Action::Info, "Track information", "I"),
    (Action::Search, "Search the library", "Ctrl+F"),
    (Action::Finder, "Find anything", "Ctrl+K"),
    (Action::SelectAll, "Select all", "Ctrl+A"),
    (Action::Locate, "Show the playing track", "Ctrl+J"),
    (Action::Back, "Back to the list", "Alt+Left"),
];

/// The name of a key, or nothing for those that only go with others.
fn key_name(text: &str) -> Option<String> {
    let special = [
        (Key::Space, "Space"),
        (Key::RightArrow, "Right"),
        (Key::LeftArrow, "Left"),
        (Key::UpArrow, "Up"),
        (Key::DownArrow, "Down"),
        (Key::Return, "Enter"),
        (Key::Tab, "Tab"),
        (Key::Backspace, "Backspace"),
        (Key::Insert, "Insert"),
        (Key::Home, "Home"),
        (Key::End, "End"),
        (Key::PageUp, "Page up"),
        (Key::PageDown, "Page down"),
        (Key::F1, "F1"),
        (Key::F2, "F2"),
        (Key::F3, "F3"),
        (Key::F4, "F4"),
        (Key::F5, "F5"),
        (Key::F6, "F6"),
        (Key::F7, "F7"),
        (Key::F8, "F8"),
        (Key::F9, "F9"),
        (Key::F10, "F10"),
        (Key::F12, "F12"),
    ];
    if let Some((_, name)) = special.iter().find(|(key, _)| SharedString::from(*key) == text) {
        return Some((*name).into());
    }
    let first = text.chars().next()?;
    // The other special keys are control characters, or in the private range.
    let printable = !first.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&first);
    printable.then(|| text.to_uppercase())
}

/// Such as `Ctrl+Shift+P`.
fn keys_name(text: &str, control: bool, alt: bool, shift: bool) -> Option<String> {
    let key = key_name(text)?;
    // Shift is already in the character of a digit or a sign, differently on each keyboard.
    let shift = shift && (key.chars().count() > 1 || key.chars().all(char::is_alphabetic));
    let held = [(control, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+")];
    Some(held.into_iter().filter(|(held, _)| *held).map(|(_, name)| name).collect::<String>() + &key)
}

/// The keys of an action. The settings only hold those that were changed.
fn keys_of(settings: &Settings, (action, _, usual): &(Action, &str, &'static str)) -> String {
    settings.shortcuts.get(&format!("{action:?}")).cloned().unwrap_or_else(|| (*usual).into())
}

/// Gives `keys` to an action, and takes them from the one that had them, whose name is returned.
fn assign(settings: &mut Settings, index: usize, keys: &str) -> Option<&'static str> {
    let owner = ACTIONS.iter().position(|action| !keys.is_empty() && keys_of(settings, action) == keys);
    let mut set = |index: usize, keys: &str| {
        let (action, _, usual) = ACTIONS[index];
        if keys == usual {
            settings.shortcuts.remove(&format!("{action:?}"));
        } else {
            settings.shortcuts.insert(format!("{action:?}"), keys.into());
        }
    };
    let robbed = owner.filter(|owner| *owner != index);
    if let Some(robbed) = robbed {
        set(robbed, "");
    }
    set(index, keys);
    robbed.map(|robbed| ACTIONS[robbed].1)
}

impl App {
    pub(super) fn connect_shortcuts(self: &Rc<Self>) {
        let shortcuts = self.window.global::<Shortcuts>();
        let weak = Rc::downgrade(self);
        shortcuts.on_pressed(move |text, control, alt, shift, repeated| {
            weak.upgrade().is_some_and(|app| app.key_pressed(&text, keys_name(&text, control, alt, shift), repeated))
        });
        on!(self, shortcuts, on_change, |app, index| {
            let index = index as usize;
            app.wait_for_keys(Some(index).filter(|index| app.new_shortcut.get() != Some(*index)));
        });
        on!(self, shortcuts, on_reset, |app, index| app.set_shortcut(index as usize, ACTIONS[index as usize].2));
    }

    fn wait_for_keys(&self, index: Option<usize>) {
        self.new_shortcut.set(index);
        self.window.global::<Shortcuts>().set_waiting(index.map_or(-1, |index| index as i32));
    }

    fn set_shortcut(&self, index: usize, keys: &str) {
        let robbed = assign(&mut self.settings.borrow_mut(), index, keys);
        if let Some(name) = robbed {
            self.notice(&format!("{keys} was for “{name}”, which has no shortcut now."));
        }
        self.changed.set(true);
        self.wait_for_keys(None);
        self.show_shortcuts();
    }

    pub(super) fn show_shortcuts(&self) {
        let settings = self.settings.borrow();
        let list: Vec<Shortcut> = ACTIONS
            .iter()
            .map(|action| {
                let keys = keys_of(&settings, action);
                Shortcut { name: action.1.into(), changed: keys != action.2, keys: keys.into() }
            })
            .collect();
        self.window.global::<Shortcuts>().set_list(ModelRc::new(VecModel::from(list)));
    }

    fn key_pressed(self: &Rc<Self>, text: &str, keys: Option<String>, repeated: bool) -> bool {
        if let Some(index) = self.new_shortcut.get() {
            if self.window.global::<Shelf>().get_page() == Page::Settings {
                if SharedString::from(Key::Escape) == text {
                    self.wait_for_keys(None);
                } else if SharedString::from(Key::Delete) == text {
                    self.set_shortcut(index, "");
                } else if let Some(keys) = keys {
                    self.set_shortcut(index, &keys);
                }
                return true;
            }
            self.wait_for_keys(None);
        }
        let Some(keys) = keys else { return false };
        let found = ACTIONS.iter().find(|action| keys_of(&self.settings.borrow(), action) == keys);
        let Some((action, _, _)) = found else { return false };
        if !repeated || matches!(action, Action::Forward | Action::Backward | Action::Louder | Action::Quieter) {
            self.run_action(*action);
        }
        true
    }

    fn run_action(self: &Rc<Self>, action: Action) {
        let shelf = self.window.global::<Shelf>();
        let louder = |step: f32| {
            self.change_volume(|s| {
                s.volume = (s.volume + step).clamp(0.0, 1.0);
                s.muted = false;
            });
        };
        let seek = |step: f64| self.seek((self.playback.position.get() + step).clamp(0.0, self.duration()));
        match action {
            Action::PlayPause => self.toggle_play(),
            Action::Forward => seek(5.0),
            Action::Backward => seek(-5.0),
            Action::Next => self.skip(),
            Action::Previous => self.previous(),
            Action::Louder => louder(0.05),
            Action::Quieter => louder(-0.05),
            Action::Mute => self.change_volume(|s| s.muted = !s.muted),
            Action::Shuffle => self.toggle_shuffle(),
            Action::Repeat => self.cycle_repeat(),
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::Lyrics => {
                let words = self.window.global::<crate::Words>();
                words.set_open(!words.get_open());
            }
            Action::Queue => shelf.set_queue_open(!shelf.get_queue_open()),
            Action::Info => shelf.set_info_open(!shelf.get_info_open()),
            Action::Search => {
                shelf.set_page(Page::Library);
                let shortcuts = self.window.global::<Shortcuts>();
                shortcuts.set_searches(shortcuts.get_searches() + 1);
            }
            Action::Finder => self.window.global::<crate::Finder>().set_open(true),
            Action::SelectAll => shelf.invoke_select_all(),
            Action::Locate => shelf.invoke_locate(),
            Action::Back => {
                let words = self.window.global::<crate::Words>();
                if words.get_open() {
                    words.set_open(false);
                } else if shelf.get_page() != Page::Library {
                    shelf.set_page(Page::Library);
                } else if shelf.get_detail_open() {
                    self.close_group();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keys() {
        let right = SharedString::from(Key::RightArrow);
        assert_eq!(keys_name(&right, true, false, true).unwrap(), "Ctrl+Shift+Right");
        assert_eq!(keys_name("s", false, false, false).unwrap(), "S");
        assert_eq!(keys_name(" ", false, false, false).unwrap(), "Space");
        // On a French keyboard digits need Shift.
        assert_eq!(keys_name("1", true, false, true).unwrap(), "Ctrl+1");
        for alone in [Key::Control, Key::Shift, Key::Alt, Key::Escape] {
            assert!(keys_name(&SharedString::from(alone), true, false, false).is_none());
        }
    }

    #[test]
    fn keys_have_one_action() {
        let mut settings = Settings::default();
        let keys = |settings: &Settings, index: usize| keys_of(settings, &ACTIONS[index]);
        assert_eq!(assign(&mut settings, 0, "M"), Some("Mute"));
        assert_eq!((keys(&settings, 0), keys(&settings, 7)), ("M".into(), "".into()));
        assert_eq!(assign(&mut settings, 7, "M"), Some("Play or pause"));
        assert_eq!(assign(&mut settings, 0, "Space"), None);
        assert!(settings.shortcuts.is_empty());
    }
}
