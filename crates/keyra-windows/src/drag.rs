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

// Native editors can display an arrow rather than the shared I-beam.
// Restrict that fallback to the editable client area, never its scrollbar.
fn text_target(control: HWND, info: &CURSORINFO) -> bool {
    unsafe {
        let mut name = [0u16; 96];
        let n = GetClassNameW(control, name.as_mut_ptr(), name.len() as i32);
        let name = String::from_utf16_lossy(&name[..n.max(0) as usize]).to_ascii_lowercase();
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
        let mut p = info.ptScreenPos;
        let mut r = windows_sys::Win32::Foundation::RECT::default();
        edit && info.hCursor == cursor(IDC_ARROW)
            && IsWindowEnabled(control) != 0
            && windows_sys::Win32::Graphics::Gdi::ScreenToClient(control, &mut p) != 0
            && GetClientRect(control, &mut r) != 0
            && (0..r.right).contains(&p.x)
            && (0..r.bottom).contains(&p.y)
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
    pub fn arm() -> Option<Self> {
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
                || info.flags != CURSOR_SHOWING
            {
                return None;
            }
            let control = WindowFromPoint(info.ptScreenPos);
            if GetAncestor(control, GA_ROOT) != window || !text_target(control, &info) {
                return None;
            }
            Some(Self {
                control,
                armed_at: std::time::Instant::now(),
                origin: info.ptScreenPos,
                window,
                held: false,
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

    pub fn update(&mut self) -> Option<bool> {
        let p = self.position()?;
        if !self.held {
            if unsafe { GetAsyncKeyState(VK_LBUTTON.into()) } < 0 {
                return None;
            }
            if moved(self.origin, p) {
                if unsafe { WindowFromPoint(self.origin) } != self.control {
                    return None;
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

    fn release(&mut self) -> bool {
        if self.held
            && unsafe {
                SendInput(
                    1,
                    &mouse(MOUSEEVENTF_LEFTUP, 0, 0),
                    size_of::<INPUT>() as i32,
                )
            } == 1
        {
            self.held = false;
            keyboard::dragging(false);
            return true;
        }
        false
    }

    pub fn finish(mut self) -> bool {
        let valid = self.held
            && unsafe { GetAsyncKeyState(VK_LBUTTON.into()) } < 0
            && self.position().is_some_and(|p| moved(self.origin, p));
        self.release() && valid && unsafe { GetForegroundWindow() } == self.window
    }
}

impl Drop for Drag {
    fn drop(&mut self) {
        self.release();
    }
}
