//! Caps + pointer motion. Observe only while Caps is held over text.
use crate::keyboard;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub struct Drag {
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
    Selecting(std::sync::mpsc::Sender<POINT>, POINT),
}

fn conflicting_input() -> bool {
    [
        VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_RBUTTON, VK_MBUTTON,
    ]
    .iter()
    .any(|&key| unsafe { GetAsyncKeyState(key.into()) < 0 })
}

fn moved(a: POINT, b: POINT) -> bool {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) >= keyra_core::DRAG_PIXELS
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
        let edit = matches!(
            name.as_str(),
            "edit" | "richedit" | "richedit20a" | "richedit20w" | "richedit50w"
        ) || name.starts_with("windowsforms10.edit.");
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
fn absolute(p: POINT) -> INPUT {
    let axis = |v: i32, start, size| unsafe {
        let offset = i64::from(v) - i64::from(GetSystemMetrics(start));
        ((offset * 65536 + 32768) / i64::from(GetSystemMetrics(size).max(1))).clamp(0, 65535) as i32
    };
    mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        axis(p.x, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN),
        axis(p.y, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN),
    )
}

impl Drag {
    pub fn arm(scanner: &mut crate::hints::Scanner) -> Option<Self> {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let window = GetForegroundWindow();
            if window.is_null()
                || conflicting_input()
                || GetAsyncKeyState(VK_LBUTTON.into()) < 0
                || GetCursorInfo(&mut info) == 0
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
            } else {
                return None;
            };
            Some(Self {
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
                && GetCursorPos(&mut p) != 0)
                .then_some(p)
        }
    }

    pub fn interval(&self) -> u32 {
        if self.armed_at.elapsed().as_millis() < 160 {
            8
        } else {
            20
        }
    }

    pub fn update(&mut self, scanner: &mut crate::hints::Scanner) -> Option<bool> {
        let p = self.position()?;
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
            if moved(self.origin, p) {
                if unsafe { WindowFromPoint(self.origin) } != self.control {
                    return None;
                }
                if matches!(self.target, Target::Hand) {
                    let sender = scanner.select_text(self.window, self.origin);
                    sender.send(p).ok()?;
                    self.target = Target::Selecting(sender, p);
                    keyboard::dragging(true);
                    crate::hints::invalidate();
                    return Some(true);
                }
                // Replay the initial movement so the first characters aren't lost.
                let inputs = [
                    absolute(self.origin),
                    mouse(MOUSEEVENTF_LEFTDOWN, 0, 0),
                    absolute(p),
                ];
                let sent = unsafe { SendInput(3, inputs.as_ptr(), size_of::<INPUT>() as i32) };
                self.held = sent >= 2;
                if sent != 3 {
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
        if let Target::Selecting(sender, last) = &self.target {
            if let Some(p) = self.position()
                && (p.x != last.x || p.y != last.y)
            {
                let _ = sender.send(p);
            }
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

#[test]
#[ignore = "set KEYRA_CONSOLE_HWND to a classic PowerShell console"]
fn console_drag_is_limited_to_client_area() {
    use windows_sys::Win32::UI::HiDpi::*;
    let hwnd = std::env::var("KEYRA_CONSOLE_HWND")
        .unwrap()
        .parse::<usize>()
        .unwrap() as HWND;
    let mut origin = POINT::default();
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        assert_ne!(
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin),
            0
        );
        assert_ne!(GetClientRect(hwnd, &mut rect), 0);
        let mut info = CURSORINFO {
            flags: CURSOR_SHOWING,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            ptScreenPos: POINT {
                x: origin.x + 10,
                y: origin.y + 10,
            },
            ..Default::default()
        };
        assert!(text_target(hwnd, &info));
        info.flags = 0;
        assert!(text_target(hwnd, &info));
        info.flags = CURSOR_SHOWING;
        info.ptScreenPos.y = origin.y - 1;
        assert!(!text_target(hwnd, &info));
        info.ptScreenPos.y = origin.y + 10;
        info.ptScreenPos.x = origin.x + rect.right;
        assert!(!text_target(hwnd, &info));
    }
}
