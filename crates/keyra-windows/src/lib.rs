//! Win32 adapter. All window and menu handles stay on the message thread.
mod app_window;
mod automation;
mod controls;
mod documents;
mod hints;
mod keyboard;
mod launcher;
mod search;
use keyboard::{START_HINTS, START_MOUSE};
mod overlay;
mod pacing;
mod scroll;
mod text;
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

pub enum Shortcut {
    WinSpace,
    AltSpace,
    CtrlAltSpace,
}

const HOTKEY: i32 = 1;
const STOP: i32 = 2;
const TOGGLE: usize = 100;
const HINTS: usize = 102;
const MOUSE: usize = 103;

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
    launcher_hook: Option<keyboard::Hook>,
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: the popup owns both handles on this thread. Destroying
        // the window also releases any hotkey registered to it.
        unsafe {
            self.launcher_hook = None;
            UnregisterHotKey(self.owner, HOTKEY);
            DestroyWindow(self.owner);
        }
    }
}

impl Popup {
    fn new(shortcut: Shortcut) -> Result<Self, String> {
        let mods = match shortcut {
            Shortcut::WinSpace => MOD_WIN,
            Shortcut::AltSpace => MOD_ALT,
            Shortcut::CtrlAltSpace => MOD_CONTROL | MOD_ALT,
        };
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
            };
            let keys = if mods == MOD_WIN {
                VK_F13..=VK_F24
            } else {
                VK_SPACE..=VK_SPACE
            };
            let Some(key) = keys
                .rev()
                .find(|&vk| RegisterHotKey(owner, HOTKEY, mods | MOD_NOREPEAT, vk.into()) != 0)
            else {
                return Err(format!(
                    "Cannot register shortcut. Check for conflicts or another Keyra instance: {}",
                    io::Error::last_os_error()
                ));
            };
            if mods == MOD_WIN {
                popup.launcher_hook = Some(keyboard::Hook::launcher(key)?);
            }
            Ok(popup)
        }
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

pub fn run(
    shortcut: Shortcut,
    menu: &Menu,
    hyper: bool,
    extended: bool,
    remember: bool,
) -> Result<(), String> {
    let Some(_instance) = Instance::acquire()? else {
        return Ok(());
    };
    keyboard::configure(extended);
    // SAFETY: set pixel coordinates before creating any HWND on this thread.
    unsafe {
        use windows_sys::Win32::UI::HiDpi::*;
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let popup = Popup::new(shortcut)?;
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
    let mut selection: Option<text::Selection> = None;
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
            continue;
        }
        if msg.hwnd == popup.owner {
            if msg.message == hints::MISSED {
                if keyboard::enabled()
                    && hints.is_none()
                    && selection.is_none()
                    && unsafe { GetForegroundWindow() as usize } == msg.wParam
                {
                    hints::invalidate();
                    controls.missed_hint();
                }
                continue;
            }
            if msg.message == WM_TIMER && msg.wParam != hints::TIMER {
                controls.tick(msg.wParam);
                continue;
            }
            if msg.message == keyboard::CONTROL_EVENT {
                if keyboard::enabled() && controls.event(msg.wParam as u16, msg.lParam != 0) {
                    keyboard::mode(None);
                }
                continue;
            }
            if msg.message == hints::READY
                || (msg.message == WM_TIMER && msg.wParam == hints::TIMER)
            {
                if let Some(view) = selection.as_mut()
                    && !view.poll()
                {
                    selection = None;
                    keyboard::mode(None);
                }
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
                if key == START_MOUSE && keyboard::enabled() {
                    keyboard::mode(controls.mouse().then_some(START_MOUSE));
                } else if let Some(view) = selection.as_mut() {
                    if !view.handle(key) {
                        selection = None;
                        keyboard::mode(None);
                    }
                } else if key == keyboard::START_TEXT && keyboard::enabled() {
                    controls.reset();
                    selection = text::Selection::open(popup.owner);
                    keyboard::mode(selection.is_some().then_some(key));
                } else if let Some(view) = hints.as_mut() {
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
                selection = None;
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
        selection = None;
        keyboard::mode(None);
        if msg.message == WM_HOTKEY {
            launcher.toggle();
            continue;
        }
        launcher.hide();
        let active = keyboard::enabled();
        let selected = tray_menu::choose(popup.owner, menu, active);
        if matches!(selected, HINTS | MOUSE) && active {
            let start = match selected {
                MOUSE => START_MOUSE,
                _ => START_HINTS,
            };
            unsafe {
                PostMessageW(popup.owner, keyboard::MODE_EVENT, start as usize, 0);
            }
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
