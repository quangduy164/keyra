//! Shortcut editor. The keyboard hook records the chord; this file only
//! validates it and asks the message loop to apply the new set.
use super::*;
use crate::{
    bindings::{self, Bindings, Chord, Slot},
    keyboard,
};
use keyra_core::keys::Reject;

pub(super) const KEYS_TARGET: &str = "keyra:keys";
pub(super) const KEY_ROWS: usize = Slot::ALL.len();

// Reachable by typing, like any application.
pub(super) fn entry() -> Item {
    search::Entry::indexed("Phím tắt Keyra".into(), KEYS_TARGET.into(), true, None)
}

fn refusal(reason: Reject) -> &'static str {
    match reason {
        Reject::Modifier => "Phím mở tìm kiếm cần kèm Ctrl, Alt hoặc Win.",
        Reject::Plain => "Sau Caps chỉ dùng một phím, không kèm Ctrl, Alt, Shift hoặc Win.",
        Reject::Reserved => "Tổ hợp này dành cho Windows.",
        Reject::Taken(Slot::Hints) => "Phím này đã dùng cho Chọn theo nhãn.",
        Reject::Taken(Slot::Toggle) => "Phím này đã dùng cho Bật / tắt Hyper.",
        Reject::Taken(Slot::ScrollUp) => "Phím này đã dùng cho Cuộn lên.",
        Reject::Taken(Slot::ScrollDown) => "Phím này đã dùng cho Cuộn xuống.",
        Reject::Taken(Slot::Launcher) => "Phím này đã dùng cho Mở tìm kiếm.",
    }
}

impl Launcher {
    pub fn open_settings(&mut self) {
        if !self.visible() {
            self.toggle();
        }
        if self.visible() {
            self.settings(true);
        }
    }

    pub(super) fn settings(&self, on: bool) {
        keyboard::record(false);
        MODEL.with_borrow_mut(|m| {
            m.settings = on;
            m.key_row = 0;
            m.recording = false;
            m.files_only = false;
        });
        unsafe {
            SetWindowTextW(self.edit, w!(""));
            SetFocus(self.edit);
        }
        self.query(String::new());
    }

    pub(super) fn settings_step(&self, down: bool) {
        MODEL.with_borrow_mut(|m| {
            m.key_row = (m.key_row + if down { 1 } else { KEY_ROWS - 1 }) % KEY_ROWS;
        });
        self.redraw();
    }

    /// Wait for the next chord on the selected row, or on `row` when given.
    pub(super) fn record(&self, row: Option<usize>) {
        MODEL.with_borrow_mut(|m| {
            if let Some(row) = row.filter(|&row| row < KEY_ROWS) {
                m.key_row = row;
            }
            m.recording = true;
            m.error = None;
        });
        keyboard::record(true);
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }

    /// Restore every shortcut, or only the selected row.
    pub(super) fn reset_keys(&self, all: bool) {
        let defaults = bindings::defaults();
        let mut next = bindings::get();
        if all {
            next = defaults;
        } else {
            let slot = Slot::ALL[MODEL.with_borrow(|m| m.key_row)];
            if let Err(reason) = next.set(slot, defaults.get(slot)) {
                self.error(refusal(reason));
                return;
            }
        }
        self.key_change.replace(Some(next));
    }

    pub fn recorded(&mut self, vk: u16, mods: u8) {
        let Some(slot) =
            MODEL.with_borrow(|m| (m.settings && m.recording).then(|| Slot::ALL[m.key_row]))
        else {
            return;
        };
        // Stay on the row after a refusal so the next key can correct it.
        let again = |message| {
            keyboard::record(true);
            self.error(message);
        };
        match vk {
            VK_ESCAPE => {
                MODEL.with_borrow_mut(|m| m.recording = false);
                self.redraw();
            }
            // A held Enter repeats after it started the recording.
            VK_RETURN | VK_TAB => keyboard::record(true),
            VK_BACK => {
                MODEL.with_borrow_mut(|m| m.recording = false);
                self.reset_keys(false);
                unsafe {
                    InvalidateRect(self.hwnd, null(), 0);
                }
            }
            _ => {
                let Some(key) = bindings::key(vk) else {
                    again("Phím này chưa hỗ trợ. Dùng chữ, số, mũi tên, Space hoặc F1–F12.");
                    return;
                };
                let mut next = bindings::get();
                match next.set(slot, Chord { mods, key }) {
                    Ok(()) => {
                        self.key_change.replace(Some(next));
                    }
                    Err(reason) => again(refusal(reason)),
                }
            }
        }
    }

    pub fn take_keys(&mut self) -> Option<Bindings> {
        self.key_change.take()
    }

    pub fn keys_applied(&mut self, problem: Option<&'static str>) {
        MODEL.with_borrow_mut(|m| m.recording = false);
        match problem {
            Some(message) => self.error(message),
            None => self.redraw(),
        }
    }
}
