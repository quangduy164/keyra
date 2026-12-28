use keyra_core::hyper::{Action, Hyper, Key};
use std::{
    cell::{Cell, RefCell},
    io,
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
use windows_sys::Win32::Foundation::{HWND, POINT};

#[derive(Clone, Default)]
pub struct Gesture {
    id: usize,
    latest: Arc<AtomicUsize>,
}
impl Gesture {
    fn advance(&mut self) {
        self.id = self.latest.fetch_add(1, Ordering::Release).wrapping_add(1);
    }
    pub fn current(&self) -> bool {
        self.latest.load(Ordering::Acquire) == self.id
    }
}

use windows_sys::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
    static GESTURE: RefCell<Gesture> = RefCell::default();
    static RELEASE: Cell<Option<(POINT,Instant)>> = const {Cell::new(None)};
    static PRESS: Cell<Option<(HWND, CURSORINFO)>> = const { Cell::new(None) };
    static OFF_CAPS: Cell<bool> = const { Cell::new(false) };
    static STATE: RefCell<Hyper> = RefCell::default();
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
    static SPACE_HELD: Cell<bool> = const { Cell::new(false) };
    static RELAY: Cell<u16> = const { Cell::new(0) };
    static MODE: Cell<Option<u16>> = const { Cell::new(None) };
    static HELD: RefCell<[bool;256]> = const { RefCell::new([false;256]) };
}

pub fn enabled() -> bool {
    ENABLED.get()
}

pub fn set_enabled(value: bool) {
    PRESS.set(None);
    RELEASE.set(None);
    GESTURE.with_borrow_mut(Gesture::advance);
    ENABLED.set(value);
    OFF_CAPS.set(false);
    MODE.set(None);
    STATE.with_borrow_mut(|state| *state = Hyper::default());
    // HELD must survive the switch: repeats and releases still belong to us.
}

pub const TOGGLE_HYPER: u32 = WM_APP + 4;
pub const MODE_EVENT: u32 = WM_APP + 5;
pub const START_HINTS: u16 = 257;
pub const CONTROL_EVENT: u32 = WM_APP + 6;
pub const ARM: u16 = 300;
pub const DISMISS: u16 = 301;

pub fn dragging(value: bool) {
    DRAGGING.set(value);
}

pub fn take_press(id: usize) -> Option<(HWND, CURSORINFO, Gesture)> {
    let session = GESTURE.with_borrow(Clone::clone);
    if session.id != id {
        return None;
    }
    PRESS.take().map(|(w, info)| (w, info, session))
}

pub fn release_point() -> Option<POINT> {
    RELEASE
        .get()
        .and_then(|(p, t)| (t.elapsed().as_millis() < 120).then_some(p))
}
pub fn released() -> bool {
    RELEASE.get().is_some()
}

#[cfg(test)]
pub(crate) fn simulate_caps(down: bool) -> usize {
    control(if down { ARM } else { DISMISS }, true);
    GESTURE.with_borrow(|g| g.id)
}

// Window callbacks can run with the default DPI context. Keep both ends
// in the same physical coordinate space as Drag::update.
fn capture(press: bool) -> Option<(HWND, CURSORINFO)> {
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if previous.is_null() {
            return None;
        }
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        let window = GetForegroundWindow();
        let mut origin = POINT::default();
        let ok =
            GetPhysicalCursorPos(&mut origin) != 0 && (!press || GetCursorInfo(&mut info) != 0);
        info.ptScreenPos = origin;
        SetThreadDpiAwarenessContext(previous);
        ok.then_some((window, info))
    }
}

fn control(key: u16, down: bool) {
    let mut data = down as isize;
    if key == ARM {
        GESTURE.with_borrow_mut(|g| {
            g.advance();
            data = g.id as isize;
        });
        RELEASE.set(None);
        PRESS.set(capture(true));
    } else if key == DISMISS {
        if down && let Some((_, info)) = capture(false) {
            RELEASE.set(Some((info.ptScreenPos, Instant::now())));
        } else {
            // A chord or Esc is cancellation, never a final swipe.
            GESTURE.with_borrow_mut(Gesture::advance);
            PRESS.set(None);
            RELEASE.set(None);
        }
    }
    // SAFETY: queue only the mapped command, never arbitrary text.
    unsafe {
        PostMessageW(OWNER.get(), CONTROL_EVENT, key as usize, data);
    }
}

pub fn mode(current: Option<u16>) {
    let previous = MODE.replace(current);
    // Choosing a hint should not end the physical Caps hold.
    if previous.is_none() && current.is_none() {
        STATE.with(|s| *s.borrow_mut() = Hyper::default());
    }
}

fn post(key: u16) {
    // SAFETY: the owner outlives the hook. Only small integer actions cross the queue.
    unsafe {
        PostMessageW(OWNER.get(), MODE_EVENT, key as usize, 0);
    }
}

pub struct Hook(HHOOK);

impl Hook {
    pub fn launcher(key: u16) -> Result<Self, String> {
        RELAY.set(key);
        SPACE_HELD.set(false);
        Self::attach(Some(win_space))
    }

    pub fn install(owner: HWND) -> Result<Self, String> {
        OWNER.set(owner);
        HELD.with(|s| s.borrow_mut().fill(false));
        set_enabled(false);
        Self::attach(Some(handle))
    }

    fn attach(callback: HOOKPROC) -> Result<Self, String> {
        // SAFETY: callback is in this executable; this thread pumps messages.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                callback,
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        Ok(Self(hook))
    }
}

// Windows reserves Win+Space for switching layouts. Only consume the exact
// chord, including repeats and its matching Space-up even if Win lifts first.
unsafe extern "system" fn win_space(code: i32, w: usize, l: isize) -> isize {
    if code == HC_ACTION as i32 {
        // SAFETY: WH_KEYBOARD_LL supplies a valid event for HC_ACTION.
        let event = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if event.vkCode == VK_SPACE as u32 {
            let down = event.flags & LLKHF_UP == 0;
            if SPACE_HELD.get() {
                SPACE_HELD.set(down);
                return 1;
            }
            let pressed = |key: u16| unsafe { GetAsyncKeyState(key.into()) < 0 };
            if down
                && (pressed(VK_LWIN) || pressed(VK_RWIN))
                && ![VK_CONTROL, VK_MENU, VK_SHIFT, VK_SPACE]
                    .into_iter()
                    .any(pressed)
            {
                SPACE_HELD.set(true);
                // Deliver a real registered hotkey so Windows grants foreground
                // activation and does not open Start when Win is released.
                tap(RELAY.get());
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

impl Drop for Hook {
    fn drop(&mut self) {
        mode(None);
        // SAFETY: this is the unique owner of the registered hook.
        unsafe {
            UnhookWindowsHookEx(self.0);
        }
    }
}

unsafe extern "system" fn handle(code: i32, w: usize, l: isize) -> isize {
    if code == HC_ACTION as i32 {
        // SAFETY: WH_KEYBOARD_LL supplies this structure for HC_ACTION.
        let event = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if event.flags & LLKHF_INJECTED == 0 {
            let vk = event.vkCode as u16;
            let down = event.flags & LLKHF_UP == 0;
            let captured = HELD.with(|s| {
                let mut keys = s.borrow_mut();
                let Some(held) = keys.get_mut(vk as usize) else {
                    return false;
                };
                let was = *held;
                if !down {
                    *held = false;
                }
                was
            });
            if captured {
                if !down && matches!(vk, VK_UP | VK_DOWN) {
                    control(vk, false);
                }
                return 1;
            }
            // H remains a valid label after Caps+F, even while Caps is held.
            if vk == VK_H
                && down
                && MODE.get().is_none()
                && (OFF_CAPS.get() || STATE.with_borrow(Hyper::waiting_for_chord))
            {
                HELD.with_borrow_mut(|keys| {
                    keys[VK_H as usize] = true;
                    keys[VK_CAPITAL as usize] = true;
                });
                if OFF_CAPS.replace(false) && !OWNER.get().is_null() {
                    // The native Caps down has already changed the lock. Release
                    // that press before tapping again to restore its prior state.
                    restore_caps();
                }
                mode(None);
                unsafe {
                    // Exit the tray menu's modal loop before dispatching the toggle.
                    PostMessageW(OWNER.get(), WM_CANCELMODE, 0, 0);
                    PostMessageW(OWNER.get(), TOGGLE_HYPER, 0, 0);
                }
                return 1;
            }
            if !enabled() {
                // Let Windows handle Caps immediately. A different key ends
                // the chord so an H typed later cannot switch modes.
                if vk == VK_CAPITAL {
                    OFF_CAPS.set(down);
                } else if down {
                    OFF_CAPS.set(false);
                }
                return unsafe { CallNextHookEx(null_mut(), code, w, l) };
            }
            if MODE.get().is_some() {
                match vk {
                    VK_CAPITAL => {
                        if !down {
                            STATE.with(|s| s.borrow_mut().event(Key::Caps, false));
                        }
                        return 1;
                    }
                    VK_LCONTROL | VK_RCONTROL | VK_LSHIFT | VK_RSHIFT => {}
                    VK_LWIN | VK_RWIN | VK_LMENU | VK_RMENU => {
                        if down {
                            // Release input immediately so Alt+Tab and the emergency
                            // Ctrl+Alt+Backspace shortcut pass through unchanged.
                            mode(None);
                            post(VK_ESCAPE);
                        }
                    }
                    _ if down && vk < 256 => {
                        HELD.with(|s| s.borrow_mut()[vk as usize] = true);
                        if (VK_A..=VK_Z).contains(&vk) || matches!(vk, VK_BACK | VK_ESCAPE) {
                            post(vk);
                        }
                        return 1;
                    }
                    _ => {}
                }
                return unsafe { CallNextHookEx(null_mut(), code, w, l) };
            }
            let key = binding(vk);
            let action = STATE.with(|s| {
                let mut hyper = s.borrow_mut();
                let waiting = hyper.waiting_for_chord();
                let result = hyper.event(key, down);
                if waiting != hyper.waiting_for_chord() {
                    control(if waiting { DISMISS } else { ARM }, key == Key::Caps);
                }
                if !down && vk == VK_CAPITAL {
                    control(VK_CAPITAL, false);
                }
                result
            });
            match action {
                Action::Shortcut => {
                    HELD.with(|s| s.borrow_mut()[vk as usize] = true);
                    control(vk, true);
                    return 1;
                }
                Action::OpenHints => {
                    HELD.with(|s| s.borrow_mut()[vk as usize] = true);
                    mode(Some(START_HINTS));
                    post(START_HINTS);
                    return 1;
                }
                Action::Pass if down && vk == VK_ESCAPE && DRAGGING.get() => {
                    HELD.with_borrow_mut(|keys| keys[VK_ESCAPE as usize] = true);
                    return 1;
                }
                Action::Pass if down => crate::hints::invalidate(),
                Action::Pass => (),
                Action::Consume => return 1,
            }
        }
    }
    // SAFETY: forward the original callback parameters unchanged.
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

fn binding(vk: u16) -> Key {
    match vk {
        VK_F => Key::HintKey,
        VK_UP | VK_DOWN => Key::Shortcut,
        VK_CAPITAL => Key::Caps,
        _ => Key::Other,
    }
}

#[test]
fn caps_h_toggles_once_across_both_release_orders() {
    let event = |vk: u16, down: bool| {
        let data = KBDLLHOOKSTRUCT {
            vkCode: vk.into(),
            flags: if down { 0 } else { LLKHF_UP },
            ..Default::default()
        };
        unsafe { handle(HC_ACTION as i32, 0, std::ptr::from_ref(&data) as isize) }
    };
    // With no owner HWND, PostMessage targets this test thread's queue.
    let toggle = || unsafe {
        PeekMessageW(
            &mut MSG::default(),
            null_mut(),
            TOGGLE_HYPER,
            TOGGLE_HYPER,
            PM_REMOVE,
        ) != 0
    };
    set_enabled(false);
    assert!(!toggle());
    for first in [VK_H, VK_CAPITAL] {
        assert_eq!(event(VK_CAPITAL, true), isize::from(enabled()));
        assert_eq!(event(VK_H, true), 1);
        assert!(toggle());
        set_enabled(!enabled());
        assert_eq!(event(VK_H, true), 1);
        assert_eq!(event(VK_CAPITAL, true), 1);
        assert_eq!(event(first, false), 1);
        let last = if first == VK_H { VK_CAPITAL } else { VK_H };
        assert_eq!(event(last, false), 1);
        assert!(!toggle());
    }
    assert!(!OFF_CAPS.get());
    assert!(!enabled());
}

#[test]
fn caps_release_escape_and_scroll_dismiss_drag_once() {
    set_enabled(true);
    let stroke = |vk: u16, down| {
        let data = KBDLLHOOKSTRUCT {
            vkCode: vk.into(),
            flags: if down { 0 } else { LLKHF_UP },
            ..Default::default()
        };
        unsafe { handle(HC_ACTION as i32, 0, std::ptr::from_ref(&data) as isize) }
    };
    let events = || {
        let mut msg = MSG::default();
        let mut keys = Vec::new();
        while unsafe {
            PeekMessageW(
                &mut msg,
                null_mut(),
                CONTROL_EVENT,
                CONTROL_EVENT,
                PM_REMOVE,
            )
        } != 0
        {
            keys.push(msg.wParam as u16);
        }
        keys
    };
    events();
    stroke(VK_CAPITAL, true);
    stroke(VK_CAPITAL, true);
    stroke(VK_CAPITAL, false);
    assert_eq!(events(), [ARM, DISMISS, VK_CAPITAL]);
    for key in [VK_UP, VK_DOWN, VK_ESCAPE] {
        stroke(VK_CAPITAL, true);
        dragging(true);
        assert_eq!(stroke(key, true), 1);
        dragging(false);
        stroke(key, false);
        stroke(VK_CAPITAL, false);
        let keys = events();
        assert_eq!(keys[..2], [ARM, DISMISS]);
        assert!(!keys[2..].contains(&DISMISS));
        if key != VK_ESCAPE {
            assert_eq!(keys[2..], [key, key, VK_CAPITAL]);
        }
    }
    set_enabled(false);
}

#[test]
fn hold_caps_through_help_and_hint_selection() {
    set_enabled(true);
    // Exercise the hook directly without injecting any system input.
    let event = |vk: u16, down: bool, time| {
        let data = KBDLLHOOKSTRUCT {
            vkCode: vk.into(),
            time,
            flags: if down { 0 } else { LLKHF_UP },
            ..Default::default()
        };
        unsafe { handle(HC_ACTION as i32, 0, std::ptr::from_ref(&data) as isize) }
    };
    for release_in_hints in [false, true] {
        assert_eq!(event(VK_CAPITAL, true, 0), 1);
        assert_eq!(event(VK_CAPITAL, true, 650), 1);
        assert_eq!(event(VK_F, true, 850), 1);
        assert_eq!(MODE.get(), Some(START_HINTS));
        mode(Some(START_HINTS));
        event(VK_F, false, 880);
        if release_in_hints {
            event(VK_CAPITAL, false, 900);
        }
        event(VK_A, true, 1100);
        mode(None);
        event(VK_A, false, 1150);
        let next = STATE.with(|s| s.borrow_mut().event(binding(VK_DOWN), true));
        assert_eq!(
            next,
            if release_in_hints {
                Action::Pass
            } else {
                Action::Shortcut
            }
        );
        event(VK_CAPITAL, false, 1300);
    }
}

#[test]
fn compact_layout_passes_unbound_letters_and_keeps_hint_selection() {
    let mut h = Hyper::default();
    for vk in [VK_UP, VK_DOWN] {
        assert_eq!(h.event(binding(vk), true), Action::Pass);
        assert_eq!(h.event(binding(vk), false), Action::Pass);
    }
    h.event(Key::Caps, true);
    for vk in [VK_UP, VK_DOWN] {
        assert_eq!(h.event(binding(vk), true), Action::Shortcut);
    }
    for vk in VK_A..=VK_Z {
        if vk != VK_F {
            assert_eq!(h.event(binding(vk), true), Action::Pass);
            assert_eq!(h.event(binding(vk), false), Action::Pass);
        }
    }
    assert_eq!(h.event(binding(VK_F), true), Action::OpenHints);
}

fn restore_caps() {
    let release = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_CAPITAL,
                dwFlags: KEYEVENTF_KEYUP,
                ..Default::default()
            },
        },
    };
    // Synthesized strokes are ignored by handle().
    if unsafe { SendInput(1, &release, size_of::<INPUT>() as i32) } == 1 {
        tap(VK_CAPITAL);
    }
}

fn tap(key: u16) -> isize {
    let stroke = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags
                    | if matches!(key, VK_ESCAPE | VK_CAPITAL) {
                        0
                    } else {
                        KEYEVENTF_EXTENDEDKEY
                    },
                ..Default::default()
            },
        },
    };
    let pair = [stroke(0), stroke(KEYEVENTF_KEYUP)];
    // SAFETY: both INPUT records contain valid keyboard events. Pairing avoids
    // holding synthetic arrows across a focus change or hook removal.
    unsafe {
        let size = size_of::<INPUT>() as i32;
        if SendInput(2, pair.as_ptr(), size) == 1 {
            SendInput(1, &pair[1], size);
        }
    }
    1
}

#[test]
fn released_swipe_survives_until_next_press_but_chord_cancels_it() {
    simulate_caps(true);
    let first = GESTURE.with_borrow(Clone::clone);
    simulate_caps(false);
    if released() {
        assert!(first.current());
    }
    simulate_caps(true);
    assert!(!first.current());
    let second = GESTURE.with_borrow(Clone::clone);
    control(DISMISS, false);
    assert!(!second.current());
    assert!(release_point().is_none());
}
