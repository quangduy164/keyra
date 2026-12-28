use super::{ui::*, wide};
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const PAD: i32 = 12;
const CLEAR: u32 = 0x00010101;
const VIOLET: u32 = 0x00e84377;
const WHITE: u32 = 0xffffff;

#[derive(PartialEq, Eq, Hash)]
pub enum BadgeKind {
    Click,
    Scroll,
    Pinned,
    Message,
}
pub type Badge = (i32, i32, String, BadgeKind);
thread_local! {
    static BADGES: std::cell::RefCell<Vec<Badge>> = const {std::cell::RefCell::new(Vec::new())};
}

pub struct Overlay {
    hwnd: HWND,
    region: Region,
}

impl Overlay {
    pub fn hints() -> Option<Self> {
        Self::create(1)
    }

    pub fn panel() -> Option<Self> {
        Self::create(2)
    }

    pub fn screen(&self) -> Region {
        self.region
    }

    pub fn display(&self, badges: Vec<Badge>) {
        // WM_PAINT clips clearing and drawing to the union of changed badges.
        // A newly created window still needs a full paint.
        let partial = unsafe { IsWindowVisible(self.hwnd) != 0 }
            && BADGES.with(|items| {
                let old = items.borrow();
                if old
                    .iter()
                    .chain(&badges)
                    .any(|b| matches!(b.3, BadgeKind::Message))
                {
                    return false;
                }
                let before: std::collections::HashSet<_> = old.iter().collect();
                let after: std::collections::HashSet<_> = badges.iter().collect();
                for (x, y, _, _) in before.symmetric_difference(&after).copied() {
                    let rect = RECT {
                        left: x + PAD - 25,
                        top: y + PAD - 13,
                        right: x + PAD + 25,
                        bottom: y + PAD + 13,
                    };
                    unsafe {
                        InvalidateRect(self.hwnd, &rect, 0);
                    }
                }
                true
            });
        BADGES.with(|items| *items.borrow_mut() = badges);
        if partial {
            unsafe {
                UpdateWindow(self.hwnd);
            }
        } else {
            self.refresh();
        }
    }

    pub fn hide(&self) {
        unsafe {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn monitor() -> Option<MONITORINFO> {
        unsafe {
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info)
        }
    }

    // The foreground window can be absent, e.g. right after the tray menu
    // closes. The monitor always exists, and it is where we draw.
    pub fn dpi() -> i32 {
        use windows_sys::Win32::UI::HiDpi::*;
        unsafe {
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let (mut x, mut y) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            x.max(96) as i32
        }
    }

    fn create(kind: usize) -> Option<Self> {
        // SAFETY: all handles stay on this message thread. No activation or
        // hit testing: the underlying app keeps focus throughout selection.
        unsafe {
            let info = Self::monitor()?;
            let r = info.rcMonitor;
            let mut region = Region {
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            };
            if kind == 2 {
                let dpi = Self::dpi();
                let (base, panel_height) = panel_size();
                let width = (base * dpi / 96).min(info.rcWork.right - info.rcWork.left - 16);
                let height = panel_height * width / base;
                region = Region {
                    x: (info.rcWork.left + info.rcWork.right - width) / 2,
                    y: info.rcWork.bottom - height - 20,
                    width,
                    height,
                };
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                w!("STATIC"),
                if kind == 1 {
                    w!("Keyra Hints")
                } else {
                    w!("Keyra Shortcuts")
                },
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
            if hwnd.is_null() {
                return None;
            }
            let overlay = Self { hwnd, region };
            if SetWindowSubclass(hwnd, Some(paint), 1, kind) == 0
                || SetLayeredWindowAttributes(hwnd, CLEAR, 245, LWA_COLORKEY | LWA_ALPHA) == 0
                || (kind != 1 && !overlay.refresh())
            {
                return None;
            }
            Some(overlay)
        }
    }

    fn refresh(&self) -> bool {
        let r = self.region;
        // SAFETY: window is valid for the lifetime of this overlay.
        unsafe {
            if SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                r.x - PAD,
                r.y - PAD,
                r.width + 2 * PAD,
                r.height + 2 * PAD,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) == 0
            {
                return false;
            }
            InvalidateRect(self.hwnd, null(), 0);
            UpdateWindow(self.hwnd);
        }
        true
    }
}

pub fn click(x: i32, y: i32) -> bool {
    // SAFETY: coordinates are in physical pixels; check cursor before clicking.
    unsafe {
        let mut p = POINT::default();
        if GetCursorPos(&mut p) == 0 || (p.x, p.y) != (x, y) {
            return false;
        }
        let clicks = [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP].map(|flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
        let size = size_of::<INPUT>() as i32;
        match SendInput(2, clicks.as_ptr(), size) {
            2 => true,
            1 => SendInput(1, &clicks[1], size) == 1,
            _ => false,
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: no other owner of this thread-local window.
        unsafe {
            DestroyWindow(self.hwnd);
            BADGES.with(|items| items.borrow_mut().clear());
        }
    }
}

fn panel_size() -> (i32, i32) {
    (448, 122)
}

fn panel_paint(dc: HDC, r: Region) {
    let (width, height) = panel_size();
    let scale = |v: i32| v * r.width / width;
    let rect = |x, y, w, h| RECT {
        left: r.x + scale(x),
        top: r.y + scale(y),
        right: r.x + scale(x + w),
        bottom: r.y + scale(y + h),
    };
    // SAFETY: caller owns the paint DC. Restore its previous font before
    // freeing ours; all brushes are stock objects.
    unsafe {
        let font = CreateFontW(
            -scale(15),
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            w!("Inter"),
        );
        let old = SelectObject(dc, font);
        let text = |s: &str, mut bounds: RECT, color, align| {
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                wide(s).as_ptr(),
                -1,
                &mut bounds,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | align,
            );
        };
        rounded(dc, rect(0, 0, width, height), scale(16), BG, BORDER);
        text("Giữ Caps", rect(20, 8, 150, 30), FG, DT_LEFT);
        let keys = crate::bindings::get();
        let cap = |slot| keys.get(slot).key.symbol();
        use crate::bindings::Slot;
        text(
            &format!("{}   Bật/tắt Hyper", keys.label(Slot::Toggle)),
            rect(186, 8, 242, 30),
            MUTED,
            DT_RIGHT,
        );
        for (x, key, label) in [
            (20, cap(Slot::Hints), "Chọn theo nhãn"),
            (
                240,
                format!("{}  {}", cap(Slot::ScrollUp), cap(Slot::ScrollDown)),
                "Cuộn trang",
            ),
        ] {
            // Longer names such as Space widen the key cap, not the row.
            let w = 48.max(16 + 9 * key.chars().count() as i32);
            let bounds = rect(x, 45, w, 24);
            rounded(dc, bounds, scale(5), KEY, BORDER);
            text(&key, bounds, ACCENT, DT_CENTER);
            text(label, rect(x + w + 10, 45, 190 - w, 24), FG, DT_LEFT);
        }
        text(
            "Vuốt để bôi đen hoặc kéo như giữ chuột trái",
            rect(20, 78, 408, 32),
            MUTED,
            DT_LEFT,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
}

unsafe extern "system" fn paint(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    kind: usize,
) -> isize {
    // SAFETY: draw only inside the BeginPaint/EndPaint pair. All brushes
    // below are stock objects; DC_BRUSH changes color without allocation.
    unsafe {
        if msg == WM_ERASEBKGND {
            return 1;
        }
        if msg != WM_PAINT {
            return DefSubclassProc(hwnd, msg, w, l);
        }
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let brush = GetStockObject(DC_BRUSH);
        let mut bounds = RECT::default();
        GetClientRect(hwnd, &mut bounds);
        SetDCBrushColor(dc, CLEAR);
        FillRect(dc, &bounds, brush);
        let region = Region {
            x: PAD,
            y: PAD,
            width: bounds.right - 2 * PAD,
            height: bounds.bottom - 2 * PAD,
        };
        let rect = |x, y, width, height| RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        };
        SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
        SetBkMode(dc, TRANSPARENT as i32);
        if kind == 2 {
            panel_paint(dc, region);
            EndPaint(hwnd, &ps);
            return 0;
        }
        if kind == 1 {
            let f = CreateFontW(
                -14,
                0,
                0,
                0,
                700,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                w!("Inter SemiBold"),
            );
            let old = SelectObject(dc, f);
            BADGES.with(|items| {
                for (x, y, text, kind) in items.borrow().iter() {
                    let label = wide(text);
                    let (width, bg, fg) = match kind {
                        BadgeKind::Click => (30, 0x86e6ff, FG),
                        BadgeKind::Scroll => (46, VIOLET, WHITE),
                        BadgeKind::Pinned => (46, MINT, FG),
                        BadgeKind::Message => {
                            let mut size = windows_sys::Win32::Foundation::SIZE::default();
                            GetTextExtentPoint32W(
                                dc,
                                label.as_ptr(),
                                label.len() as i32 - 1,
                                &mut size,
                            );
                            ((size.cx + 30).min(region.width), BG, FG)
                        }
                    };
                    let mut badge = rect(x + PAD - width / 2, y + PAD - 11, width, 22);
                    rounded(
                        dc,
                        badge,
                        5,
                        bg,
                        if matches!(kind, BadgeKind::Message) {
                            BORDER
                        } else {
                            FG
                        },
                    );
                    SetTextColor(dc, fg);
                    DrawTextW(
                        dc,
                        label.as_ptr(),
                        -1,
                        &mut badge,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                }
            });
            SelectObject(dc, old);
            DeleteObject(f);
        }
        EndPaint(hwnd, &ps);
        0
    }
}
