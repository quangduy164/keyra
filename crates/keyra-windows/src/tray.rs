use super::wide;
use windows_sys::{
    Win32::{
        Foundation::HWND,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CALLBACK: u32 = WM_APP + 1;
// Shell notification defined as a macro in shellapi.h.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
pub const OPEN: u32 = WM_APP + 2;
pub const RESTORE: u32 = WM_APP + 3;

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    created: usize,
) -> isize {
    // SAFETY: forward to the app's outer loop, never nest a popup in a callback.
    unsafe {
        // Quit is always last. Accept Q alongside the standard numeric mnemonic.
        if msg == WM_MENUCHAR && matches!(w & 0xffff, 0x51 | 0x71) {
            let count = GetMenuItemCount(l as HMENU);
            if count > 0 {
                return ((MNC_EXECUTE as isize) << 16) | (count - 1) as isize;
            }
        }
        if msg == CALLBACK {
            if matches!(
                l as u32,
                WM_LBUTTONUP | WM_RBUTTONUP | NIN_SELECT | NIN_KEYSELECT
            ) {
                PostMessageW(hwnd, OPEN, 0, 0);
            }
            return 0;
        }
        if msg != 0 && msg as usize == created {
            PostMessageW(hwnd, RESTORE, 0, 0);
            return 0;
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub struct Tray(NOTIFYICONDATAW);

impl Tray {
    pub fn new(owner: HWND) -> Result<Self, String> {
        // SAFETY: the window belongs to this thread and outlives Tray.
        unsafe {
            let created = RegisterWindowMessageW(w!("TaskbarCreated"));
            if SetWindowSubclass(owner, Some(callback), 1, created as usize) == 0 {
                return Err("Cannot attach tray callback".into());
            }
        }
        Ok(Self(NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: owner,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_TIP | NIF_ICON,
            uCallbackMessage: CALLBACK,
            ..Default::default()
        }))
    }

    pub fn update(&mut self, active: bool) {
        let tip = wide(if active {
            "Keyra • Hyper ON"
        } else {
            "Keyra • Hyper OFF"
        });
        self.0.szTip[..tip.len()].copy_from_slice(&tip);
        // White K on a muted or violet tile. CreateIcon takes bottom-up BGRA.
        let mut pixels = [0u32; 256];
        for y in 0..16i32 {
            for x in 0..16i32 {
                let ink = (3..=12).contains(&y)
                    && ((3..=4).contains(&x)
                        || (5..=12).contains(&x) && (x - 6 - (y - 8).abs()).abs() <= 1);
                pixels[((15 - y) * 16 + x) as usize] = if ink {
                    0xffffffff
                } else if active {
                    0xff7848db
                } else {
                    0xff485365
                };
            }
        }
        // SAFETY: 16 rows of 16 mask bits and 16x16 32-bit pixels. Shell
        // copies the icon before returning. Retry ADD after Explorer restarts.
        unsafe {
            let icon = CreateIcon(
                std::ptr::null_mut(),
                16,
                16,
                1,
                32,
                [0u8; 32].as_ptr(),
                pixels.as_ptr().cast(),
            );
            if icon.is_null() {
                return;
            }
            self.0.hIcon = icon;
            if Shell_NotifyIconW(NIM_MODIFY, &self.0) == 0 {
                Shell_NotifyIconW(NIM_ADD, &self.0);
            }
            DestroyIcon(icon);
            self.0.hIcon = std::ptr::null_mut();
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the owning window is still alive.
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.0);
            RemoveWindowSubclass(self.0.hWnd, Some(callback), 1);
        }
    }
}
