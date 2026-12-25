//! Pure tap/hold logic. No clock, platform handles, or text input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    HintKey,
    TextKey,
    MouseKey,
    Shortcut,
    Caps,
    Navigation(Direction),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenHints,
    OpenText,
    OpenMouse,
    Shortcut,
    Pass,
    Consume,
    Escape,
    Arrow(Direction),
}

#[derive(Default)]
pub struct Hyper {
    pressed_at: Option<u32>,
    chord: bool,
    // Keep consuming repeats and releases even if Caps is released first.
    captured: [bool; 4],
    physical: [bool; 4],
}

impl Hyper {
    pub fn waiting_for_chord(&self) -> bool {
        self.pressed_at.is_some() && !self.chord
    }

    pub fn event(&mut self, key: Key, down: bool, time_ms: u32) -> Action {
        if key == Key::Caps {
            if down {
                if self.pressed_at.is_none() {
                    self.pressed_at = Some(time_ms);
                    self.chord = false;
                }
            } else if let Some(start) = self.pressed_at.take()
                && !self.chord
                && time_ms.wrapping_sub(start) < 180
            {
                return Action::Escape;
            }
            return Action::Consume;
        }
        if self.pressed_at.is_some() && down {
            self.chord = true;
            if key == Key::HintKey {
                return Action::OpenHints;
            }
            if key == Key::TextKey {
                return Action::OpenText;
            }
            if key == Key::MouseKey {
                return Action::OpenMouse;
            }
            if key == Key::Shortcut {
                return Action::Shortcut;
            }
        }
        if let Key::Navigation(direction) = key {
            let i = direction as usize;
            if down && !self.physical[i] {
                self.captured[i] = self.pressed_at.is_some();
            }
            self.physical[i] = down;
            if self.captured[i] {
                if !down {
                    self.captured[i] = false;
                } else if self.pressed_at.is_some() {
                    return Action::Arrow(direction);
                }
                return Action::Consume;
            }
        }
        Action::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::{Action::*, Direction::*, Key::*, *};

    #[test]
    fn shortcuts_require_caps_and_cancel_hold_help() {
        let mut h = Hyper::default();
        assert_eq!(h.event(MouseKey, true, 0), Pass);
        assert_eq!(h.event(Key::Shortcut, true, 1), Pass);
        h.event(Caps, true, 2);
        h.event(Caps, true, 700);
        assert!(h.waiting_for_chord());
        assert_eq!(h.event(Key::Shortcut, true, 710), Action::Shortcut);
        assert!(!h.waiting_for_chord());
        assert_eq!(h.event(Caps, false, 720), Consume);
        h.event(Caps, true, 730);
        assert_eq!(h.event(MouseKey, true, 750), OpenMouse);
        assert_eq!(h.event(Caps, false, 760), Consume);
    }

    #[test]
    fn hint_chord_cancels_escape_and_does_not_steal_plain_f() {
        let mut h = Hyper::default();
        assert_eq!(h.event(HintKey, true, 0), Pass);
        h.event(Caps, true, 10);
        assert_eq!(h.event(HintKey, true, 20), OpenHints);
        assert_eq!(h.event(Caps, false, 30), Consume);
        assert_eq!(h.event(Navigation(Up), true, 40), Pass);
    }

    #[test]
    fn tap_survives_clock_wrap_but_repeat_does_not_restart_timer() {
        let mut h = Hyper::default();
        h.event(Caps, true, u32::MAX - 30);
        assert_eq!(h.event(Caps, false, 20), Escape);
        h.event(Caps, true, 100);
        h.event(Caps, true, 400);
        assert_eq!(h.event(Caps, false, 401), Consume);
    }

    #[test]
    fn chord_never_leaks_a_letter_or_escape_on_release() {
        for d in [Left, Down, Up, Right] {
            let mut h = Hyper::default();
            h.event(Caps, true, 0);
            assert_eq!(h.event(Navigation(d), true, 1), Arrow(d));
            assert_eq!(h.event(Navigation(d), true, 2), Arrow(d));
            assert_eq!(h.event(Caps, false, 3), Consume);
            assert_eq!(h.event(Navigation(d), true, 4), Consume);
            assert_eq!(h.event(Navigation(d), false, 5), Consume);
            assert_eq!(h.event(Navigation(d), true, 6), Pass);
        }
    }

    #[test]
    fn unrelated_keys_and_held_letters_pass_through() {
        let mut h = Hyper::default();
        h.event(Navigation(Up), true, 0);
        h.event(Caps, true, 1);
        assert_eq!(h.event(Navigation(Up), true, 2), Pass);
        assert_eq!(h.event(Navigation(Up), false, 3), Pass);
        assert_eq!(h.event(Other, true, 4), Pass);
        assert_eq!(h.event(Caps, false, 5), Consume);
    }
}
