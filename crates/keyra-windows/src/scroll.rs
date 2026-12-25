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

fn native_scroll(handle: usize) -> bool {
    if handle == 0 {
        return false;
    }
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE,
        ..Default::default()
    };
    unsafe {
        GetWindowLongW(handle as _, GWL_STYLE) as u32 & WS_VSCROLL != 0
            && GetScrollInfo(handle as _, SB_VERT, &mut info) != 0
            && i64::from(info.nMax) - i64::from(info.nMin) + 1 > i64::from(info.nPage.max(1))
    }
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

fn focus_handle() -> usize {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetGUIThreadInfo(0, &mut info);
    }
    info.hwndFocus as usize
}

fn choose(
    panes: &[Pane],
    root: RECT,
    pin: Option<Area>,
    focus: usize,
    point: Option<(i32, i32)>,
) -> Option<usize> {
    let width = root.right - root.left;
    let height = root.bottom - root.top;
    panes
        .iter()
        .enumerate()
        .max_by_key(|(_, p)| {
            let a = p.area;
            let focused = (focus != 0 && a.native == focus)
                || point.is_some_and(|(x, y)| {
                    (a.x..a.x + a.w).contains(&x) && (a.y..a.y + a.h).contains(&y)
                });
            let size = i64::from(a.w) * i64::from(a.h);
            let central =
                (a.x..a.x + a.w).contains(&(width / 2)) && (a.y..a.y + a.h).contains(&(height / 2));
            let rank = if focused {
                -size
            } else {
                size * (2 + i64::from(central) + i64::from(p.document))
            };
            (pin.is_some_and(|id| id.matches(a)), focused, rank)
        })
        .map(|(i, _)| i)
}

struct Route {
    pin: Option<Area>,
    created: Instant,
    root: RECT,
    target: Option<Pane>,
    focus: usize,
    remainder: i32,
}

// A focused native list or an explicitly chosen scrollbar can be addressed
// directly. Avoid a full accessibility scan on the first notch in that case.
fn direct(window: usize, root: RECT, focus: usize, pin: Option<Area>) -> Option<Pane> {
    let native = pin.map_or(focus, |a| a.native);
    if native == 0 || native == window {
        return None;
    }
    unsafe {
        if GetAncestor(native as _, GA_ROOT) != window as _
            || IsWindowEnabled(native as _) == 0
            || IsWindowVisible(native as _) == 0
            || !native_scroll(native)
        {
            return None;
        }
    }
    let rect = bounds(native)?;
    Some(Pane {
        area: Area {
            native,
            x: rect.left - root.left,
            y: rect.top - root.top,
            w: rect.right - rect.left,
            h: rect.bottom - rect.top,
            kind: pin.map_or(0, |a| a.kind),
        },
        pattern: None,
        document: false,
    })
}

// Native forms often put focus in a single-line search box. Their scrollable
// children can be ranked without waiting for a cross-process UIA scan.
pub fn native_panes(window: usize, root: RECT) -> Vec<Pane> {
    struct Children {
        window: usize,
        root: RECT,
        panes: Vec<Pane>,
    }
    unsafe extern "system" fn visit(
        hwnd: windows_sys::Win32::Foundation::HWND,
        data: isize,
    ) -> i32 {
        // SAFETY: EnumChildWindows runs synchronously on this worker.
        let children = unsafe { &mut *(data as *mut Children) };
        if let Some(p) = direct(children.window, children.root, hwnd as usize, None)
            && p.area.w >= 55
            && p.area.h >= 42
            && p.area.x >= 0
            && p.area.y >= 0
            && p.area.x < children.root.right - children.root.left
            && p.area.y < children.root.bottom - children.root.top
        {
            children.panes.push(p);
        }
        1
    }
    let mut children = Children {
        window,
        root,
        panes: vec![],
    };
    unsafe {
        EnumChildWindows(
            window as _,
            Some(visit),
            std::ptr::from_mut(&mut children) as isize,
        );
    }
    children.panes
}

fn native_content(window: usize, root: RECT, focus: usize) -> Option<Pane> {
    let mut panes = native_panes(window, root);
    let point = bounds(focus).filter(|r| *r != root).map(|r| {
        (
            r.left.midpoint(r.right) - root.left,
            r.top.midpoint(r.bottom) - root.top,
        )
    });
    let index = choose(&panes, root, None, focus, point)?;
    Some(panes.swap_remove(index))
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

// Walk from the focused element or the intended wheel location up to its
// scrolling container. Never enumerate an entire document on a key press.
fn discover(api: &IUIAutomation, window: usize, root: RECT, pin: Option<Area>) -> Option<Pane> {
    unsafe {
        let request = api.CreateCacheRequest().ok()?;
        for id in [
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsOffscreenPropertyId,
        ] {
            request.AddProperty(id).ok()?;
        }
        cache(&request).ok()?;
        // Only the scroll worker needs a callable pattern. Hint scans use
        // just the cached boolean and geometry for their purple labels.
        request.AddPattern(UIA_ScrollPatternId).ok()?;
        let walker = api.RawViewWalker().ok()?;
        let ancestor = |mut item: IUIAutomationElement| -> Option<Pane> {
            for _ in 0..32 {
                let hwnd = item.CachedNativeWindowHandle().ok()?.0;
                if !hwnd.is_null() && GetAncestor(hwnd, GA_ROOT) != window as _ {
                    break;
                }
                if item.CachedIsEnabled().ok()?.as_bool()
                    && !item.CachedIsOffscreen().ok()?.as_bool()
                    && let Some(mut p) = pane(
                        &item,
                        root,
                        item.CachedBoundingRectangle().ok()?,
                        item.CachedControlType().ok()?,
                    )
                    && pin.is_none_or(|id| id.matches(p.area))
                {
                    p.pattern = item.GetCachedPatternAs(UIA_ScrollPatternId).ok();
                    return Some(p);
                }
                if hwnd == window as _ {
                    break;
                }
                item = walker.GetParentElementBuildCache(&item, &request).ok()?;
            }
            None
        };
        if pin.is_none()
            && GetForegroundWindow() == window as _
            && let Ok(focused) = api.GetFocusedElementBuildCache(&request)
            && let Some(p) = ancestor(focused)
        {
            return Some(p);
        }
        let (x, y) = pin.map_or(
            (
                root.left.midpoint(root.right),
                root.top.midpoint(root.bottom),
            ),
            |a| (root.left + a.x + a.w / 2, root.top + a.y + a.h / 2),
        );
        if x < root.left
            || x >= root.right
            || y < root.top
            || y >= root.bottom
            || GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) != window as _
        {
            return None;
        }
        let item = api
            .ElementFromPointBuildCache(windows::Win32::Foundation::POINT { x, y }, &request)
            .ok()?;
        ancestor(item).or_else(|| {
            pin.map(|area| Pane {
                area,
                pattern: None,
                document: false,
            })
        })
    }
}

impl Route {
    fn send(&mut self, pulse: &Pulse) {
        let window = pulse.window;
        let mut delta = pulse.delta;
        let r = self.root;
        let mut x = r.left.midpoint(r.right);
        let mut y = r.top.midpoint(r.bottom);
        // SAFETY: route only within the active top-level window, never move
        // the real pointer. Windowless controls need UIA instead of child HWNDs.
        unsafe {
            let mut dest: windows_sys::Win32::Foundation::HWND = std::ptr::null_mut();
            if let Some(p) = &self.target {
                let a = p.area;
                x = r.left + a.x + a.w / 2;
                y = r.top + a.y + a.h / 2;
                if a.native != 0
                    && GetAncestor(a.native as _, GA_ROOT) == window as _
                    && IsWindowVisible(a.native as _) != 0
                {
                    dest = a.native as _;
                }
                if (dest.is_null() || dest == window as _)
                    && let Some(pattern) = &p.pattern
                {
                    self.remainder += delta;
                    if self.remainder.abs() < 120 {
                        return;
                    }
                    let amount = if self.remainder > 0 {
                        ScrollAmount_SmallDecrement
                    } else {
                        ScrollAmount_SmallIncrement
                    };
                    let step = self.remainder.signum() * 120;
                    while self.remainder.abs() >= 120 {
                        if pulse.cancelled() || GetForegroundWindow() != window as _ {
                            return;
                        }
                        if pattern.Scroll(ScrollAmount_NoAmount, amount).is_err() {
                            break;
                        }
                        self.remainder -= step;
                    }
                    delta = self.remainder / 120 * 120;
                    self.remainder %= 120;
                    if delta == 0 {
                        return;
                    }
                }
            } else if self.focus != 0 && GetAncestor(self.focus as _, GA_ROOT) == window as _ {
                dest = self.focus as _;
            }
            if dest.is_null() {
                dest = WindowFromPoint(POINT { x, y });
                if GetAncestor(dest, GA_ROOT) != window as _ {
                    dest = window as _;
                }
            }
            if pulse.cancelled() || GetForegroundWindow() != window as _ {
                return;
            }
            let xy = ((y as u16 as isize) << 16) | x as u16 as isize;
            PostMessageW(dest, WM_MOUSEWHEEL, (delta as u16 as usize) << 16, xy);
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

fn worker(rx: mpsc::Receiver<Pulse>) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        {
            let api: Option<IUIAutomation> =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
            let mut current: Option<(usize, Route)> = None;
            loop {
                let mut pulse = match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(pulse) => pulse,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        current = None;
                        let Ok(pulse) = rx.recv() else { break };
                        pulse
                    }
                    Err(_) => break,
                };
                pulse.drain();
                let window = pulse.window;
                if pulse.cancelled()
                    || pulse.time.elapsed() > Duration::from_millis(350)
                    || GetForegroundWindow() != window as _
                {
                    continue;
                }
                let Some(root) = bounds(window) else { continue };
                let focus = focus_handle();
                if current.as_ref().is_none_or(|(w, r)| {
                    *w != window
                        || r.root != root
                        || r.focus != focus
                        || r.pin != pulse.pin
                        || (pulse.start && r.created.elapsed() > Duration::from_millis(450))
                }) {
                    let target = direct(window, root, focus, pulse.pin)
                        .or_else(|| {
                            if pulse.pin.is_none() {
                                native_content(window, root, focus)
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            api.as_ref()
                                .and_then(|api| discover(api, window, root, pulse.pin))
                        });
                    current = Some((
                        window,
                        Route {
                            pin: pulse.pin,
                            created: Instant::now(),
                            root,
                            target,
                            focus,
                            remainder: 0,
                        },
                    ));
                }
                if let Some((_, route)) = &mut current
                    && pulse.delta != 0
                    && GetForegroundWindow() == window as _
                    && pulse.time.elapsed() < Duration::from_millis(500)
                {
                    if pulse.start {
                        route.remainder = 0;
                    }
                    route.send(&pulse);
                }
            }
        }
        CoUninitialize();
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backlog_coalesces_without_losing_units_or_the_next_tap() {
        let (tx, rx) = mpsc::channel();
        let mut router = Router {
            tx: Some(tx),
            ..Default::default()
        };
        for _ in 0..32 {
            router.queue(0, -15, false);
        }
        let mut pulse = rx.try_recv().unwrap();
        pulse.drain();
        assert_eq!(pulse.delta, -480);
        assert!(rx.try_recv().is_err());
        router.queue(0, -30, false);
        router.stop();
        router.queue(0, 120, true);
        assert!(rx.try_recv().unwrap().cancelled());
        assert_eq!(rx.try_recv().unwrap().delta, 120);
    }

    #[test]
    fn releasing_scroll_cancels_backlog_but_keeps_tap() {
        let (tx, rx) = mpsc::channel();
        let mut router = Router {
            tx: Some(tx),
            ..Default::default()
        };
        router.queue(0, 120, true);
        router.queue(0, 15, false);
        router.stop();
        assert!(!rx.recv().unwrap().cancelled());
        assert!(rx.recv().unwrap().cancelled());
    }

    #[test]
    #[ignore = "read-only benchmark; set KEYRA_BENCH_HWND to a visible window handle"]
    fn bench_scroll_lookup() {
        let window: usize = std::env::var("KEYRA_BENCH_HWND").unwrap().parse().unwrap();
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            let api: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let root = bounds(window).unwrap();
            for _ in 0..10 {
                let t = Instant::now();
                assert_eq!(
                    GetForegroundWindow(),
                    window as _,
                    "benchmark window must be in front"
                );
                let target = discover(&api, window, root, None).expect("no scroll target");
                println!("{:?} {:?}", t.elapsed(), target.area);
            }
            drop(api);
            CoUninitialize();
        }
    }
    #[test]
    fn overflowing_lists_share_a_stable_sidebar_pin() {
        let root = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1030,
        };
        let frame = RECT {
            left: 0,
            top: 45,
            right: 409,
            bottom: 973,
        };
        let scan = |top: i32, bottom: i32| {
            let mut columns = Columns::default();
            columns.observe(root, frame, UIA_GroupControlTypeId);
            for y in [top, top + 10] {
                columns.observe(
                    root,
                    RECT {
                        left: 10,
                        top: y,
                        right: 386,
                        bottom,
                    },
                    UIA_ListControlTypeId,
                );
            }
            let mut panes = vec![];
            columns.append(root, &mut panes);
            panes
        };
        assert!(scan(100, 500).is_empty());
        let before = scan(120, 2400);
        let after = scan(-1400, 880);
        assert_eq!(before.len(), 1);
        assert!(before[0].area.matches(after[0].area));
        assert_eq!(after[0].area.anchor(root), (24, 63));
    }
    #[test]
    fn pins_are_independent_across_two_real_windows() {
        use std::ptr::{null, null_mut};
        use windows_sys::core::w;
        // Both hidden test windows belong to this thread. No user focus needed.
        let create = || unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                100,
                100,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        let (a, b) = (create(), create());
        assert!(!a.is_null() && !b.is_null());
        let mut router = Router::default();
        let first = pane_at(0, 100, 0).area;
        let second = pane_at(120, 200, 0).area;
        router.toggle(a as usize, first);
        assert_eq!(router.pin(b as usize), None);
        router.toggle(b as usize, second);
        assert_eq!(router.pin(a as usize), Some(first));
        router.toggle(a as usize, first);
        assert_eq!(router.pin(a as usize), None);
        assert_eq!(router.pin(b as usize), Some(second));
        unsafe {
            DestroyWindow(a);
            DestroyWindow(b);
        }
        assert_eq!(router.pin(b as usize), None);
    }
    fn pane_at(x: i32, w: i32, native: usize) -> Pane {
        Pane {
            area: Area {
                x,
                y: 0,
                w,
                h: 500,
                native,
                kind: 1,
            },
            document: false,
            pattern: None,
        }
    }
    #[test]
    fn pin_then_focus_then_main_content() {
        let root = RECT {
            left: 0,
            top: 0,
            right: 1200,
            bottom: 600,
        };
        let panes = [pane_at(0, 220, 10), pane_at(240, 960, 20)];
        assert_eq!(choose(&panes, root, None, 0, None), Some(1));
        assert_eq!(choose(&panes, root, None, 10, None), Some(0));
        assert_eq!(choose(&panes, root, Some(panes[1].area), 10, None), Some(1));
        assert_eq!(
            choose(&panes, root, Some(pane_at(0, 150, 99).area), 10, None),
            Some(0)
        );
    }
    #[test]
    fn focused_descendant_prefers_innermost_virtual_pane() {
        let root = RECT {
            left: 0,
            top: 0,
            right: 1200,
            bottom: 600,
        };
        let panes = [pane_at(0, 1200, 0), pane_at(10, 220, 0)];
        assert_eq!(choose(&panes, root, None, 0, Some((100, 150))), Some(1));
        assert_eq!(choose(&panes, root, None, 0, Some((800, 150))), Some(0));
        assert_eq!(choose(&[], root, None, 0, None), None);
    }
}
