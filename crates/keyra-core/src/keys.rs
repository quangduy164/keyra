//! Rebindable shortcuts shared by every platform. No OS key codes here.
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Letter(u8),
    Digit(u8),
    F(u8),
    Up,
    Down,
    Left,
    Right,
    Space,
}

impl Key {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "Up" => Self::Up,
            "Down" => Self::Down,
            "Left" => Self::Left,
            "Right" => Self::Right,
            "Space" => Self::Space,
            _ => match name.as_bytes() {
                [c @ b'A'..=b'Z'] => Self::Letter(*c),
                [c @ b'0'..=b'9'] => Self::Digit(*c),
                [b'F', ..] => match name[1..].parse() {
                    Ok(n @ 1..=12) if !name[1..].starts_with('0') => Self::F(n),
                    _ => return None,
                },
                _ => return None,
            },
        })
    }

    // What the user sees on a key cap; arrows are easier to scan as glyphs.
    pub fn symbol(self) -> String {
        match self {
            Self::Up => "↑".into(),
            Self::Down => "↓".into(),
            Self::Left => "←".into(),
            Self::Right => "→".into(),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Letter(c) | Self::Digit(c) => write!(f, "{}", *c as char),
            Self::F(n) => write!(f, "F{n}"),
            Self::Up => f.write_str("Up"),
            Self::Down => f.write_str("Down"),
            Self::Left => f.write_str("Left"),
            Self::Right => f.write_str("Right"),
            Self::Space => f.write_str("Space"),
        }
    }
}

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;
const MODS: [(u8, &str); 4] = [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub mods: u8,
    pub key: Key,
}

impl Chord {
    pub const fn plain(key: Key) -> Self {
        Self { mods: 0, key }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<_> = text.split('+').collect();
        let key = Key::parse(parts.pop()?)?;
        let mut mods = 0;
        for part in parts {
            let bit = MODS.iter().find(|m| m.1 == part)?.0;
            if mods & bit != 0 {
                return None;
            }
            mods |= bit;
        }
        Some(Self { mods, key })
    }

    fn joined(self, separator: &str, key: String) -> String {
        let mut parts: Vec<_> = MODS
            .iter()
            .filter(|m| self.mods & m.0 != 0)
            .map(|m| m.1.to_string())
            .collect();
        parts.push(key);
        parts.join(separator)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.joined("+", self.key.to_string()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Launcher,
    Hints,
    Toggle,
    ScrollUp,
    ScrollDown,
}

impl Slot {
    pub const ALL: [Self; 5] = [
        Self::Launcher,
        Self::Hints,
        Self::Toggle,
        Self::ScrollUp,
        Self::ScrollDown,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Launcher => "launcher",
            Self::Hints => "hints",
            Self::Toggle => "toggle",
            Self::ScrollUp => "scroll_up",
            Self::ScrollDown => "scroll_down",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Launcher => "Mở tìm kiếm",
            Self::Hints => "Chọn theo nhãn",
            Self::Toggle => "Bật / tắt Hyper",
            Self::ScrollUp => "Cuộn lên",
            Self::ScrollDown => "Cuộn xuống",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// The launcher needs Ctrl, Alt or Win so typing stays possible.
    Modifier,
    /// Caps already is the modifier of the other slots.
    Plain,
    Reserved,
    Taken(Slot),
}

impl Reject {
    pub fn message(self) -> &'static str {
        match self {
            Self::Modifier => "Phím mở tìm kiếm cần kèm Ctrl, Alt hoặc Win/Super.",
            Self::Plain => "Sau Caps chỉ dùng một phím, không kèm Ctrl, Alt, Shift hoặc Win/Super.",
            Self::Reserved => "Tổ hợp này dành cho hệ thống.",
            Self::Taken(Slot::Hints) => "Phím này đã dùng cho Chọn theo nhãn.",
            Self::Taken(Slot::Toggle) => "Phím này đã dùng cho Bật / tắt Hyper.",
            Self::Taken(Slot::ScrollUp) => "Phím này đã dùng cho Cuộn lên.",
            Self::Taken(Slot::ScrollDown) => "Phím này đã dùng cho Cuộn xuống.",
            Self::Taken(Slot::Launcher) => "Phím này đã dùng cho Mở tìm kiếm.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings([Chord; 5]);

impl Default for Bindings {
    fn default() -> Self {
        Self([
            Chord {
                mods: WIN,
                key: Key::Space,
            },
            Chord::plain(Key::Letter(b'F')),
            Chord::plain(Key::Letter(b'H')),
            Chord::plain(Key::Up),
            Chord::plain(Key::Down),
        ])
    }
}

impl Bindings {
    pub fn get(&self, slot: Slot) -> Chord {
        self.0[slot as usize]
    }

    fn check(&self, slot: Slot, chord: Chord) -> Result<(), Reject> {
        if slot == Slot::Launcher {
            if chord.mods & (CTRL | ALT | WIN) == 0 {
                return Err(Reject::Modifier);
            }
            // Closing the focused window must never open the launcher instead.
            if chord.mods == ALT && chord.key == Key::F(4) {
                return Err(Reject::Reserved);
            }
            return Ok(());
        }
        if chord.mods != 0 {
            return Err(Reject::Plain);
        }
        match Slot::ALL[1..]
            .iter()
            .find(|&&other| other != slot && self.get(other) == chord)
        {
            Some(&other) => Err(Reject::Taken(other)),
            None => Ok(()),
        }
    }

    pub fn set(&mut self, slot: Slot, chord: Chord) -> Result<(), Reject> {
        self.check(slot, chord)?;
        self.0[slot as usize] = chord;
        Ok(())
    }

    pub fn label(&self, slot: Slot) -> String {
        let chord = self.get(slot);
        let keys = chord.joined(" + ", chord.key.symbol());
        if slot == Slot::Launcher {
            keys
        } else {
            format!("Caps + {keys}")
        }
    }

    /// Unknown or conflicting saved data never leaves a function unreachable:
    /// the whole Caps layer falls back together, the launcher on its own.
    pub fn parse(text: &str, base: &Self) -> Self {
        let mut next = base.clone();
        for line in text.lines() {
            if let Some((id, value)) = line.split_once('=')
                && let Some(&slot) = Slot::ALL.iter().find(|s| s.id() == id.trim())
                && let Some(chord) = Chord::parse(value.trim())
            {
                next.0[slot as usize] = chord;
            }
        }
        if next
            .check(Slot::Launcher, next.get(Slot::Launcher))
            .is_err()
        {
            next.0[0] = base.0[0];
        }
        if Slot::ALL[1..]
            .iter()
            .any(|&slot| next.check(slot, next.get(slot)).is_err())
        {
            next.0[1..].copy_from_slice(&base.0[1..]);
        }
        next
    }

    pub fn serialize(&self) -> String {
        Slot::ALL
            .iter()
            .map(|&slot| format!("{}={}\n", slot.id(), self.get(slot)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_reject_lookalikes() {
        for name in ["A", "Z", "0", "9", "F1", "F12", "Up", "Space"] {
            assert_eq!(Key::parse(name).unwrap().to_string(), name);
        }
        for name in ["", "a", "F0", "F13", "F01", "Esc", "Spce", "AB"] {
            assert_eq!(Key::parse(name), None, "{name}");
        }
        let chord = Chord::parse("Ctrl+Alt+Space").unwrap();
        assert_eq!(chord.mods, CTRL | ALT);
        assert_eq!(chord.to_string(), "Ctrl+Alt+Space");
        for text in ["Ctrl+Ctrl+A", "Super+A", "Ctrl+", "+A"] {
            assert_eq!(Chord::parse(text), None, "{text}");
        }
    }

    #[test]
    fn caps_keys_stay_unique_and_launcher_keeps_a_modifier() {
        let mut keys = Bindings::default();
        let plain = |name| Chord::plain(Key::parse(name).unwrap());
        assert_eq!(
            keys.set(Slot::Hints, plain("H")),
            Err(Reject::Taken(Slot::Toggle))
        );
        assert_eq!(keys.set(Slot::Hints, plain("F")), Ok(()));
        assert_eq!(keys.set(Slot::Hints, plain("G")), Ok(()));
        assert_eq!(keys.set(Slot::Toggle, plain("F")), Ok(()));
        assert_eq!(
            keys.set(Slot::ScrollUp, Chord::parse("Ctrl+K").unwrap()),
            Err(Reject::Plain)
        );
        assert_eq!(keys.set(Slot::Launcher, plain("K")), Err(Reject::Modifier));
        assert_eq!(
            keys.set(Slot::Launcher, Chord::parse("Shift+K").unwrap()),
            Err(Reject::Modifier)
        );
        assert_eq!(
            keys.set(Slot::Launcher, Chord::parse("Alt+F4").unwrap()),
            Err(Reject::Reserved)
        );
        // The launcher lives outside the Caps layer.
        assert_eq!(
            keys.set(Slot::Launcher, Chord::parse("Alt+G").unwrap()),
            Ok(())
        );
        assert_eq!(keys.label(Slot::Launcher), "Alt + G");
        assert_eq!(keys.label(Slot::Hints), "Caps + G");
        assert_eq!(Bindings::default().label(Slot::ScrollUp), "Caps + ↑");
    }

    #[test]
    fn saved_keys_survive_a_swap_but_not_a_conflict() {
        let base = Bindings::default();
        let swapped = Bindings::parse("hints=H\ntoggle = F\nlauncher=Alt+Space\n", &base);
        assert_eq!(swapped.label(Slot::Hints), "Caps + H");
        assert_eq!(swapped.label(Slot::Toggle), "Caps + F");
        assert_eq!(Bindings::parse(&swapped.serialize(), &base), swapped);
        let broken = Bindings::parse("hints=H\nlauncher=K\nscroll_up=Left\nother=1", &base);
        assert_eq!(broken, base);
        let partial = Bindings::parse("launcher=Ctrl+Alt+K\nhints=Esc", &base);
        assert_eq!(partial.label(Slot::Launcher), "Ctrl + Alt + K");
        assert_eq!(partial.get(Slot::Hints), base.get(Slot::Hints));
    }
}
