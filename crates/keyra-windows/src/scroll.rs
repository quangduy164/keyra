//! Discover targets on a COM worker. Only IDs and geometry cross threads.
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicI32, Ordering},
};
use std::{
    collections::HashMap,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::RECT, System::Com::*, UI::Accessibility::*};
use windows_sys::Win32::{
    Foundation::POINT,
    UI::{HiDpi::*, Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    native: usize,
    // Window-relative geometry also identifies virtual panes without an HWND.
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    kind: i32,
}
impl Area {
    pub fn anchor(self, root: RECT) -> (i32, i32) {
        (root.left + self.x + 24, root.top + self.y + 18)
    }
    pub fn matches(self, other: Self) -> bool {
        if self.native != 0 && self.kind == 0 {
            self.native == other.native && self.kind == other.kind
        } else {
            self == other
        }
    }
}

pub struct Pane {
    pub area: Area,
    pattern: Option<IUIAutomationScrollPattern>,
    document: bool,
}

mod delivery;
mod discovery;
use delivery::worker;
pub use discovery::native_panes;
use discovery::*;
#[cfg(test)]
mod tests;
pub fn bounds(window: usize) -> Option<RECT> {
    let mut r = windows_sys::Win32::Foundation::RECT::default();
    // SAFETY: external window handles may expire; validate each query.
    if unsafe { GetWindowRect(window as _, &mut r) } == 0 {
        return None;
    }
    Some(RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

pub fn cache(request: &IUIAutomationCacheRequest) -> windows::core::Result<()> {
    unsafe {
        request.AddProperty(UIA_NativeWindowHandlePropertyId)?;
        request.AddProperty(UIA_ScrollVerticallyScrollablePropertyId)
    }
}

pub fn pane(
    el: &IUIAutomationElement,
    root: RECT,
    rect: RECT,
    kind: UIA_CONTROLTYPE_ID,
) -> Option<Pane> {
    if kind == UIA_ScrollBarControlTypeId {
        return None;
    }
    let left = rect.left.max(root.left);
    let top = rect.top.max(root.top);
    let w = rect.right.min(root.right).saturating_sub(left);
    let h = rect.bottom.min(root.bottom).saturating_sub(top);
    if w < 55 || h < 42 {
        return None;
    }
    // SAFETY: only cached properties are read from the caller's apartment.
    unsafe {
        let native = el.CachedNativeWindowHandle().map_or(0, |v| v.0 as usize);
        let scrollable = el
            .GetCachedPropertyValue(UIA_ScrollVerticallyScrollablePropertyId)
            .ok()
            .and_then(|v| bool::try_from(&v).ok())
            .unwrap_or(false);
        if !scrollable && !native_scroll(native) {
            return None;
        }
        Some(Pane {
            area: Area {
                native,
                x: left - root.left,
                y: top - root.top,
                w,
                h,
                kind: kind.0,
            },
            pattern: None,
            document: kind == UIA_DocumentControlTypeId,
        })
    }
}

struct Route {
    pin: Option<Area>,
    created: Instant,
    root: RECT,
    target: Option<Pane>,
    focus: usize,
    remainder: i32,
}

// Some web views expose the entire length of a list, but no ScrollPattern
// on its viewport. Pin the stable surrounding column, not the moving list.
#[derive(Default)]
pub struct Columns {
    frames: Vec<RECT>,
    lists: Vec<RECT>,
}
impl Columns {
    pub fn observe(&mut self, root: RECT, r: RECT, kind: UIA_CONTROLTYPE_ID) {
        let width = r.right.saturating_sub(r.left);
        if width < 100
            || width > (root.right - root.left) / 2
            || r.left < root.left
            || r.right > root.right
            || r.bottom <= root.top
            || r.top >= root.bottom
        {
            return;
        }
        if kind == UIA_ListControlTypeId && (r.top < root.top || r.bottom > root.bottom) {
            self.lists.push(r);
        } else if (kind == UIA_GroupControlTypeId || kind == UIA_PaneControlTypeId)
            && r.top >= root.top
            && r.bottom <= root.bottom
            && r.bottom - r.top >= (root.bottom - root.top) / 2
        {
            self.frames.push(r);
        }
    }
    pub fn append(self, root: RECT, panes: &mut Vec<Pane>) {
        for list in self.lists {
            let Some(r) = self
                .frames
                .iter()
                .filter(|r| {
                    r.left <= list.left
                        && r.right >= list.right
                        && r.right - r.left - (list.right - list.left) <= 96
                        && list.bottom.min(r.bottom) - list.top.max(r.top) >= 60
                })
                .min_by_key(|r| r.bottom - r.top)
            else {
                continue;
            };
            let x = r.left - root.left;
            let w = r.right - r.left;
            if panes.iter().any(|p| {
                (p.area.x - x).abs() < 48
                    && (p.area.w - w).abs() < 96
                    && p.area.h >= (r.bottom - r.top) / 2
            }) {
                continue;
            }
            panes.push(Pane {
                area: Area {
                    native: 0,
                    x,
                    y: r.top - root.top,
                    w,
                    h: r.bottom - r.top,
                    kind: UIA_ListControlTypeId.0,
                },
                pattern: None,
                document: false,
            });
        }
    }
}

impl Pulse {
    fn drain(&mut self) {
        if !self.start {
            self.delta = self.pending.swap(0, Ordering::AcqRel);
        }
    }
    // Keep the initial notch even for a very short tap. Only queued repeats expire.
    fn cancelled(&self) -> bool {
        !self.start && self.stopped.load(Ordering::Acquire)
    }
}

struct Pulse {
    pending: Arc<AtomicI32>,
    stopped: Arc<AtomicBool>,
    window: usize,
    pin: Option<Area>,
    delta: i32,
    start: bool,
    time: Instant,
}

#[derive(Default)]
pub struct Router {
    pins: HashMap<(usize, u32), Area>,
    tx: Option<mpsc::Sender<Pulse>>,
    pending: Arc<AtomicI32>,
    gesture: usize,
    stopped: Arc<AtomicBool>,
}
fn identity(window: usize) -> (usize, u32) {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window as _, &mut pid);
    }
    (window, pid)
}
impl Router {
    pub fn pin(&self, window: usize) -> Option<Area> {
        self.pins.get(&identity(window)).copied()
    }
    pub fn toggle(&mut self, window: usize, area: Area) {
        let id = identity(window);
        self.pins
            .retain(|&(w, p), _| p != 0 && identity(w) == (w, p));
        if self.pin(window).is_some_and(|a| a.matches(area)) {
            self.pins.remove(&id);
        } else {
            self.pins.insert(id, area);
        }
    }
    // Resolve the target in the background while the shortcut panel is up.
    // A lookup never starts a gesture or emits any wheel input.
    pub fn prepare(&mut self) {
        let window = unsafe { GetForegroundWindow() } as usize;
        if window != 0 {
            self.queue(window, 0, true);
        }
    }
    pub fn idle(&mut self) {
        self.stop();
        self.tx = None;
        self.pins.retain(|&(w, p), _| identity(w) == (w, p));
    }
    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        self.gesture = 0;
    }
    pub fn dispatch(&mut self, delta: i32, start: bool) {
        let window = unsafe { GetForegroundWindow() } as usize;
        if start {
            self.stop();
            self.stopped = Arc::default();
            self.pending = Arc::default();
            self.gesture = window;
        }
        if window == 0 || window != self.gesture {
            self.stop();
            return;
        }
        self.queue(window, delta, start);
    }
    fn queue(&mut self, window: usize, delta: i32, start: bool) {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel();
            if std::thread::Builder::new()
                .name("keyra-scroll".into())
                .spawn(move || worker(rx))
                .is_err()
            {
                return;
            }
            self.tx = Some(tx);
        }
        // One queued wake per held gesture. Repeats have a fixed direction;
        // a fresh tap gets its own counter and is never merged with a repeat.
        if !start && self.pending.fetch_add(delta, Ordering::AcqRel) != 0 {
            return;
        }
        let pulse = Pulse {
            pending: self.pending.clone(),
            stopped: self.stopped.clone(),
            window,
            pin: self.pin(window),
            delta,
            start,
            time: Instant::now(),
        };
        if let Some(tx) = &self.tx
            && tx.send(pulse).is_err()
        {
            self.tx = None;
            self.pending.store(0, Ordering::Release);
        }
    }
}
