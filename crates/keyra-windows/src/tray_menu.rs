//! Compact tray rows, with native popup keyboard handling and dismissal.
use crate::{
    HINTS, KEYS, TOGGLE,
    bindings::{self, Key, Slot},
    keyboard,
    ui::*,
    wide,
};
use keyra_core::{Command, Menu};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::{Controls::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
};

fn anchor(owner: HWND) -> (POINT, usize) {
    unsafe {
        let id = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: owner,
            uID: 1,
            ..Default::default()
        };
        let mut r = RECT::default();
        let mut pt = POINT::default();
        if Shell_NotifyIconGetRect(&id, &mut r) >= 0 && r.right > r.left {
            pt = POINT {
                x: (r.left + r.right) / 2,
                y: r.top,
            };
        } else {
            GetCursorPos(&mut pt);
        }
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut dpi = 96;
        let mut y = 96;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
        pt.y -= 6 * dpi as i32 / 96;
        (pt, dpi.max(96) as usize)
    }
}

pub fn choose(owner: HWND, commands: &Menu, active: bool) -> usize {
    let (pt, dpi) = anchor(owner);
    // Native menu strings are retained for accessibility and keyboard access.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        SetMenuInfo(
            menu,
            &MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND,
                hbrBack: GetStockObject(WHITE_BRUSH),
                ..Default::default()
            },
        );
        let add = |id: usize, name: &str, key: &str, enabled: bool| {
            let mut label = wide(&format!("{name}\t{key}"));
            let item = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_ID | MIIM_FTYPE | MIIM_STRING | MIIM_STATE | MIIM_DATA,
                fType: MFT_OWNERDRAW,
                fState: if enabled { MFS_ENABLED } else { MFS_DISABLED },
                wID: id as u32,
                dwTypeData: label.as_mut_ptr(),
                dwItemData: dpi,
                ..Default::default()
            };
            InsertMenuItemW(menu, u32::MAX, 1, &item);
        };
        for (i, cmd) in commands.items().iter().enumerate() {
            if *cmd == Command::Quit {
                if i > 0 {
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                }
                add(
                    TOGGLE,
                    if active {
                        "Hyper Key · Bật"
                    } else {
                        "Hyper Key · Tắt"
                    },
                    &bindings::label(Slot::Toggle),
                    true,
                );
                add(HINTS, "Hint Mode", &bindings::label(Slot::Hints), active);
                add(KEYS, "Phím tắt", "P", true);
                add(i + 1, "Thoát Keyra", "Q", true);
            } else {
                add(i + 1, cmd.label(), &(i + 1).to_string(), true);
            }
        }
        let previous = GetForegroundWindow();
        SetForegroundWindow(owner);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            owner,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        PostMessageW(owner, WM_NULL, 0, 0);
        if !previous.is_null() && GetForegroundWindow() == owner {
            SetForegroundWindow(previous);
        }
        id as usize
    }
}

pub fn mnemonic(menu: HMENU, key: usize) -> isize {
    if key > 0x7f {
        return 0;
    }
    unsafe {
        let count = GetMenuItemCount(menu);
        let quit = GetMenuItemID(menu, count - 1) as usize;
        // Bound letters win, so the menu always matches the Caps layer.
        let typed = (key as u8).to_ascii_uppercase();
        let keys = bindings::get();
        let bound = |slot| keys.get(slot).key == Key::Letter(typed);
        let id = if bound(Slot::Toggle) {
            TOGGLE
        } else if bound(Slot::Hints) {
            HINTS
        } else {
            match typed {
                b'P' => KEYS,
                b'Q' => quit,
                n @ b'1'..=b'3' if usize::from(n - b'0') < quit => (n - b'0') as usize,
                _ => return 0,
            }
        };
        for pos in 0..count {
            if GetMenuItemID(menu, pos) == id as u32
                && GetMenuState(menu, pos as u32, MF_BYPOSITION) & MF_GRAYED == 0
            {
                return ((MNC_EXECUTE as isize) << 16) | pos as isize;
            }
        }
        0
    }
}

// Unscaled width of the key cap on the right of a row.
fn chip(key: &str) -> i32 {
    match key.chars().count() {
        0 | 1 => 23,
        n => 68.max(26 + 6 * n as i32),
    }
}

pub fn measure(item: &mut MEASUREITEMSTRUCT) {
    let widest = [Slot::Toggle, Slot::Hints]
        .map(|slot| chip(&bindings::label(slot)))
        .into_iter()
        .max()
        .unwrap_or(68);
    item.itemWidth = ((190 + widest) as usize * item.itemData / 96) as u32;
    item.itemHeight = (38 * item.itemData / 96) as u32;
}

pub fn draw(item: &DRAWITEMSTRUCT) {
    let dc = item.hDC;
    let r = item.rcItem;
    let s = |x: i32| (x * item.itemData as i32 + 48) / 96;
    let disabled = item.itemState & (ODS_GRAYED | ODS_DISABLED) != 0;
    let hover = !disabled && item.itemState & ODS_SELECTED != 0;
    let id = item.itemID as usize;
    unsafe {
        let mut buf = [0u16; 128];
        let len = GetMenuStringW(
            item.hwndItem,
            item.itemID,
            buf.as_mut_ptr(),
            128,
            MF_BYCOMMAND,
        );
        let label = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
        let (name, key) = label.split_once('\t').unwrap_or((&label, ""));
        let (title, glyph) = match id {
            TOGGLE => ("Hyper Key", "\u{e765}"),
            HINTS => ("Hint Mode", "\u{e7c9}"),
            KEYS => ("Phím tắt", "\u{e713}"),
            _ if key == "Q" => ("Thoát Keyra", "\u{e8bb}"),
            _ => (name, "\u{e8a7}"),
        };
        let saved = SaveDC(dc);
        FillRect(dc, &r, GetStockObject(WHITE_BRUSH));
        if key == "Q" {
            let line = RECT {
                left: r.left + s(12),
                right: r.right - s(12),
                bottom: r.top + 1,
                ..r
            };
            SetDCBrushColor(dc, LINE);
            FillRect(dc, &line, GetStockObject(DC_BRUSH));
        }
        if hover {
            let row = RECT {
                left: r.left + s(4),
                right: r.right - s(4),
                top: r.top + s(1),
                bottom: r.bottom - s(1),
            };
            rounded(dc, row, s(8), ACTIVE, ACTIVE);
        }
        SetBkMode(dc, TRANSPARENT as i32);
        let muted = if disabled { 0xa59b94 } else { MUTED };
        let fg = if disabled {
            muted
        } else if key == "Q" {
            DANGER
        } else {
            FG
        };
        let icon = symbol(s(16));
        let normal = font(s(14), if hover { 600 } else { 400 });
        let small = font(s(12), 400);
        let text = |value: &str, face: HFONT, color, left, right, align| {
            let mut bounds = RECT { left, right, ..r };
            SelectObject(dc, face);
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                wide(value).as_ptr(),
                -1,
                &mut bounds,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
        };
        text(
            glyph,
            icon,
            if hover {
                ACCENT
            } else if key == "Q" {
                DANGER
            } else {
                muted
            },
            r.left + s(11),
            r.left + s(35),
            DT_CENTER,
        );
        let right = r.right - s(14);
        let left = right - s(chip(key));
        text(title, normal, fg, r.left + s(43), left - s(6), DT_LEFT);
        if id == TOGGLE {
            let on = keyboard::enabled();
            let color = if on { GREEN } else { MUTED };
            let mid = (r.top + r.bottom) / 2;
            let dot = RECT {
                left: r.left + s(126),
                right: r.left + s(132),
                top: mid - s(3),
                bottom: mid + s(3),
            };
            rounded(dc, dot, s(3), color, color);
            text(
                if on { "Bật" } else { "Tắt" },
                small,
                MUTED,
                r.left + s(138),
                left - s(4),
                DT_LEFT,
            );
        }
        let cap = RECT {
            left,
            right,
            top: r.top + s(8),
            bottom: r.bottom - s(8),
        };
        rounded(dc, cap, s(5), if hover { BG } else { KEY }, LINE);
        text(key, small, muted, left, right, DT_CENTER);
        RestoreDC(dc, saved);
        for f in [icon, normal, small] {
            DeleteObject(f);
        }
    }
}
