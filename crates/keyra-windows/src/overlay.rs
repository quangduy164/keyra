use super::wide;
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

pub type Badge = (i32, i32, String, bool);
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
                let width = if kind == 2 { 520 } else { 640 } * dpi / 96;
                let height = if kind == 3 {
                    46
                } else if crate::keyboard::extended() {
                    326
                } else {
                    256
                } * dpi
                    / 96;
                region = Region {
                    x: (r.left + r.right - width) / 2,
                    y: if kind == 2 {
                        (r.top + r.bottom - height) / 2
                    } else {
                        info.rcWork.bottom - height - 20
                    },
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

pub fn click(x: i32, y: i32) {
    // SAFETY: coordinates are in physical pixels; check cursor before clicking.
    unsafe {
        let mut p = POINT::default();
        if SetCursorPos(x, y) == 0 || GetCursorPos(&mut p) == 0 || (p.x, p.y) != (x, y) {
            return;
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
        if SendInput(2, clicks.as_ptr(), size) == 1 {
            SendInput(1, &clicks[1], size);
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
    let scale = |v: i32| v * r.width / if mouse { 640 } else { 520 };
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
            w!("Segoe UI"),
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
        let accent = 0x00ffbdc4;
        let (width, height) = if mouse {
            (640, 46)
        } else if crate::keyboard::extended() {
            (520, 326)
        } else {
            (520, 256)
        };
        fill(rect(0, 0, width, height), 0x00221b19);
        fill(rect(0, 0, 4, height), VIOLET);
        if mouse {
            text("MOUSE", rect(16, 0, 66, 46), accent, DT_LEFT);
            text(
                "WASD  Di chuyển    Q / E  Click    Space  Kéo    Shift / Ctrl  Tốc độ    Esc  Thoát",
                rect(82, 0, 553, 46),
                WHITE,
                DT_LEFT,
            );
        } else if !crate::keyboard::extended() {
            text(
                "KEYRA    /    VẪN GIỮ CAPS LOCK VÀ NHẤN PHÍM",
                rect(24, 0, 470, 48),
                accent,
                DT_LEFT,
            );
            for (i, (key, label)) in [
                ("W A S D", "Phím mũi tên ↑  ←  ↓  →"),
                ("↑ / ↓", "Cuộn lên / xuống"),
                ("F", "Hiện nhãn · Vàng: click · Tím: ghim vùng cuộn"),
                ("V", "Chọn văn bản · Enter để sao chép"),
            ]
            .iter()
            .enumerate()
            {
                let y = 48 + i as i32 * 38;
                fill(rect(24, y, 76, 30), 0x00433432);
                text(key, rect(24, y, 76, 30), accent, DT_CENTER);
                text(label, rect(118, y, 360, 30), WHITE, DT_LEFT);
            }
            text(
                "Alt + Space: tìm kiếm   ·   Menu chuột: biểu tượng K",
                rect(24, 206, 472, 42),
                accent,
                DT_LEFT,
            );
        } else {
            text("KEYRA    /    HYPER", rect(24, 0, 200, 56), accent, DT_LEFT);
            text(
                "Giữ Caps Lock + phím",
                rect(220, 0, 276, 56),
                WHITE,
                DT_RIGHT,
            );
            fill(rect(24, 55, 472, 1), 0x00433636);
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
                fill(rect(x, y, 76, 32), 0x00433432);
                text(key, rect(x, y, 76, 32), accent, DT_CENTER);
                text(label, rect(x + 86, y, 148, 32), WHITE, DT_LEFT);
            }
            fill(rect(24, 270, 472, 1), 0x00433636);
            text(
                "Thả Caps Lock để đóng",
                rect(24, 270, 210, 56),
                accent,
                DT_LEFT,
            );
            text(
                "Ctrl + Alt + Backspace   Tắt Hyper",
                rect(234, 270, 262, 56),
                WHITE,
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
            BADGES.with(|items| {
                for (x, y, text, scroll) in items.borrow().iter() {
                    SetTextColor(dc, if *scroll { WHITE } else { 0x00231b19 });
                    SetDCBrushColor(dc, if *scroll { VIOLET } else { 0x006de7ff });
                    let width = if *scroll {
                        46
                    } else if text.len() > 2 {
                        540.min(region.width)
                    } else {
                        30
                    };
                    let mut badge = rect(x + PAD - width / 2, y + PAD - 11, width, 22);
                    FillRect(dc, &badge, brush);
                    FrameRect(dc, &badge, GetStockObject(BLACK_BRUSH));
                    DrawTextW(
                        dc,
                        wide(text).as_ptr(),
                        -1,
                        &mut badge,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
                    );
                }
            });
        }
        EndPaint(hwnd, &ps);
        0
    }
}
