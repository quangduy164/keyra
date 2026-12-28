use crate::Result;
use gtk::{
    gio::{self, Settings},
    glib,
    prelude::*,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

const UUID: &str = "keyra@keyra.local";
const SPACE: &str = "<Super>space";
const SWITCH: &str = "switch-input-source";
const OPTIONS: &str = "xkb-options";
struct Config {
    local: Settings,
    wm: Settings,
    sources: Settings,
    root: PathBuf,
    package: PathBuf,
}

impl Config {
    fn new(root: PathBuf, package: PathBuf) -> Result<Self> {
        let schemas = gio::SettingsSchemaSource::from_directory(
            package.join("schemas"),
            gio::SettingsSchemaSource::default().as_ref(),
            false,
        )?;
        let schema = schemas
            .lookup("org.gnome.shell.extensions.keyra", false)
            .ok_or("Missing Keyra schema")?;
        Ok(Self {
            local: Settings::new_full(&schema, gio::SettingsBackend::NONE, None),
            wm: Settings::new("org.gnome.desktop.wm.keybindings"),
            sources: Settings::new("org.gnome.desktop.input-sources"),
            root,
            package,
        })
    }
    fn prepare(&self) -> Result {
        for rel in ["xkb/rules/evdev", "xkb/symbols/keyra"] {
            let path = self.root.join(rel);
            let data = fs::read(self.package.join(rel))?;
            fs::create_dir_all(path.parent().unwrap())?;
            if !path.try_exists()? {
                fs::File::create_new(&path)?.write_all(&data)?;
            } else if fs::read(&path)? != data {
                // Only upgrade the unchanged Preview 2 symbols.
                let old = fs::read_to_string(&path)?.replace("\r\n", "\n");
                if rel != "xkb/symbols/keyra"
                    || path.is_symlink()
                    || glib::compute_checksum_for_data(glib::ChecksumType::Sha256, old.as_bytes())
                        .as_deref()
                        != Some("d474905c8dab5befe711662c93e8c683ba7e278127db50d2d3b000b1626a9aab")
                {
                    return Err(format!("Existing XKB configuration: {}", path.display()).into());
                }
                glib::file_set_contents(path, &data)?;
            }
        }
        Ok(())
    }
    fn caps(&self, on: bool) -> Result {
        let opts = self.sources.strv(OPTIONS);
        let mut keys: Vec<_> = opts
            .iter()
            .map(|s| s.as_str())
            .filter(|s| *s != "keyra:caps")
            .collect();
        if on {
            if keys
                .iter()
                .any(|s| s.contains("caps") || s.starts_with("lv5:"))
            {
                return Err("Custom Caps mapping detected".into());
            }
            self.prepare()?;
            keys.push("keyra:caps");
        }
        self.sources.set_strv(OPTIONS, keys)?;
        self.local.set_boolean("hyper", on)?;
        self.local.set_boolean("ready", on)?;
        Ok(())
    }
    fn shortcut(&self, on: bool) -> Result {
        let opts = self.wm.strv(SWITCH);
        let mut keys: Vec<_> = opts.iter().map(|s| s.as_str()).collect();
        if on {
            if keys.contains(&SPACE) {
                keys.retain(|k| *k != SPACE);
                self.wm.set_strv(SWITCH, keys)?;
                self.local.set_boolean("restore-space", true)?;
            }
            self.local.set_strv("keyra-launcher", [SPACE])?;
        } else {
            self.local.set_strv("keyra-launcher", Vec::<&str>::new())?;
            if self.local.boolean("restore-space") {
                if !keys.contains(&SPACE) {
                    keys.insert(0, SPACE);
                    self.wm.set_strv(SWITCH, keys)?;
                }
                self.local.set_boolean("restore-space", false)?;
            }
        }
        Ok(())
    }
    fn apply(&self, cmd: &str, extension: impl FnOnce(&str) -> Result) -> Result {
        let keys = [
            (&self.wm, SWITCH),
            (&self.sources, OPTIONS),
            (&self.local, "restore-space"),
            (&self.local, "keyra-launcher"),
            (&self.local, "ready"),
            (&self.local, "hyper"),
        ];
        let before = keys.map(|(s, k)| (s, k, s.user_value(k)));
        let result = (|| {
            match cmd {
                "prepare" => {
                    self.prepare()?;
                    self.local.set_boolean("ready", true)?;
                }
                "caps-on" | "caps-off" => self.caps(cmd == "caps-on")?,
                "win-space" | "default-space" => self.shortcut(cmd == "win-space")?,
                "enable" | "disable" => {
                    if cmd == "enable" {
                        self.prepare()?;
                    }
                    self.local.set_boolean("ready", cmd == "enable")?;
                    self.shortcut(cmd == "enable")?;
                    if cmd == "disable"
                        && self.sources.strv(OPTIONS).iter().any(|s| s == "keyra:caps")
                    {
                        self.caps(false)?;
                    }
                    Settings::sync();
                    extension(cmd)?;
                }
                "info" => {
                    println!(
                        "Keyra Preview 7 | Wayland: {} | XKB: {} | Hyper: {} | Super+Space: {}",
                        std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland"),
                        self.sources.strv(OPTIONS).iter().any(|s| s == "keyra:caps"),
                        self.local.boolean("ready") && self.local.boolean("hyper"),
                        self.local.strv("keyra-launcher").iter().any(|s| s == SPACE)
                    );
                    return extension(cmd);
                }
                _ => return Err("Unknown Keyra command".into()),
            }
            Ok(())
        })();
        if result.is_err() {
            for (settings, key, value) in before.into_iter().rev() {
                if settings.user_value(key) == value {
                    continue;
                }
                if let Some(v) = value {
                    settings.set_value(key, &v)?
                } else {
                    settings.reset(key)
                }
            }
        }
        Settings::sync();
        result
    }
}

fn extension(cmd: &str) -> Result {
    if !Command::new("gnome-extensions")
        .args([cmd, UUID])
        .status()?
        .success()
    {
        return Err("gnome-extensions failed".into());
    }
    if cmd == "enable" {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
        let name = "org.gnome.Shell.Extensions";
        let reply = bus.call_sync(
            Some(name),
            "/org/gnome/Shell/Extensions",
            name,
            "GetExtensionInfo",
            Some(&(UUID,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
            gio::Cancellable::NONE,
        )?;
        let info = glib::VariantDict::new(Some(&reply.child_value(0)));
        if info.lookup::<f64>("state").ok().flatten() != Some(1.)
            && info.lookup::<u32>("state").ok().flatten() != Some(1)
        {
            return Err("Keyra is not active. Check keyra info and log in again.".into());
        }
    }
    Ok(())
}

pub fn run(cmd: &str) -> Result {
    let exe = std::env::current_exe()?;
    let prefix = exe
        .parent()
        .and_then(Path::parent)
        .ok_or("Invalid install path")?;
    Config::new(glib::user_config_dir(), prefix.join("share/keyra"))?.apply(cmd, extension)
}

#[test]
#[ignore = "requires memory GSettings and GNOME schemas"]
fn shortcut_rollback() {
    assert_eq!(std::env::var("GSETTINGS_BACKEND").as_deref(), Ok("memory"));
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("package");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../linux");
    fs::create_dir_all(package.join("schemas")).unwrap();
    std::os::unix::fs::symlink(src.join("xkb"), package.join("xkb")).unwrap();
    assert!(
        Command::new("glib-compile-schemas")
            .arg("--targetdir")
            .arg(package.join("schemas"))
            .arg(src.join("gnome/schemas"))
            .status()
            .unwrap()
            .success()
    );
    let cfg = Config::new(tmp.path().into(), package).unwrap();
    let original = [SPACE, "<Alt>space"];
    cfg.wm.set_strv(SWITCH, original).unwrap();
    cfg.sources
        .set_strv(OPTIONS, ["caps:super", "compose:ralt"])
        .unwrap();
    cfg.caps(false).unwrap();
    assert!(cfg.caps(true).is_err());
    assert_eq!(
        cfg.sources.strv(OPTIONS).as_slice(),
        ["caps:super", "compose:ralt"]
    );
    assert!(cfg.apply("enable", |_| Err("not active".into())).is_err());
    assert_eq!(cfg.wm.strv(SWITCH).as_slice(), original);
    assert!(!cfg.local.boolean("restore-space"));
    cfg.apply("enable", |_| Ok(())).unwrap();
    assert_eq!(cfg.wm.strv(SWITCH).as_slice(), ["<Alt>space"]);
    cfg.apply("disable", |_| Ok(())).unwrap();
    assert_eq!(cfg.wm.strv(SWITCH).as_slice(), original);
}

#[test]
fn caps_layout() {
    use xkbcommon::xkb::*;
    let mut ctx = Context::new(CONTEXT_NO_DEFAULT_INCLUDES);
    assert!(
        ctx.include_path_append(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../linux/xkb"))
    );
    assert!(ctx.include_path_append_default());
    let map = Keymap::new_from_names(
        &ctx,
        "evdev",
        "pc105",
        "us",
        "",
        Some("keyra:caps".into()),
        KEYMAP_COMPILE_NO_FLAGS,
    )
    .unwrap();
    let mut state = State::new(&map);
    let keys = [25, 38, 39, 40, 41, 55, 43, 111, 116].map(Keycode::new);
    let read = |s: &State| keys.map(|k| s.key_get_one_sym(k).raw());
    let normal = read(&state);
    assert_eq!(&normal[..7], &b"wasdfvh".map(u32::from));
    assert_eq!(&normal[7..], &[0xff52, 0xff54]);
    state.update_key(Keycode::new(66), KeyDirection::Down);
    assert_eq!(state.serialize_mods(STATE_MODS_EFFECTIVE), 32);
    assert_eq!(read(&state), normal);
    state.update_key(Keycode::new(66), KeyDirection::Up);
    assert_eq!(state.serialize_mods(STATE_MODS_EFFECTIVE), 0);
    for expected in [b"WASDFVH", b"wasdfvh"] {
        state.update_key(Keycode::new(248), KeyDirection::Down);
        state.update_key(Keycode::new(248), KeyDirection::Up);
        assert_eq!(&read(&state)[..7], &expected.map(u32::from));
    }
}
