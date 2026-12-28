//! Only Caps chords consume keys. Unbound letters pass through to the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    HintKey,
    Shortcut,
    Caps,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenHints,
    Shortcut,
    Pass,
    Consume,
}

#[derive(Default)]
pub struct Hyper {
    held: bool,
    chord: bool,
}

impl Hyper {
    pub fn waiting_for_chord(&self) -> bool {
        self.held && !self.chord
    }

    pub fn event(&mut self, key: Key, down: bool) -> Action {
        if key == Key::Caps {
            self.held = down;
            if !down {
                self.chord = false;
            }
            return Action::Consume;
        }
        if self.held && down {
            self.chord = true;
            return match key {
                Key::HintKey => Action::OpenHints,
                Key::Shortcut => Action::Shortcut,
                _ => Action::Pass,
            };
        }
        Action::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbound_letter_cancels_help_without_stealing_input() {
        let mut h = Hyper::default();
        h.event(Key::Caps, true);
        assert!(h.waiting_for_chord());
        assert_eq!(h.event(Key::Other, true), Action::Pass);
        h.event(Key::Caps, true);
        assert!(!h.waiting_for_chord());
        assert_eq!(h.event(Key::Caps, false), Action::Consume);
        assert_eq!(h.event(Key::Other, false), Action::Pass);
        assert_eq!(h.event(Key::HintKey, true), Action::Pass);
    }
}
