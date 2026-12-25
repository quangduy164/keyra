//! Win32 adapter. All window and menu handles stay on the message thread.
mod app_window;
mod automation;
mod controls;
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
    AltSpace,
    CtrlAltSpace,
}

const HOTKEY: i32 = 1;
const STOP: i32 = 2;
const HYPER_HOTKEY: i32 = 3;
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

struct Popup {
    owner: HWND,
    menu: HMENU,
    hyper_hotkey: bool,
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: the popup owns both handles on this thread. Destroying
        // the window also releases any hotkey registered to it.
        unsafe {
            UnregisterHotKey(self.owner, HOTKEY);
            if self.hyper_hotkey {
                UnregisterHotKey(self.owner, HYPER_HOTKEY);
            }
            DestroyMenu(self.menu);
            DestroyWindow(self.owner);
        }
    }
}

impl Popup {
    fn new(shortcut: Shortcut, items: &Menu) -> Result<Self, String> {
        let mods = match shortcut {
            Shortcut::AltSpace => MOD_ALT,
            Shortcut::CtrlAltSpace => MOD_CONTROL | MOD_ALT,
        };
        // SAFETY: STATIC is a predefined class. This hidden top-level window
        // owns the popup; AppendMenuW copies each temporary UTF-16 label.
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
            let menu = CreatePopupMenu();
            if menu.is_null() {
                let error = io::Error::last_os_error();
                DestroyWindow(owner);
                return Err(error.to_string());
            }
            // A conflicting shortcut must not disable the tray toggle.
            let hyper_hotkey = RegisterHotKey(
                owner,
                HYPER_HOTKEY,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_H.into(),
            ) != 0;
            let popup = Self {
                owner,
                menu,
                hyper_hotkey,
            };
            for (index, command) in items.items().iter().enumerate() {
                let id = index + 1;
                let label = if *command == Command::Quit {
                    if (index > 0 && AppendMenuW(menu, MF_SEPARATOR, 0, null()) == 0)
                        || AppendMenuW(menu, MF_STRING, TOGGLE, w!("&Hyper Key")) == 0
                        || AppendMenuW(menu, MF_STRING, HINTS, w!("Hint Mode (&F)\tCaps + F")) == 0
                        || AppendMenuW(
                            menu,
                            MF_STRING,
                            MOUSE,
                            if keyboard::extended() {
                                w!("&Mouse Mode\tCaps + M")
                            } else {
                                w!("&Mouse · Điều khiển chuột\tM")
                            },
                        ) == 0
                        || AppendMenuW(menu, MF_SEPARATOR, 0, null()) == 0
                    {
                        return Err(io::Error::last_os_error().to_string());
                    }
                    wide("Thoát Keyra\tQ")
                } else {
                    wide(&format!("&{id}   {}", command.label()))
                };
                if AppendMenuW(menu, MF_STRING, id, label.as_ptr()) == 0 {
                    return Err(io::Error::last_os_error().to_string());
                }
            }
            if RegisterHotKey(owner, HOTKEY, mods | MOD_NOREPEAT, VK_SPACE.into()) == 0 {
                return Err(format!(
                    "Cannot register shortcut. Check for conflicts or another Keyra instance: {}",
                    io::Error::last_os_error()
                ));
            }
            Ok(popup)
        }
    }

    fn choose(&self, active: bool) -> usize {
        // SAFETY: both handles outlive the modal call. Foreground activation
        // and restoration are best effort under Windows focus restrictions.
        unsafe {
            let state = if active { "Đang bật" } else { "Đang tắt" };
            let shortcut = if self.hyper_hotkey {
                "Ctrl + Alt + H"
            } else {
                "H (trong menu)"
            };
            let label = wide(&format!("&Hyper Key · {state}\t{shortcut}"));
            ModifyMenuW(
                self.menu,
                TOGGLE as u32,
                MF_BYCOMMAND | MF_STRING | if active { MF_CHECKED } else { MF_UNCHECKED },
                TOGGLE,
                label.as_ptr(),
            );
            let previous = GetForegroundWindow();
            EnableMenuItem(
                self.menu,
                MOUSE as u32,
                if active { MF_ENABLED } else { MF_GRAYED },
            );
            EnableMenuItem(
                self.menu,
                HINTS as u32,
                if active { MF_ENABLED } else { MF_GRAYED },
            );
            SetForegroundWindow(self.owner);
            let id = TrackPopupMenu(
                self.menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_CENTERALIGN | TPM_VCENTERALIGN,
                GetSystemMetrics(SM_CXSCREEN) / 2,
                GetSystemMetrics(SM_CYSCREEN) / 2,
                0,
                self.owner,
                null(),
            );
            PostMessageW(self.owner, WM_NULL, 0, 0);
            if !previous.is_null() && GetForegroundWindow() == self.owner {
                SetForegroundWindow(previous);
            }
            id as usize
        }
    }
}

struct Session {
    tray: tray::Tray,
    hook: Option<keyboard::Hook>,
    owner: HWND,
}

impl Session {
    fn set_hyper(&mut self, enabled: bool) -> Result<(), String> {
        if enabled == self.hook.is_some() {
            return Ok(());
        }
        if enabled {
            let hook = keyboard::Hook::install(self.owner)?;
            // SAFETY: the owner outlives this session. On failure the local
            // hook is dropped so Hyper never runs without its off switch.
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
            self.hook = Some(hook);
        } else {
            self.hook = None;
            // SAFETY: shortcut was registered by this session.
            unsafe {
                UnregisterHotKey(self.owner, STOP);
            }
        }
        self.tray.update(enabled);
        Ok(())
    }
}

pub fn run(shortcut: Shortcut, menu: &Menu, hyper: bool, extended: bool) -> Result<(), String> {
    keyboard::configure(extended);
    // SAFETY: set pixel coordinates before creating any HWND on this thread.
    unsafe {
        use windows_sys::Win32::UI::HiDpi::*;
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let popup = Popup::new(shortcut, menu)?;
    let mut launcher = launcher::Launcher::new()?;
    let mut session = Session {
        tray: tray::Tray::new(popup.owner)?,
        hook: None,
        owner: popup.owner,
    };
    session.tray.update(false);
    session.set_hyper(hyper)?;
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
            if msg.message == WM_TIMER && msg.wParam != hints::TIMER {
                controls.tick(msg.wParam);
                continue;
            }
            if msg.message == keyboard::CONTROL_EVENT {
                if session.hook.is_some() && controls.event(msg.wParam as u16, msg.lParam != 0) {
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
                if key == START_MOUSE && session.hook.is_some() {
                    keyboard::mode(controls.mouse().then_some(START_MOUSE));
                } else if let Some(view) = selection.as_mut() {
                    if !view.handle(key) {
                        selection = None;
                        keyboard::mode(None);
                    }
                } else if key == keyboard::START_TEXT && session.hook.is_some() {
                    controls.reset();
                    selection = text::Selection::open(popup.owner);
                    keyboard::mode(selection.is_some().then_some(key));
                } else if let Some(view) = hints.as_mut() {
                    if !view.handle(key, &mut controls.router) {
                        hints = None;
                        keyboard::mode(None);
                    }
                } else if session.hook.is_some() && key == START_HINTS {
                    controls.hints_requested();
                    hints =
                        hints::Hints::open(popup.owner, &controls.router, &mut controls.scanner);
                    keyboard::mode(hints.is_some().then_some(key));
                }
                continue;
            }
            if msg.message == tray::RESTORE {
                session.tray.update(session.hook.is_some());
                continue;
            }
            if msg.message == WM_HOTKEY && matches!(msg.wParam as i32, STOP | HYPER_HOTKEY) {
                controls.reset();
                hints = None;
                selection = None;
                controls.scanner = Default::default();
                let enable = msg.wParam == HYPER_HOTKEY as usize && session.hook.is_none();
                if let Err(error) = session.set_hyper(enable) {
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
        let active = session.hook.is_some();
        let selected = popup.choose(active);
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
            if let Err(error) = session.set_hyper(!active) {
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
