#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use keyra_core::{
    Menu,
    keys::{Bindings, Chord, Slot},
};
use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../config/default.toml");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    shortcut: String,
    #[serde(default)]
    hyper: bool,
    // Accept older configs without restoring retired bindings.
    #[serde(default, rename = "extended_shortcuts")]
    _legacy_extended: bool,
    commands: Vec<String>,
}

fn parse(text: &str) -> Result<(Chord, Menu, bool), String> {
    let config: Config = toml::from_str(text).map_err(|e| e.to_string())?;
    let unsupported = || format!("Unsupported shortcut: {}", config.shortcut);
    let shortcut = Chord::parse(&config.shortcut).ok_or_else(unsupported)?;
    Bindings::default()
        .set(Slot::Launcher, shortcut)
        .map_err(|_| unsupported())?;
    Ok((shortcut, Menu::from_names(&config.commands)?, config.hyper))
}

fn run() -> Result<(), String> {
    let custom = std::env::args_os().nth(1);
    let text = match &custom {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|e| format!("Cannot read {path:?}: {e}"))?
        }
        None => DEFAULTS.into(),
    };
    let config = parse(&text)?;
    #[cfg(windows)]
    {
        let (shortcut, menu, hyper) = config;
        keyra_windows::run(shortcut, &menu, hyper, custom.is_none())
    }
    #[cfg(not(windows))]
    {
        let _ = config;
        Err(format!(
            "Desktop integration is not yet available on {}",
            std::env::consts::OS
        ))
    }
}

fn main() -> std::process::ExitCode {
    if let Err(error) = run() {
        eprintln!("Keyra: {error}");
        #[cfg(all(windows, not(debug_assertions)))]
        keyra_windows::report_error(&error);
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_config_is_usable() {
        let (shortcut, menu, hyper) = parse(DEFAULTS).unwrap();
        assert_eq!(shortcut.to_string(), "Win+Space");
        assert!(!hyper);
        assert!(parse(&format!("{DEFAULTS}\nextended_shortcuts = true")).is_ok());
        assert_eq!(menu.items(), &[keyra_core::Command::Quit]);
    }

    #[test]
    fn fails_on_typos_instead_of_registering_an_unexpected_key() {
        assert!(parse(&DEFAULTS.replace("Win+Space", "Win+Spce")).is_err());
        assert!(parse(&DEFAULTS.replace("Win+Space", "Space")).is_err());
        assert!(parse(&DEFAULTS.replace("Win+Space", "Ctrl+Alt+K")).is_ok());
        assert!(parse(&format!("{DEFAULTS}\nextra = true")).is_err());
    }
}
