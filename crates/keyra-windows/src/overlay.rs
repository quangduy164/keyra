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

    pub fn panel(mouse: bool) -> Option<Self> {
        Self::create(if mouse { 3 } else { 2 })
    }

    pub fn screen(&self) -> Region {
        self.region
    }

    pub fn display(&self, badges: Vec<Badge>) {
        BADGES.with(|items| *items.borrow_mut() = badges);
        self.refresh();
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
            if matches!(kind, 2 | 3) {
                let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(GetForegroundWindow())
                    .max(96) as i32;
                let base = if kind == 3 {
                    640
                } else if crate::keyboard::extended() {
                    520
                } else {
                    512
                };
                let width = (base * dpi / 96).min(info.rcWork.right - info.rcWork.left - 16);
                let height = if kind == 3 {
                    46
                } else if crate::keyboard::extended() {
                    326
                } else {
                    138
                } * width
                    / base;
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
                match kind {
                    1 => w!("Keyra Hints"),
                    2 => w!("Keyra Shortcuts"),
                    _ => w!("Keyra Mouse"),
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
        if SetCursorPos(x, y) == 0 || GetCursorPos(&mut p) == 0 || (p.x, p.y) != (x, y) {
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

fn panel_paint(dc: HDC, r: Region, mouse: bool) {
    let scale = |v: i32| {
        v * r.width
            / if mouse {
                640
            } else if crate::keyboard::extended() {
                520
            } else {
                512
            }
    };
    let rect = |x, y, w, h| RECT {
        left: r.x + scale(x),
        top: r.y + scale(y),
        right: r.x + scale(x + w),
        bottom: r.y + scale(y + h),
    };
    // SAFETY: caller owns the paint DC. Restore its previous font before
    // freeing ours; all brushes are stock objects.
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        let fill = |bounds: RECT, color| {
            SetDCBrushColor(dc, color);
            FillRect(dc, &bounds, brush);
        };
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
        let accent = ACCENT;
        let (width, height) = if mouse {
            (640, 46)
        } else if crate::keyboard::extended() {
            (520, 326)
        } else {
            (512, 138)
        };
        rounded(dc, rect(0, 0, width, height), scale(16), BG, BORDER);
        if mouse {
            text("MOUSE", rect(16, 0, 66, 46), accent, DT_LEFT);
            text(
                "WASD  Di chuyển    Q / E  Click    Space  Kéo    Shift / Ctrl  Tốc độ    Esc  Thoát",
                rect(82, 0, 553, 46),
                FG,
                DT_LEFT,
            );
        } else if !crate::keyboard::extended() {
            text("Giữ Caps và nhấn", rect(22, 10, 230, 32), FG, DT_LEFT);
            text(
                "Caps + H   Bật/tắt Hyper",
                rect(259, 10, 231, 32),
                MUTED,
                DT_RIGHT,
            );
            for (i, (key, label)) in [
                ("W A S D", "Phím mũi tên"),
                ("↑  ↓", "Cuộn"),
                ("F", "Chọn theo nhãn"),
                ("V", "Chọn và sao chép"),
            ]
            .iter()
            .enumerate()
            {
                let x = 22 + (i as i32 % 2) * 237;
                let y = 54 + (i as i32 / 2) * 35;
                let bounds = rect(x, y, 66, 24);
                rounded(dc, bounds, scale(5), KEY, BORDER);
                text(key, bounds, ACCENT, DT_CENTER);
                text(label, rect(x + 78, y, 150, 24), FG, DT_LEFT);
            }
        } else {
            text("KEYRA    /    HYPER", rect(24, 0, 200, 56), accent, DT_LEFT);
            text("Giữ Caps Lock + phím", rect(220, 0, 276, 56), FG, DT_RIGHT);
            fill(rect(24, 55, 472, 1), LINE);
            for (i, (key, label)) in [
                ("WASD", "Phím mũi tên"),
                ("↑ / ↓", "Cuộn lên / xuống"),
                ("Shift ↑/↓", "Cuộn nhanh"),
                ("R / T", "Đầu / cuối trang"),
                ("Z / X", "Lùi / tiến trang"),
                ("F", "Chọn theo nhãn"),
                ("M", "Điều khiển chuột"),
                ("V", "Chọn văn bản"),
            ]
            .iter()
            .enumerate()
            {
                let x = 24 + (i as i32 / 4) * 244;
                let y = 72 + (i as i32 % 4) * 49;
                fill(rect(x, y, 76, 32), KEY);
                text(key, rect(x, y, 76, 32), accent, DT_CENTER);
                text(label, rect(x + 86, y, 148, 32), FG, DT_LEFT);
            }
            fill(rect(24, 270, 472, 1), LINE);
            text(
                "Thả Caps Lock để đóng",
                rect(24, 270, 210, 56),
                accent,
                DT_LEFT,
            );
            text(
                "Caps + H   Bật/tắt Hyper",
                rect(234, 270, 262, 56),
                FG,
                DT_RIGHT,
            );
        }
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
        if matches!(kind, 2 | 3) {
            panel_paint(dc, region, kind == 3);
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
