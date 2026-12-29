//! Shortcut editor. GSettings is the single store; the GNOME extension
//! rebinds when the values change.
use super::*;
use keyra_core::keys::{self, Chord, Slot};

fn convert(key: Key) -> Option<keys::Key> {
    Some(match key {
        Key::Up => keys::Key::Up,
        Key::Down => keys::Key::Down,
        Key::Left => keys::Key::Left,
        Key::Right => keys::Key::Right,
        Key::space => keys::Key::Space,
        _ => match key.to_unicode().map(|c| c.to_ascii_uppercase()) {
            Some(c) if c.is_ascii_uppercase() => keys::Key::Letter(c as u8),
            Some(c) if c.is_ascii_digit() => keys::Key::Digit(c as u8),
            Some(_) => return None,
            None => keys::Key::parse(&key.name()?)?,
        },
    })
}

fn modifier(key: Key) -> bool {
    matches!(
        key,
        Key::Shift_L
            | Key::Shift_R
            | Key::Control_L
            | Key::Control_R
            | Key::Alt_L
            | Key::Alt_R
            | Key::Meta_L
            | Key::Meta_R
            | Key::Super_L
            | Key::Super_R
            | Key::Caps_Lock
            | Key::ISO_Level3_Shift
            | Key::ISO_Level5_Shift
    )
}

impl Ui {
    pub(super) fn label(&self, slot: Slot) -> String {
        self.bindings.borrow().label(slot).replace("Win", "Super")
    }

    pub(super) fn show_keys(self: &Rc<Self>, on: bool) {
        if on && self.manage.get() {
            self.switch();
        }
        self.keys.set(on);
        self.recording.set(false);
        self.key_row.set(0);
        if on && let Some(store) = &*self.store.borrow() {
            self.bindings.replace(store.keys());
        }
        self.entry.set_visible(!on);
        self.title.set_visible(on);
        self.keys_button.set_visible(!on);
        self.toggle.set_label(if on {
            "← Quay lại"
        } else {
            "Quản lý tệp"
        });
        self.add
            .set_label(if on { "Mặc định" } else { "+ Thêm tệp" });
        self.add.set_visible(on);
        self.entry.set_text("");
        self.refresh(false);
        if on {
            self.list.grab_focus();
        } else {
            self.entry.grab_focus();
        }
    }

    pub(super) fn draw_keys(&self) {
        for (i, slot) in Slot::ALL.into_iter().enumerate() {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let name = gtk::Label::builder()
                .label(slot.title())
                .xalign(0.)
                .hexpand(true)
                .build();
            let waiting = self.recording.get() && self.key_row.get() == i;
            let cap = gtk::Label::new(Some(&if waiting {
                "Nhấn phím mới…".into()
            } else {
                self.label(slot)
            }));
            cap.add_css_class(if waiting { "waiting" } else { "keycap" });
            line.append(&name);
            line.append(&cap);
            self.list.append(&line);
        }
        self.list
            .select_row(self.list.row_at_index(self.key_row.get() as i32).as_ref());
        if !self.recording.get() {
            self.status.set_text(
                "↑ ↓  Chọn     Enter  Đổi phím     Backspace  Mặc định     Esc  Quay lại",
            );
        }
    }

    pub(super) fn record(self: &Rc<Self>, row: Option<usize>) {
        if let Some(row) = row.filter(|&row| row < Slot::ALL.len()) {
            self.key_row.set(row);
        }
        self.recording.set(true);
        self.refresh(false);
        self.status.set_text("Esc  Hủy     Backspace  Mặc định");
    }

    fn apply(self: &Rc<Self>, next: keys::Bindings) {
        let saved = match &*self.store.borrow() {
            Some(store) => store.set_keys(&next),
            None => Ok(()),
        };
        self.recording.set(false);
        if saved.is_ok() {
            self.bindings.replace(next);
        }
        self.refresh(false);
        self.report(saved);
    }

    /// Restore every shortcut, or only the selected row.
    pub(super) fn reset_keys(self: &Rc<Self>, all: bool) {
        let defaults = keys::Bindings::default();
        let mut next = self.bindings.borrow().clone();
        if all {
            next = defaults;
        } else {
            let slot = Slot::ALL[self.key_row.get()];
            if let Err(reason) = next.set(slot, defaults.get(slot)) {
                self.status.set_text(reason.message());
                return;
            }
        }
        self.apply(next);
    }

    pub(super) fn keys_key(self: &Rc<Self>, key: Key, mods: ModifierType) -> bool {
        let n = Slot::ALL.len();
        if !self.recording.get() {
            match key {
                Key::Escape => self.show_keys(false),
                Key::Up | Key::Down => {
                    let step = if key == Key::Down { 1 } else { n - 1 };
                    self.key_row.set((self.key_row.get() + step) % n);
                    self.refresh(false);
                }
                Key::Return | Key::KP_Enter => self.record(None),
                Key::BackSpace => self.reset_keys(false),
                _ => return false,
            }
            return true;
        }
        match key {
            Key::Escape => {
                self.recording.set(false);
                self.refresh(false);
            }
            Key::BackSpace => self.reset_keys(false),
            Key::Return | Key::KP_Enter | Key::Tab => {}
            // Holding Caps out of habit is fine; only the next key counts.
            _ if modifier(key) => {}
            _ => {
                let Some(found) = convert(key) else {
                    self.status.set_text(
                        "Phím này chưa hỗ trợ. Dùng chữ, số, mũi tên, Space hoặc F1–F12.",
                    );
                    return true;
                };
                let mut bits = 0;
                for (mask, bit) in [
                    (ModifierType::CONTROL_MASK, keys::CTRL),
                    (ModifierType::ALT_MASK, keys::ALT),
                    (ModifierType::SHIFT_MASK, keys::SHIFT),
                    (ModifierType::SUPER_MASK, keys::WIN),
                ] {
                    if mods.contains(mask) {
                        bits |= bit;
                    }
                }
                let mut next = self.bindings.borrow().clone();
                let slot = Slot::ALL[self.key_row.get()];
                match next.set(
                    slot,
                    Chord {
                        mods: bits,
                        key: found,
                    },
                ) {
                    Ok(()) => self.apply(next),
                    // Stay on the row so the next key can correct it.
                    Err(reason) => self.status.set_text(reason.message()),
                }
            }
        }
        true
    }
}
