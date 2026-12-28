use crate::{
    drag::Drag,
    keyboard::{ARM, DISMISS},
    overlay::Overlay,
    pacing::FrameClock,
};
use std::time::Instant;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const IDLE: usize = 84;
const PREFETCH: usize = 82;
const NOTICE: usize = 83;
pub const HELP: usize = 81;

struct Scroll {
    key: u16,
    start: Instant,
    previous: f64,
    remainder: f64,
}

impl Scroll {
    fn tick(&mut self, router: &mut crate::scroll::Router) {
        let elapsed = self.start.elapsed().as_secs_f64();
        if let Some(delta) = self.advance(elapsed) {
            wheel(router, self.key, delta, false);
        }
    }
    fn advance(&mut self, elapsed: f64) -> Option<i32> {
        // A short tap sends just the initial notch. Ramp from 7 to 24
        // notches/s over the next 1.8 seconds for controlled reading.
        let held = (elapsed - f64::from(keyra_core::SCROLL_WAIT_MS) / 1000.).max(0.0);
        let dt = (held - self.previous).clamp(0.0, 0.04);
        self.previous = held;
        self.remainder += dt * 120.0 * keyra_core::scroll_rate(held);
        // Fractional wheel messages accumulate to exact multiples of 120.
        let delta = (self.remainder / 15.0).floor() * 15.0;
        self.remainder -= delta;
        (delta > 0.0).then_some(delta as i32)
    }
}

pub struct Controls {
    pub scanner: crate::hints::Scanner,
    pub router: crate::scroll::Router,
    owner: HWND,
    help: Option<Overlay>,
    armed: bool,
    last_caps: Option<Instant>,
    wheel: Option<Scroll>,
    drag: Option<Drag>,
    pub clock: FrameClock,
}

impl Controls {
    pub fn new(owner: HWND) -> Self {
        Self {
            scanner: Default::default(),
            router: Default::default(),
            owner,
            clock: FrameClock::new(),
            help: None,
            armed: false,
            last_caps: None,
            wheel: None,
            drag: None,
        }
    }
    fn timer(&self, id: usize, ms: u32) {
        // SAFETY: the owner window lives longer than Controls.
        unsafe {
            if ms == 0 {
                KillTimer(self.owner, id);
            } else {
                SetTimer(self.owner, id, ms, None);
            }
        }
    }
    fn hide(&mut self) {
        self.timer(PREFETCH, 0);
        self.timer(NOTICE, 0);
        self.timer(HELP, 0);
        self.armed = false;
        self.help = None;
    }
    fn stop_wheel(&mut self) {
        self.clock.set(0);
        self.router.stop();
        self.wheel = None;
    }
    pub fn reset(&mut self) {
        self.drag = None;
        self.hide();
        self.stop_wheel();
    }
    pub fn hints_requested(&mut self) {
        self.reset();
        self.last_caps = None;
        self.timer(IDLE, 15000);
    }
    pub fn missed_hint(&mut self) {
        if self.armed || self.help.is_some() || self.wheel.is_some() {
            return;
        }
        if let Some(view) = Overlay::hints() {
            let screen = view.screen();
            view.display(vec![(
                screen.width / 2,
                screen.height - 84,
                format!(
                    "Không chọn được mục · Nhấn {} để quét lại",
                    crate::bindings::label(crate::bindings::Slot::Hints)
                ),
                crate::overlay::BadgeKind::Message,
            )]);
            self.help = Some(view);
            self.timer(NOTICE, 1400);
        }
    }
    pub fn tick(&mut self, id: usize) {
        match id {
            IDLE if !self.armed
                && self.wheel.is_none()
                && self.drag.is_none()
                && self.help.is_none() =>
            {
                self.timer(IDLE, 0);
                self.scanner = Default::default();
                self.router.idle();
            }
            PREFETCH if self.armed => {
                self.timer(PREFETCH, 0);
                self.scanner.prepare();
            }
            NOTICE => {
                self.timer(NOTICE, 0);
                if !self.armed {
                    self.help = None;
                }
            }
            HELP if self.armed => {
                self.timer(PREFETCH, 0);
                self.timer(HELP, 0);
                self.armed = false;
                self.router.prepare();
                self.scanner.prepare();
                self.help = Overlay::panel();
            }
            _ => {}
        }
    }
    pub fn frame(&mut self) {
        if let Some(drag) = self.drag.as_mut() {
            let updated = drag.update(&mut self.scanner);
            let interval = drag.interval();
            match updated {
                Some(true) => {
                    if self.armed || self.help.is_some() {
                        self.hide();
                    }
                    self.clock.set(interval);
                }
                Some(false) => self.clock.set(interval),
                None => {
                    self.drag = None;
                    self.clock.set(0);
                }
            }
        }
        if let Some(scroll) = &mut self.wheel {
            scroll.tick(&mut self.router);
        }
    }
    pub fn event(&mut self, vk: u16, data: isize) {
        let down = data != 0;
        match (vk, down) {
            (ARM, true) => {
                self.timer(IDLE, 15000);
                self.drag = Drag::arm(&mut self.scanner, data as usize);
                if self.drag.is_some() {
                    self.clock.set(8);
                }
                self.armed = true;
                // Start early even on the first chord, but skip repeated scrolling
                // and selecting. Opening hints resets the cooldown.
                if self
                    .last_caps
                    .replace(Instant::now())
                    .is_none_or(|at| at.elapsed().as_secs() >= 3)
                {
                    // Chromium still serializes accessibility calls internally.
                    // Give an emerging link drag a chance to cancel the scan.
                    if self.drag.as_ref().is_some_and(Drag::over_link) {
                        self.timer(PREFETCH, 50);
                    } else if self.drag.as_ref().is_some_and(Drag::over_text) {
                        self.timer(PREFETCH, 32);
                    } else {
                        self.scanner.prepare();
                    }
                }
                self.timer(HELP, keyra_core::HELP_MS);
            }
            (DISMISS, _) => {
                self.hide();
                if let Some(mut drag) = self.drag.take() {
                    drag.finish(&mut self.scanner);
                    self.clock.set(0);
                }
            }
            (VK_CAPITAL, false) => self.stop_wheel(),
            (VK_UP | VK_DOWN, true) => {
                crate::hints::invalidate();
                self.wheel = Some(Scroll {
                    key: vk,
                    start: Instant::now(),
                    previous: 0.,
                    remainder: 0.,
                });
                wheel(&mut self.router, vk, 120, true);
                self.clock.set(16);
            }
            (VK_UP | VK_DOWN, false) if self.wheel.as_ref().is_some_and(|s| s.key == vk) => {
                self.stop_wheel()
            }
            _ => {}
        }
    }
}
impl Drop for Controls {
    fn drop(&mut self) {
        self.reset();
    }
}

fn wheel(router: &mut crate::scroll::Router, vk: u16, units: i32, start: bool) {
    let delta = if vk == VK_UP { units } else { -units };
    router.dispatch(delta, start);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_extra_scroll_on_tap_and_no_catch_up_burst() {
        let mut s = Scroll {
            key: VK_UP,
            start: Instant::now(),
            previous: 0.,
            remainder: 0.,
        };
        assert_eq!(s.advance(0.2), None);
        let first_second: i32 = (21..=100).filter_map(|i| s.advance(i as f64 / 100.)).sum();
        assert!((6 * 120..8 * 120).contains(&first_second));
        assert!(s.advance(3.).unwrap() <= 120);
    }
}
