//! Win32 adapter. All window and menu handles stay on the message thread.
#![cfg(windows)]
mod app_window;
mod automation;
mod bindings;
mod controls;
mod diagnostics;
mod documents;
mod drag;
mod hints;
mod keyboard;
mod launcher;
mod search;
use keyboard::START_HINTS;
mod overlay;
mod pacing;
mod scroll;
mod tray;
mod tray_menu;
mod ui;
use keyra_core::{Command, Menu};
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::HWND,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub use keyra_core::keys::Chord;
use keyra_core::keys::{self, Bindings, Slot};

const HOTKEY: i32 = 1;
const STOP: i32 = 2;
const TOGGLE: usize = 100;
const HINTS: usize = 102;
const KEYS: usize = 103;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn report_error(error: &str) {
    // SAFETY: both strings are terminated and remain valid for the modal call.
    unsafe {
        MessageBoxW(null_mut(), wide(error).as_ptr(), w!("Keyra"), MB_ICONERROR);
    }
}

struct Instance(windows_sys::Win32::Foundation::HANDLE);

impl Instance {
    fn acquire() -> Result<Option<Self>, String> {
        use windows_sys::Win32::{Foundation::*, System::Threading::CreateMutexW};
        // SAFETY: the session-local mutex lives until the message loop exits.
        unsafe {
            let handle = CreateMutexW(null(), 0, w!("Local\\Keyra.Launcher"));
            if handle.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            let instance = Self(handle);
            Ok((GetLastError() != ERROR_ALREADY_EXISTS).then_some(instance))
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

struct Popup {
    owner: HWND,
    chord: Chord,
    launcher_hook: Option<keyboard::Hook>,
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: the popup owns both handles on this thread.
        unsafe {
            self.release();
            DestroyWindow(self.owner);
        }
    }
}

impl Popup {
    fn new(chord: Chord) -> Result<Self, String> {
        // SAFETY: STATIC is a predefined class. This hidden top-level window
        // owns the popup and receives tray events.
        unsafe {
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Keyra"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if owner.is_null() {
                return Err(io::Error::last_os_error().to_string());
            }
            let mut popup = Self {
                launcher_hook: None,
                owner,
                chord,
            };
            popup.register(chord)?;
            Ok(popup)
        }
    }

    fn release(&mut self) {
        self.launcher_hook = None;
        // SAFETY: unregistering an absent hotkey only fails.
        unsafe {
            UnregisterHotKey(self.owner, HOTKEY);
        }
    }

    fn register(&mut self, chord: Chord) -> Result<(), String> {
        // Windows reserves Win+Space. A hook relays that exact chord through
        // an unused function key; every other chord is a plain hotkey.
        let relay = chord.mods == keys::WIN && chord.key == keys::Key::Space;
        let mut mods = MOD_NOREPEAT;
        for (bit, flag) in [
            (keys::CTRL, MOD_CONTROL),
            (keys::ALT, MOD_ALT),
            (keys::SHIFT, MOD_SHIFT),
            (keys::WIN, MOD_WIN),
        ] {
            if chord.mods & bit != 0 {
                mods |= flag;
            }
        }
        let codes = if relay {
            VK_F13..=VK_F24
        } else {
            let code = bindings::vk(chord.key);
            code..=code
        };
        let owner = self.owner;
        let Some(code) = codes
            .rev()
            .find(|&vk| unsafe { RegisterHotKey(owner, HOTKEY, mods, vk.into()) } != 0)
        else {
            return Err(format!(
                "Cannot register shortcut. Check for conflicts or another Keyra instance: {}",
                io::Error::last_os_error()
            ));
        };
        if relay {
            self.launcher_hook = Some(keyboard::Hook::launcher(code)?);
        }
        Ok(())
    }

    // Keep the previous chord working if another program owns the new one.
    fn bind(&mut self, chord: Chord) -> Result<(), String> {
        if chord == self.chord {
            return Ok(());
        }
        self.release();
        if let Err(error) = self.register(chord) {
            self.release();
            self.register(self.chord)?;
            return Err(error);
        }
        self.chord = chord;
        Ok(())
    }
}

struct Session {
    remember: bool,
    tray: tray::Tray,
    owner: HWND,
}

impl Session {
    fn change_hyper(&mut self, enabled: bool) -> Result<(), String> {
        self.set_hyper(enabled)?;
        if self.remember {
            search::save_hyper(enabled)
                .map_err(|e| format!("Không lưu được trạng thái Hyper: {e}"))?;
        }
        Ok(())
    }

    fn set_hyper(&mut self, enabled: bool) -> Result<(), String> {
        if enabled == keyboard::enabled() {
            return Ok(());
        }
        if enabled {
            // Do not enable Hyper unless the emergency shortcut is available.
            if unsafe {
                RegisterHotKey(
                    self.owner,
                    STOP,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    VK_BACK.into(),
                )
            } == 0
            {
                return Err("Ctrl+Alt+Backspace unavailable. Hyper remains off.".into());
            }
        } else {
            // SAFETY: shortcut was registered by this session.
            unsafe {
                UnregisterHotKey(self.owner, STOP);
            }
        }
        keyboard::set_enabled(enabled);
        self.tray.update(enabled);
        Ok(())
    }
}

// Apply an edit from the shortcut screen: hotkey first, then the Caps layer.
fn apply_keys(launcher: &mut launcher::Launcher, popup: &mut Popup, remember: bool) -> bool {
    let Some(next) = launcher.take_keys() else {
        return false;
    };
    if popup.bind(next.get(Slot::Launcher)).is_err() {
        launcher.keys_applied(Some("Phím này đang được Windows hoặc ứng dụng khác dùng."));
        return false;
    }
    let saved = !remember || search::save_keys(next.serialize()).is_ok();
    bindings::store(next);
    launcher.keys_applied((!saved).then_some("Đã đổi phím nhưng không lưu được."));
    true
}

pub fn run(shortcut: Chord, menu: &Menu, hyper: bool, remember: bool) -> Result<(), String> {
    diagnostics::init();
    let Some(_instance) = Instance::acquire()? else {
        return Ok(());
    };
    // SAFETY: set pixel coordinates before creating any HWND on this thread.
    unsafe {
        use windows_sys::Win32::UI::HiDpi::*;
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut defaults = Bindings::default();
    defaults
        .set(Slot::Launcher, shortcut)
        .map_err(|_| format!("Unsupported shortcut: {shortcut}"))?;
    let mut saved = match search::load_keys() {
        Some(text) if remember => Bindings::parse(&text, &defaults),
        _ => defaults.clone(),
    };
    let mut popup = match Popup::new(saved.get(Slot::Launcher)) {
        Ok(popup) => popup,
        Err(_) if saved.get(Slot::Launcher) != shortcut => {
            let popup = Popup::new(shortcut)?;
            report_error(&format!(
                "Không đăng ký được {}. Keyra tạm dùng {}.",
                saved.label(Slot::Launcher),
                defaults.label(Slot::Launcher)
            ));
            let _ = saved.set(Slot::Launcher, shortcut);
            popup
        }
        Err(error) => return Err(error),
    };
    bindings::init(defaults, saved);
    let mut launcher = launcher::Launcher::new()?;
    let _keyboard = keyboard::Hook::install(popup.owner)?;
    let mut session = Session {
        remember,
        tray: tray::Tray::new(popup.owner)?,
        owner: popup.owner,
    };
    session.tray.update(false);
    let enabled = if remember {
        search::load_hyper().unwrap_or(hyper)
    } else {
        hyper
    };
    if let Err(error) = session.set_hyper(enabled) {
        report_error(&error);
    }
    let mut hints: Option<hints::Hints> = None;
    let mut controls = controls::Controls::new(popup.owner);
    loop {
        let mut msg = MSG::default();
        // A sent hook callback can wake the wait without leaving a queued
        // message. Never block in GetMessage while motion needs frames.
        if controls.clock.active() {
            if controls.clock.wait().map_err(|e| e.to_string())? {
                controls.frame();
            }
            if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
                continue;
            }
            if msg.message == WM_QUIT {
                return Ok(());
            }
        } else {
            match unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } {
                -1 => return Err(io::Error::last_os_error().to_string()),
                0 => return Ok(()),
                _ => {}
            }
        }
        if launcher.process(&msg) {
            if apply_keys(&mut launcher, &mut popup, remember) {
                session.tray.update(keyboard::enabled());
            }
            continue;
        }
        if msg.hwnd == popup.owner {
            if msg.message == keyboard::RECORDED {
                launcher.recorded(msg.wParam as u16, msg.lParam as u8);
                if apply_keys(&mut launcher, &mut popup, remember) {
                    session.tray.update(keyboard::enabled());
                }
                continue;
            }
            if msg.message == hints::MISSED {
                if keyboard::enabled()
                    && hints.is_none()
                    && unsafe { GetForegroundWindow() as usize } == msg.wParam
                {
                    hints::invalidate();
                    controls.missed_hint();
                }
                continue;
            }
            if msg.message == WM_TIMER && msg.wParam != hints::TIMER {
                if msg.wParam != controls::IDLE || hints.is_none() {
                    controls.tick(msg.wParam);
                }
                continue;
            }
            if msg.message == keyboard::CONTROL_EVENT {
                if keyboard::enabled() {
                    controls.event(msg.wParam as u16, msg.lParam);
                }
                continue;
            }
            if msg.message == hints::READY
                || (msg.message == WM_TIMER && msg.wParam == hints::TIMER)
            {
                if let Some(view) = hints.as_mut()
                    && !view.poll(&mut controls.scanner, &mut controls.router)
                {
                    hints = None;
                    keyboard::mode(None);
                }
                continue;
            }
            if msg.message == keyboard::MODE_EVENT {
                let key = msg.wParam as u16;
                if let Some(view) = hints.as_mut() {
                    if !view.handle(key, &mut controls.router) {
                        hints = None;
                        keyboard::mode(None);
                    }
                } else if keyboard::enabled() && key == START_HINTS {
                    controls.hints_requested();
                    hints =
                        hints::Hints::open(popup.owner, &controls.router, &mut controls.scanner);
                    keyboard::mode(hints.is_some().then_some(key));
                }
                continue;
            }
            if msg.message == tray::RESTORE {
                session.tray.update(keyboard::enabled());
                continue;
            }
            if msg.message == keyboard::TOGGLE_HYPER
                || (msg.message == WM_HOTKEY && msg.wParam == STOP as usize)
            {
                controls.reset();
                hints = None;
                controls.scanner = Default::default();
                let enable = msg.message == keyboard::TOGGLE_HYPER && !keyboard::enabled();
                if let Err(error) = session.change_hyper(enable) {
                    report_error(&error);
                }
                continue;
            }
        }
        if msg.hwnd != popup.owner
            || !(msg.message == tray::OPEN
                || (msg.message == WM_HOTKEY && msg.wParam == HOTKEY as usize))
        {
            // SAFETY: this message came from this thread's Win32 queue.
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            continue;
        }
        controls.reset();
        hints = None;
        keyboard::mode(None);
        if msg.message == WM_HOTKEY {
            launcher.toggle();
            continue;
        }
        launcher.hide();
        let active = keyboard::enabled();
        let selected = tray_menu::choose(popup.owner, menu, active);
        if selected == HINTS && active {
            unsafe {
                PostMessageW(popup.owner, keyboard::MODE_EVENT, START_HINTS as usize, 0);
            }
            continue;
        }
        if selected == KEYS {
            launcher.open_settings();
            continue;
        }
        if selected == TOGGLE {
            controls.scanner = Default::default();
            if let Err(error) = session.change_hyper(!active) {
                report_error(&error);
            }
            continue;
        }
        let program = match menu.select(selected) {
            None => continue,
            Some(Command::Quit) => return Ok(()),
            Some(Command::Notepad) => "System32/notepad.exe",
            Some(Command::Calculator) => "System32/calc.exe",
            Some(Command::Explorer) => "explorer.exe",
        };
        let root = std::env::var_os("SystemRoot").ok_or("Missing SystemRoot")?;
        let path = std::path::PathBuf::from(root).join(program);
        if let Err(error) = std::process::Command::new(&path).spawn() {
            report_error(&format!("{}: {error}", path.display()));
        }
    }
}
