//! Current shortcuts on the message thread, and their Win32 key codes.
use crate::keyboard;
pub use keyra_core::keys::{Bindings, Chord, Key, Slot};
use std::cell::RefCell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

thread_local! {
    static CURRENT: RefCell<Bindings> = RefCell::default();
    static DEFAULTS: RefCell<Bindings> = RefCell::default();
}

pub fn vk(key: Key) -> u16 {
    match key {
        Key::Letter(c) | Key::Digit(c) => c.into(),
        Key::F(n) => VK_F1 + u16::from(n) - 1,
        Key::Up => VK_UP,
        Key::Down => VK_DOWN,
        Key::Left => VK_LEFT,
        Key::Right => VK_RIGHT,
        Key::Space => VK_SPACE,
    }
}

pub fn key(vk: u16) -> Option<Key> {
    Some(match vk {
        VK_A..=VK_Z | VK_0..=VK_9 => {
            let c = vk as u8;
            if c.is_ascii_digit() {
                Key::Digit(c)
            } else {
                Key::Letter(c)
            }
        }
        VK_F1..=VK_F12 => Key::F((vk - VK_F1 + 1) as u8),
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_SPACE => Key::Space,
        _ => return None,
    })
}

pub fn get() -> Bindings {
    CURRENT.with_borrow(Clone::clone)
}

pub fn defaults() -> Bindings {
    DEFAULTS.with_borrow(Clone::clone)
}

pub fn label(slot: Slot) -> String {
    CURRENT.with_borrow(|keys| keys.label(slot))
}

/// The hook reads plain key codes; it never parses or allocates.
pub fn store(next: Bindings) {
    keyboard::set_keys(
        [Slot::Hints, Slot::Toggle, Slot::ScrollUp, Slot::ScrollDown]
            .map(|slot| vk(next.get(slot).key)),
    );
    CURRENT.set(next);
}

pub fn init(defaults: Bindings, current: Bindings) {
    DEFAULTS.set(defaults);
    store(current);
}

#[test]
fn every_supported_key_maps_back() {
    for code in 0..=255 {
        if let Some(found) = key(code) {
            assert_eq!(vk(found), code);
            assert_eq!(Key::parse(&found.to_string()), Some(found));
        }
    }
    assert_eq!(key(VK_ESCAPE), None);
    assert_eq!(key(VK_RETURN), None);
    assert_eq!(key(VK_BACK), None);
}
