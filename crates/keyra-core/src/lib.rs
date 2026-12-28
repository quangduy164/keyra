//! Domain types independent of Windows, storage and rendering.
#![forbid(unsafe_code)]

pub mod hints;
pub mod hyper;
pub mod search;

pub const SCROLL_WAIT_MS: u32 = 220;
pub const DRAG_PIXELS: u32 = 5;
pub const HELP_MS: u32 = 600;

pub fn scroll_rate(seconds: f64) -> f64 {
    let t = (seconds / 1.8).clamp(0., 1.);
    7.0 + 17.0 * t * t * (3. - 2. * t)
}

pub enum Shortcut {
    WinSpace,
    AltSpace,
    CtrlAltSpace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Notepad,
    Calculator,
    Explorer,
    Quit,
}

impl Command {
    pub fn label(self) -> &'static str {
        match self {
            Self::Notepad => "Notepad",
            Self::Calculator => "Calculator",
            Self::Explorer => "File Explorer",
            Self::Quit => "Quit Keyra",
        }
    }
}

#[derive(Debug)]
pub struct Menu(Vec<Command>);

impl Menu {
    pub fn from_names(names: &[String]) -> Result<Self, String> {
        let mut items = Vec::new();
        for name in names {
            let command = match name.as_str() {
                "notepad" => Command::Notepad,
                "calculator" => Command::Calculator,
                "explorer" => Command::Explorer,
                _ => return Err(format!("Unknown command: {name}")),
            };
            if items.contains(&command) {
                return Err(format!("Duplicate command: {name}"));
            }
            items.push(command);
        }
        items.push(Command::Quit);
        Ok(Self(items))
    }

    pub fn items(&self) -> &[Command] {
        &self.0
    }

    /// Native menu IDs start at 1. Zero means the user cancelled.
    pub fn select(&self, id: usize) -> Option<Command> {
        self.0.get(id.checked_sub(1)?).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_order_and_keeps_exit_available() {
        let menu = Menu::from_names(&["explorer".into(), "notepad".into()]).unwrap();
        assert_eq!(menu.select(0), None);
        assert_eq!(menu.select(1), Some(Command::Explorer));
        assert_eq!(menu.select(3), Some(Command::Quit));
        assert_eq!(menu.select(4), None);
        assert_eq!(
            Menu::from_names(&[]).unwrap().select(1),
            Some(Command::Quit)
        );
    }

    #[test]
    fn rejects_unknown_or_repeated_commands() {
        assert!(Menu::from_names(&["other".into()]).is_err());
        assert!(Menu::from_names(&["notepad".into(), "notepad".into()]).is_err());
    }
}
