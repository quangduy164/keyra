use crate::{
    keyboard::{ARM, DISMISS},
    overlay::Overlay,
    pacing::FrameClock,
};
use std::time::Instant;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const PREFETCH: usize = 82;
const NOTICE: usize = 83;
pub const PREFETCH_MS: u32 = 25;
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
        let held = (elapsed - 0.22).max(0.0);
        let dt = (held - self.previous).clamp(0.0, 0.04);
        self.previous = held;
        self.remainder += dt * 120.0 * (7.0 + 17.0 * ease(held / 1.8));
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
    recent_hint: Option<Instant>,
    wheel: Option<Scroll>,
    pub clock: FrameClock,
    mouse: Option<Mouse>,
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
            recent_hint: None,
            wheel: None,
            mouse: None,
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
        self.timer(NOTICE, 0);
        self.timer(PREFETCH, 0);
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
        self.hide();
        self.stop_wheel();
        self.mouse = None;
    }
    pub fn hints_requested(&mut self) {
        self.reset();
        self.recent_hint = Some(Instant::now());
    }
    pub fn missed_hint(&mut self) {
        if self.mouse.is_some() || self.armed || self.help.is_some() || self.wheel.is_some() {
            return;
        }
        if let Some(view) = Overlay::hints() {
            let screen = view.screen();
            view.display(vec![(
                screen.width / 2,
                screen.height - 84,
                "Không chọn được mục · Nhấn Caps + F để quét lại".into(),
                crate::overlay::BadgeKind::Message,
            )]);
            self.help = Some(view);
            self.timer(NOTICE, 1400);
        }
    }
    pub fn mouse(&mut self) -> bool {
        self.reset();
        self.mouse = Overlay::panel(true).map(Mouse::new);
        self.mouse.is_some()
    }
    pub fn tick(&mut self, id: usize) {
        match id {
            NOTICE => {
                self.timer(NOTICE, 0);
                if !self.armed {
                    self.help = None;
                }
            }
            PREFETCH if self.armed => {
                self.timer(PREFETCH, 0);
                self.scanner.prepare();
            }
            HELP if self.armed => {
                self.timer(PREFETCH, 0);
                self.timer(HELP, 0);
                self.armed = false;
                self.router.prepare();
                self.scanner.prepare();
                self.help = Overlay::panel(false);
            }
            _ => {}
        }
    }
    pub fn frame(&mut self) {
        if let Some(mouse) = &mut self.mouse {
            mouse.step(false);
        } else if let Some(scroll) = &mut self.wheel {
            scroll.tick(&mut self.router);
        }
    }
    // true signals an explicit exit from Mouse Mode.
    pub fn event(&mut self, vk: u16, down: bool) -> bool {
        if let Some(mouse) = &mut self.mouse {
            if vk == VK_ESCAPE && down {
                self.reset();
                return true;
            }
            mouse.event(vk, down);
            let moving = mouse.directions.iter().any(|&v| v);
            self.clock.set(if moving { 8 } else { 0 });
            return false;
        }
        match (vk, down) {
            (ARM, true) => {
                self.armed = true;
                // Speculate only after a recent hint, never during a navigation streak.
                if self
                    .recent_hint
                    .take()
                    .is_some_and(|at| at.elapsed().as_secs() < 30)
                {
                    self.timer(PREFETCH, PREFETCH_MS);
                }
                self.timer(HELP, 600);
            }
            (DISMISS, _) => self.hide(),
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
            (VK_R, true) => chord(VK_CONTROL, VK_HOME),
            (VK_T, true) => chord(VK_CONTROL, VK_END),
            (VK_Z, true) => chord(VK_MENU, VK_LEFT),
            (VK_X, true) => chord(VK_MENU, VK_RIGHT),
            _ => {}
        }
        false
    }
}
impl Drop for Controls {
    fn drop(&mut self) {
        self.reset();
    }
}

fn pressed(vk: u16) -> bool {
    // SAFETY: read the high bit for this virtual modifier.
    unsafe { GetAsyncKeyState(vk.into()) < 0 }
}

fn wheel(router: &mut crate::scroll::Router, vk: u16, units: i32, start: bool) {
    let fast = crate::keyboard::extended() && pressed(VK_SHIFT);
    let delta = units * if fast { 4 } else { 1 } * if vk == VK_UP { 1 } else { -1 };
    router.dispatch(delta, start);
}

fn chord(modifier: u16, key: u16) {
    let stroke = |w_vk, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: w_vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let pair = [
        stroke(modifier, 0),
        stroke(key, KEYEVENTF_EXTENDEDKEY),
        stroke(key, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        stroke(modifier, KEYEVENTF_KEYUP),
    ];
    let events = if pressed(modifier) {
        &pair[1..3]
    } else {
        &pair[..]
    };
    // SAFETY: send a contiguous chord, balancing partially sent downs.
    unsafe {
        let size = size_of::<INPUT>() as i32;
        let n = SendInput(events.len() as u32, events.as_ptr(), size) as usize;
        if n > 0 && n < events.len() {
            let releases = &events[n.max(events.len() - n)..];
            SendInput(releases.len() as u32, releases.as_ptr(), size);
        }
    }
}

fn button(flags: u32, data: u32) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data,
                ..Default::default()
            },
        },
    };
    // SAFETY: one initialized mouse input.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}

struct Mouse {
    _panel: Overlay,
    directions: [bool; 4],
    started: Instant,
    last: Instant,
    fraction: [f64; 2],
    dragging: bool,
}
impl Mouse {
    fn new(panel: Overlay) -> Self {
        Self {
            _panel: panel,
            directions: [false; 4],
            started: Instant::now(),
            last: Instant::now(),
            fraction: [0.; 2],
            dragging: false,
        }
    }
    fn release(&mut self) {
        if self.dragging && button(MOUSEEVENTF_LEFTUP, 0) {
            self.dragging = false;
        }
    }
    fn event(&mut self, vk: u16, down: bool) {
        if let Some(index) = [VK_W, VK_A, VK_S, VK_D].iter().position(|&v| v == vk) {
            let start = down && !self.directions.contains(&true);
            if start {
                self.started = Instant::now();
                self.fraction = [0.; 2];
            }
            self.directions[index] = down;
            if start {
                self.step(true);
            }
        } else if vk == VK_SPACE {
            if !down {
                self.release();
            } else if !self.dragging && !pressed(VK_LBUTTON) {
                self.dragging = button(MOUSEEVENTF_LEFTDOWN, 0);
            }
        } else if down && !self.dragging && matches!(vk, VK_Q | VK_E) {
            let (press, release) = if vk == VK_Q {
                (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
            } else {
                (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
            };
            if button(press, 0) {
                button(release, 0);
            }
        }
    }
    fn step(&mut self, first: bool) {
        let now = Instant::now();
        let dt = if first {
            0.008
        } else {
            (now - self.last).as_secs_f64()
        };
        self.last = now;
        let (dx, dy) = movement(
            self.directions,
            (now - self.started).as_secs_f64(),
            dt,
            &mut self.fraction,
            pressed(VK_SHIFT),
            pressed(VK_CONTROL),
        );
        if dx == 0 && dy == 0 {
            return;
        }
        // SAFETY: coordinates are physical screen pixels; Windows clips at edges.
        unsafe {
            let mut p = POINT::default();
            if GetCursorPos(&mut p) != 0 {
                SetCursorPos(p.x + dx, p.y + dy);
            }
        }
    }
}
impl Drop for Mouse {
    fn drop(&mut self) {
        self.release();
    }
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn movement(
    [w, a, s, d]: [bool; 4],
    elapsed: f64,
    dt: f64,
    fraction: &mut [f64; 2],
    fast: bool,
    precise: bool,
) -> (i32, i32) {
    let x = d as i32 - a as i32;
    let y = s as i32 - w as i32;
    let speed = if precise {
        90.
    } else if fast {
        1800.
    } else {
        220. + 780. * ease(elapsed / 0.62)
    };
    let distance = speed
        * dt.min(0.032)
        * if x * y != 0 {
            std::f64::consts::FRAC_1_SQRT_2
        } else {
            1.
        };
    let mut axis = |i: usize, direction: i32| {
        if direction == 0 {
            fraction[i] = 0.;
            return 0;
        }
        let exact = fraction[i] + distance * f64::from(direction);
        fraction[i] = exact - exact.round();
        exact.round() as i32
    };
    (axis(0, x), axis(1, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn travel_is_independent_of_frame_spacing() {
        let travel = |ms: u32| {
            let mut remainder = [0.; 2];
            (0..(960 / ms))
                .map(|_| {
                    movement(
                        [false, false, false, true],
                        1.,
                        f64::from(ms) / 1000.,
                        &mut remainder,
                        false,
                        true,
                    )
                    .0
                })
                .sum::<i32>()
        };
        assert_eq!(travel(8), 86);
        assert_eq!(travel(8), travel(20));
    }
    #[test]
    fn stalls_do_not_cause_jumps_and_precision_wins() {
        let mut f = [0.; 2];
        assert_eq!(
            movement([true, true, true, true], 1., 0.1, &mut f, true, false),
            (0, 0)
        );
        assert_eq!(
            movement([true, false, false, true], 1., 0.008, &mut f, true, true),
            (1, -1)
        );
        assert_eq!(
            movement(
                [false, true, false, false],
                1.,
                2.,
                &mut [0.; 2],
                false,
                false
            ),
            (-32, 0)
        );
    }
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
