use super::{tray_menu, wide};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODT_MENU};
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
        if msg == WM_MEASUREITEM && w == 0 && l != 0 {
            let item = &mut *(l as *mut MEASUREITEMSTRUCT);
            if item.CtlType == ODT_MENU {
                tray_menu::measure(item);
                return 1;
            }
        }
        if msg == WM_DRAWITEM && w == 0 && l != 0 {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType == ODT_MENU {
                tray_menu::draw(item);
                return 1;
            }
        }
        if msg == WM_MENUCHAR {
            return tray_menu::mnemonic(l as HMENU, w & 0xffff);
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
        let tip = wide(&format!(
            "Keyra · Hyper {} · {}",
            if active { "bật" } else { "tắt" },
            crate::bindings::label(crate::bindings::Slot::Toggle)
        ));
        self.0.szTip[..tip.len()].copy_from_slice(&tip);
        // The executable bundles multi-size icons: 1 = app/active, 2 = inactive.
        // Shell copies the selected frame, so release our non-shared handle.
        unsafe {
            let module =
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let resource = if active { 1usize } else { 2usize };
            let icon = LoadImageW(
                module,
                resource as *const u16,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_DEFAULTCOLOR,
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
