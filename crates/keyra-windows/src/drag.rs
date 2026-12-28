//! Caps + pointer motion. Observe only while Caps is held over text.
use crate::keyboard;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub struct Drag {
    gesture: keyboard::Gesture,
    origin: POINT,
    control: HWND,
    armed_at: std::time::Instant,
    window: HWND,
    held: bool,
    target: Target,
}

enum Target {
    Native,
    Terminal(std::sync::mpsc::Receiver<bool>),
    Hand,
    // Anything else in the foreground window acts as a held left button:
    // cells, files, sliders and window frames.
    Free,
    Selecting(std::sync::mpsc::Sender<POINT>, POINT),
}

fn conflicting_input() -> bool {
    [
        VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_RBUTTON, VK_MBUTTON,
    ]
    .iter()
    .any(|&key| unsafe { GetAsyncKeyState(key.into()) < 0 })
}

// Outside text a stray touch must not pick up a file or a tab.
const FREE_DRAG_PIXELS: u32 = 12;

fn moved(a: POINT, b: POINT, limit: u32) -> bool {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) >= limit
}

fn edit_class(name: &str) -> bool {
    matches!(
        name,
        "edit" | "richedit" | "richedit20a" | "richedit20w" | "richedit50w"
    ) || name.starts_with("windowsforms10.edit.")
}

fn password(control: HWND) -> bool {
    edit_class(&class_name(control))
        && unsafe { GetWindowLongW(control, GWL_STYLE) } & ES_PASSWORD != 0
}

fn class_name(control: HWND) -> String {
    let mut name = [0u16; 96];
    let n = unsafe { GetClassNameW(control, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n.max(0) as usize]).to_ascii_lowercase()
}

fn in_client(control: HWND, mut p: POINT) -> bool {
    let mut r = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        IsWindowEnabled(control) != 0
            && windows_sys::Win32::Graphics::Gdi::ScreenToClient(control, &mut p) != 0
            && GetClientRect(control, &mut r) != 0
            && (0..r.right).contains(&p.x)
            && (0..r.bottom).contains(&p.y)
    }
}

fn text_target(control: HWND, info: &CURSORINFO) -> bool {
    let name = class_name(control);
    // Classic conhost uses an arrow and can hide it while typing.
    if name == "consolewindowclass" {
        return in_client(control, info.ptScreenPos);
    }
    if info.flags != CURSOR_SHOWING {
        return false;
    }
    unsafe {
        let edit = edit_class(&name);
        if edit && GetWindowLongW(control, GWL_STYLE) & ES_PASSWORD != 0 {
            return false;
        }
        let cursor = |id| LoadCursorW(std::ptr::null_mut(), id);
        if info.hCursor == cursor(IDC_IBEAM) {
            return true;
        }
        edit && info.hCursor == cursor(IDC_ARROW) && in_client(control, info.ptScreenPos)
    }
}

fn mouse(dw_flags: u32, dx: i32, dy: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: dw_flags,
                dx,
                dy,
                ..Default::default()
            },
        },
    }
}

// Use the pixel centre on the whole virtual desktop, including negative origins.
fn absolute(p: POINT, buttons: u32) -> INPUT {
    let axis = |v: i32, start, size| unsafe {
        let offset = i64::from(v) - i64::from(GetSystemMetrics(start));
        ((offset * 65536 + 32768) / i64::from(GetSystemMetrics(size).max(1))).clamp(0, 65535) as i32
    };
    mouse(
        MOUSEEVENTF_MOVE
            | MOUSEEVENTF_MOVE_NOCOALESCE
            | MOUSEEVENTF_ABSOLUTE
            | MOUSEEVENTF_VIRTUALDESK
            | buttons,
        axis(p.x, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN),
        axis(p.y, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN),
    )
}

// The threshold delays the press, but must never change its coordinates.
// Let the application choose the nearest caret, just as for a physical drag.
fn drag_inputs(origin: POINT, current: POINT) -> [INPUT; 2] {
    // Bind the press to the Caps-down pixel in one event, then replay
    // the distance covered while waiting for the drag threshold.
    [absolute(origin, MOUSEEVENTF_LEFTDOWN), absolute(current, 0)]
}

impl Drag {
    pub fn arm(scanner: &mut crate::hints::Scanner, id: usize) -> Option<Self> {
        let (window, info, gesture) = keyboard::take_press(id)?;
        unsafe {
            if window.is_null()
                || GetForegroundWindow() != window
                || conflicting_input()
                || GetAsyncKeyState(VK_LBUTTON.into()) < 0
                || info.flags & CURSOR_SUPPRESSED != 0
            {
                return None;
            }
            let control = WindowFromPoint(info.ptScreenPos);
            if GetAncestor(control, GA_ROOT) != window {
                return None;
            }
            let target = if text_target(control, &info) {
                Target::Native
            } else if class_name(window) == "cascadia_hosting_window_class"
                && in_client(window, info.ptScreenPos)
            {
                Target::Terminal(scanner.terminal(info.ptScreenPos))
            } else if info.flags == CURSOR_SHOWING
                && info.hCursor == LoadCursorW(std::ptr::null_mut(), IDC_HAND)
                && in_client(control, info.ptScreenPos)
            {
                Target::Hand
            } else if info.flags == CURSOR_SHOWING && !password(control) {
                Target::Free
            } else {
                return None;
            };
            Some(Self {
                gesture,
                control,
                armed_at: std::time::Instant::now(),
                origin: info.ptScreenPos,
                window,
                held: false,
                target,
            })
        }
    }

    fn position(&self) -> Option<POINT> {
        let mut p = POINT::default();
        unsafe {
            (GetForegroundWindow() == self.window
                && !conflicting_input()
                && GetPhysicalCursorPos(&mut p) != 0)
                .then_some(p)
        }
    }

    // Text and links delay the early hint scan in favour of an emerging swipe.
    pub fn over_text(&self) -> bool {
        !matches!(self.target, Target::Free)
    }

    pub fn over_link(&self) -> bool {
        matches!(self.target, Target::Hand)
    }

    pub fn interval(&self) -> u32 {
        if self.held {
            return 32; // Native movement needs only cancellation checks.
        }
        if matches!(self.target, Target::Selecting(..)) {
            return 16;
        }
        if self.armed_at.elapsed().as_millis() < 160 {
            8
        } else {
            20
        }
    }

    pub fn update(&mut self, scanner: &mut crate::hints::Scanner) -> Option<bool> {
        if !self.gesture.current() {
            return None;
        }
        if keyboard::released() {
            return Some(self.held);
        }
        self.update_at(scanner, self.position()?)
    }

    pub fn finish(&mut self, scanner: &mut crate::hints::Scanner) {
        if !self.gesture.current() {
            return;
        }
        let (Some(end), Some(now)) = (keyboard::release_point(), self.position()) else {
            return;
        };
        if self.held {
            // Avoid moving the pointer if it has not drifted after Caps-up.
            if (end.x, end.y) != (now.x, now.y)
                && unsafe { GetAsyncKeyState(VK_LBUTTON.into()) } < 0
                && unsafe { GetAncestor(WindowFromPoint(end), GA_ROOT) } == self.window
            {
                let events = [
                    absolute(end, 0),
                    mouse(MOUSEEVENTF_LEFTUP, 0, 0),
                    absolute(now, 0),
                ];
                self.held = unsafe { SendInput(3, events.as_ptr(), size_of::<INPUT>() as i32) } < 2;
            }
        } else if matches!(self.target, Target::Selecting(..) | Target::Hand)
            || !moved(end, now, keyra_core::DRAG_PIXELS)
        {
            // A short gesture may end before the first frame. Do not replay
            // a delayed native press if the user has already moved away.
            let _ = self.update_at(scanner, end);
        }
    }

    fn update_at(&mut self, scanner: &mut crate::hints::Scanner, p: POINT) -> Option<bool> {
        if !self.held {
            if unsafe { GetAsyncKeyState(VK_LBUTTON.into()) } < 0 {
                return None;
            }
            if let Target::Selecting(sender, last) = &mut self.target {
                if p.x != last.x || p.y != last.y {
                    sender.send(p).ok()?;
                    *last = p;
                }
                return Some(true);
            }
            if let Target::Terminal(probe) = &self.target {
                match probe.try_recv() {
                    Ok(true) => self.target = Target::Native,
                    Err(std::sync::mpsc::TryRecvError::Empty)
                        if self.armed_at.elapsed().as_millis() < 400 =>
                    {
                        return Some(false);
                    }
                    _ => return None,
                }
            }
            let limit = if matches!(self.target, Target::Free) {
                FREE_DRAG_PIXELS
            } else {
                keyra_core::DRAG_PIXELS
            };
            if moved(self.origin, p, limit) {
                if unsafe { WindowFromPoint(self.origin) } != self.control {
                    return None;
                }
                tracing::debug!(link = matches!(self.target, Target::Hand), "drag started");
                if matches!(self.target, Target::Hand) {
                    let sender =
                        scanner.select_text(self.window, self.origin, self.gesture.clone());
                    sender.send(p).ok()?;
                    self.target = Target::Selecting(sender, p);
                    keyboard::dragging(true);
                    crate::hints::invalidate();
                    return Some(true);
                }
                let inputs = drag_inputs(self.origin, p);
                let sent = unsafe {
                    SendInput(
                        inputs.len() as u32,
                        inputs.as_ptr(),
                        size_of::<INPUT>() as i32,
                    )
                };
                self.held = sent > 0;
                if sent != inputs.len() as u32 {
                    return None;
                }
                keyboard::dragging(true);
                crate::hints::invalidate();
            }
        } else if unsafe { GetAsyncKeyState(VK_LBUTTON.into()) } >= 0 {
            return None;
        }
        Some(self.held)
    }
}

impl Drop for Drag {
    fn drop(&mut self) {
        if matches!(self.target, Target::Selecting(..)) {
            keyboard::dragging(false);
        }
        if self.held {
            let up = mouse(MOUSEEVENTF_LEFTUP, 0, 0);
            unsafe {
                if SendInput(1, &up, size_of::<INPUT>() as i32) == 0 {
                    SendInput(1, &up, size_of::<INPUT>() as i32);
                }
            }
            keyboard::dragging(false);
        }
    }
}

#[cfg(test)]
mod tests;
