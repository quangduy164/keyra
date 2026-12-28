use crate::scroll::{Area, Router};
use crate::{
    automation,
    overlay::{BadgeKind, Overlay},
};
use keyra_core::hints::labels;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const TIMER: usize = 76;
pub const READY: u32 = WM_APP + 7;
pub const MISSED: u32 = WM_APP + 8;
static REVISION: AtomicUsize = AtomicUsize::new(0);
static WORKERS: AtomicUsize = AtomicUsize::new(0);

pub fn invalidate() {
    REVISION.fetch_add(1, Ordering::Relaxed);
}

use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: windows::Win32::Foundation::HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND || (object != OBJID_CARET && !hwnd.0.is_null()) {
        invalidate();
    }
}

#[derive(Default)]
pub struct Scanner {
    tx: Option<mpsc::SyncSender<automation::Job>>,
    watched: u32,
    hooks: Vec<HWINEVENTHOOK>,
}

impl Scanner {
    fn watch(&mut self, pid: u32) {
        if self.watched == pid {
            return;
        }
        self.unwatch();
        self.watched = pid;
        // Observe geometry and navigation, never the text of controls.
        for (first, last, process) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_REORDER, pid),
            (
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                pid,
            ),
            (EVENT_SYSTEM_SCROLLINGSTART, EVENT_SYSTEM_SCROLLINGEND, pid),
        ] {
            let hook = unsafe {
                SetWinEventHook(
                    first,
                    last,
                    None,
                    Some(changed),
                    process,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if !hook.0.is_null() {
                self.hooks.push(hook);
            }
        }
    }
    fn unwatch(&mut self) {
        for hook in self.hooks.drain(..) {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
    }
    pub fn prepare(&mut self) {
        let Some(info) = Overlay::monitor() else {
            return;
        };
        let r = info.rcMonitor;
        let screen = crate::overlay::Region {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        };
        self.submit(unsafe { GetForegroundWindow() }, screen, 0, None);
    }
    fn submit(
        &mut self,
        target: HWND,
        screen: crate::overlay::Region,
        owner: usize,
        reply: Option<(Sender<Vec<automation::HintPoint>>, Receiver<usize>)>,
    ) {
        let window = target as usize;
        let mut pid = 0;
        let Some(bounds) = crate::scroll::bounds(window) else {
            return;
        };
        unsafe {
            GetWindowThreadProcessId(target, &mut pid);
        }
        if pid == 0 {
            return;
        }
        self.watch(pid);
        if self.hooks.len() != 4 {
            invalidate();
        }
        let view = automation::View {
            window,
            pid,
            bounds,
            screen,
            revision: REVISION.load(Ordering::Relaxed),
        };
        self.enqueue(automation::Job::Scan { view, owner, reply });
    }
    pub fn select_text(&mut self, window: HWND, origin: POINT) -> Sender<POINT> {
        let (sender, positions) = mpsc::channel();
        self.enqueue(automation::Job::SelectText {
            window: window as usize,
            origin,
            positions,
        });
        sender
    }
    pub fn terminal(&mut self, point: POINT) -> Receiver<bool> {
        let (reply, result) = mpsc::channel();
        self.enqueue(automation::Job::Terminal { point, reply });
        result
    }
    fn enqueue(&mut self, job: automation::Job) {
        if self.tx.is_none() {
            // Keep one spare slot for recovery if a provider stops responding.
            if WORKERS.load(Ordering::Relaxed) >= 2 {
                return;
            }
            WORKERS.fetch_add(1, Ordering::Relaxed);
            let (tx, jobs) = mpsc::sync_channel(2);
            if std::thread::Builder::new()
                .name("keyra-uia".into())
                .spawn(move || {
                    automation::run(jobs);
                    WORKERS.fetch_sub(1, Ordering::Relaxed);
                })
                .is_err()
            {
                WORKERS.fetch_sub(1, Ordering::Relaxed);
                return;
            }
            self.tx = Some(tx);
        }
        if let Some(tx) = &self.tx
            && let Err(mpsc::TrySendError::Disconnected(_)) = tx.try_send(job)
        {
            self.tx = None;
        }
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        self.unwatch();
    }
}

#[derive(Default)]
struct Pending {
    keys: String,
    since: Option<(Instant, usize)>,
}

impl Pending {
    fn push(&mut self, key: char) {
        self.since
            .get_or_insert_with(|| (Instant::now(), REVISION.load(Ordering::Relaxed)));
        if self.keys.len() < 3 {
            self.keys.push(key);
        }
    }

    fn take(&mut self) -> String {
        let pending = std::mem::take(self);
        if pending.keys.len() <= 2
            && pending.since.is_some_and(|(at, rev)| {
                at.elapsed() < Duration::from_millis(500) && rev == REVISION.load(Ordering::Relaxed)
            })
        {
            pending.keys
        } else {
            String::new()
        }
    }
}

fn badge_offsets(rect: Option<windows::Win32::Foundation::RECT>) -> [(i32, i32); 5] {
    // A vertical shift of 23px already crosses the edge of a 38px chat
    // row. Keep the label on that row, away from trailing action buttons.
    if let Some(r) = rect {
        let w = r.right.saturating_sub(r.left);
        let h = r.bottom.saturating_sub(r.top);
        if w >= 100 && w >= h.saturating_mul(2) {
            let offset = (w / 2 - 16).min(80);
            return [(0, 0), (-34, 0), (34, 0), (-offset, 0), (offset, 0)];
        }
    }
    [(0, 0), (0, 23), (0, -23), (47, 0), (-47, 0)]
}

pub struct Hints {
    owner: HWND,
    target: HWND,
    bounds: RECT,
    overlay: Overlay,
    results: Receiver<Vec<automation::HintPoint>>,
    select: Sender<usize>,
    badges: Vec<(i32, i32, String, Option<Area>)>,
    pinned: Option<Area>,
    prefix: String,
    pending: Pending,
    deadline: Instant,
    empty: bool,
    show_loading_at: Option<Instant>,
}

impl Hints {
    pub fn open(owner: HWND, router: &Router, scanner: &mut Scanner) -> Option<Self> {
        let mut bounds = RECT::default();
        // SAFETY: owner is the hidden message window on this thread.
        let target = unsafe { GetForegroundWindow() };
        if target.is_null() || unsafe { GetWindowRect(target, &mut bounds) } == 0 {
            return None;
        }
        let overlay = Overlay::hints()?;
        let screen = overlay.screen();
        let (tx, results) = mpsc::channel();
        let (select, rx) = mpsc::channel();
        scanner.submit(target, screen, owner as usize, Some((tx, rx)));
        if unsafe { SetTimer(owner, TIMER, 100, None) } == 0 {
            return None;
        }
        Some(Self {
            owner,
            target,
            bounds,
            overlay,
            results,
            select,
            badges: vec![],
            pinned: router.pin(target as usize),
            prefix: String::new(),
            pending: Pending::default(),
            deadline: Instant::now() + Duration::from_secs(4),
            empty: false,
            show_loading_at: Some(Instant::now() + Duration::from_millis(90)),
        })
    }

    fn valid(&self) -> bool {
        let mut r = RECT::default();
        // SAFETY: GetWindowRect validates the external handle.
        unsafe {
            GetForegroundWindow() == self.target
                && GetWindowRect(self.target, &mut r) != 0
                && (r.left, r.top, r.right, r.bottom)
                    == (
                        self.bounds.left,
                        self.bounds.top,
                        self.bounds.right,
                        self.bounds.bottom,
                    )
        }
    }

    pub fn poll(&mut self, scanner: &mut Scanner, router: &mut Router) -> bool {
        if !self.valid() {
            return false;
        }
        if !self.badges.is_empty() {
            return true;
        }
        if self.empty {
            return Instant::now() < self.deadline;
        }
        let points = match self.results.try_recv() {
            Ok(p) => p,
            Err(mpsc::TryRecvError::Empty) if Instant::now() < self.deadline => {
                if self.show_loading_at.is_some_and(|at| Instant::now() >= at) {
                    self.show_loading_at = None;
                    self.overlay.display(vec![(
                        self.overlay.screen().width / 2,
                        self.overlay.screen().height - 84,
                        "Đang tìm mục…    Esc: hủy".into(),
                        BadgeKind::Message,
                    )]);
                }
                return true;
            }
            Err(mpsc::TryRecvError::Empty) => {
                scanner.tx = None;
                vec![]
            }
            Err(mpsc::TryRecvError::Disconnected) => vec![],
        };
        let s = self.overlay.screen();
        if points.is_empty() {
            self.empty = true;
            self.deadline = Instant::now() + Duration::from_millis(1500);
            self.overlay.display(vec![(
                s.width / 2,
                s.height - 84,
                "Không có nhãn · Nhấn Caps + F để quét lại".into(),
                BadgeKind::Message,
            )]);
        } else {
            let codes = labels(points.len());
            for (hint, code) in points.into_iter().zip(codes) {
                let (x, y) = hint.point;
                let area = hint.area;
                let x = (x - s.x).clamp(24, s.width - 24);
                let y = (y - s.y).clamp(12, s.height - 12);
                let (x, y) = badge_offsets(hint.rect)
                    .into_iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .find(|&(a, b)| {
                        a >= 16
                            && a <= s.width - 16
                            && b >= 12
                            && b <= s.height - 12
                            && !self.badges.iter().any(|(u, v, _, other)| {
                                (u - a).abs()
                                    < if other.is_some() || area.is_some() {
                                        47
                                    } else {
                                        31
                                    }
                                    && (v - b).abs() < 23
                            })
                    })
                    .unwrap_or((x, y));
                self.badges.push((x, y, code, area));
            }
            self.prefix = self.pending.take();
            return self.resolve(router);
        }
        true
    }

    fn redraw(&self) {
        self.overlay.display(
            self.badges
                .iter()
                .filter_map(|(x, y, label, area)| {
                    label.strip_prefix(&self.prefix).map(|suffix| {
                        let (text, kind) = match area {
                            Some(a) if self.pinned.is_some_and(|p| p.matches(*a)) => {
                                (format!("{suffix} ✓"), BadgeKind::Pinned)
                            }
                            Some(_) => (format!("{suffix} ↕"), BadgeKind::Scroll),
                            None => (suffix.into(), BadgeKind::Click),
                        };
                        (*x, *y, text, kind)
                    })
                })
                .collect(),
        );
    }

    pub fn handle(&mut self, vk: u16, router: &mut Router) -> bool {
        if vk == VK_ESCAPE || !self.valid() {
            return false;
        }
        if self.badges.is_empty() {
            if vk == VK_BACK {
                self.pending = Pending::default();
            } else if (VK_A..=VK_Z).contains(&vk) {
                self.pending.push(vk as u8 as char);
            }
            return true;
        }
        if vk == VK_BACK {
            self.prefix.clear();
        } else if (VK_A..=VK_Z).contains(&vk) {
            self.prefix.push(vk as u8 as char);
        } else {
            return true;
        }
        self.resolve(router)
    }

    fn resolve(&mut self, router: &mut Router) -> bool {
        if let Some(i) = self.badges.iter().position(|b| b.2 == self.prefix) {
            if let Some(area) = self.badges[i].3 {
                router.toggle(self.target as usize, area);
            } else {
                // Remove our own window before the worker hit-tests the point.
                self.overlay.hide();
                let _ = self.select.send(i);
            }
            return false;
        }
        if !self.badges.iter().any(|b| b.2.starts_with(&self.prefix)) {
            self.prefix.clear();
        }
        self.redraw();
        true
    }
}

impl Drop for Hints {
    fn drop(&mut self) {
        // SAFETY: owner outlives this mode; channel closure cancels the worker.
        unsafe {
            KillTimer(self.owner, TIMER);
        }
    }
}

#[test]
#[ignore = "interactive: paints hints without clicking; keep the same window in front"]
fn bench_hint_paint() {
    use crate::{
        controls::Controls,
        keyboard::{ARM, DISMISS},
    };
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let target = std::env::var("KEYRA_BENCH_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let owner = CreateWindowExW(
            0,
            windows_sys::core::w!("STATIC"),
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!owner.is_null());
        let mut c = Controls::new(owner);
        let mut msg = MSG::default();
        for hold in [0, 100] {
            let mut times = vec![];
            let mut counts = std::collections::BTreeSet::new();
            for i in 0..22 {
                assert_eq!(GetForegroundWindow() as usize, target);
                invalidate(); // Never time an immediate cache hit.
                let t = Instant::now();
                c.event(ARM, true);
                while t.elapsed().as_millis() < hold {
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        if msg.message == WM_TIMER {
                            c.tick(msg.wParam);
                        }
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                let start = Instant::now();
                c.event(DISMISS, true);
                c.hints_requested();
                let mut view = Hints::open(owner, &c.router, &mut c.scanner).unwrap();
                while view.badges.is_empty() {
                    assert!(GetMessageW(&mut msg, null_mut(), 0, 0) > 0);
                    if msg.message == READY || msg.message == WM_TIMER && msg.wParam == TIMER {
                        assert!(view.poll(&mut c.scanner, &mut c.router));
                        assert!(!view.empty);
                    } else {
                        DispatchMessageW(&msg);
                    }
                }
                let ms = start.elapsed().as_secs_f64() * 1000.;
                if i >= 2 {
                    times.push(ms);
                    counts.insert((
                        view.badges.len(),
                        view.badges.iter().filter(|b| b.3.is_some()).count(),
                    ));
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "hold={hold} n=20 paint ms median={:.2} p95={:.2} (total,panes)={counts:?}",
                (times[9] + times[10]) / 2.,
                times[18]
            );
        }
        drop(c);
        DestroyWindow(owner);
    }
}

#[test]
fn early_hint_keys_expire_with_the_view() {
    let mut pending = Pending::default();
    pending.push('A');
    pending.push('S');
    assert_eq!(pending.take(), "AS");
    assert!(pending.take().is_empty());
    pending.push('A');
    invalidate();
    assert!(pending.take().is_empty());
    pending.push('S');
    pending.since.as_mut().unwrap().0 -= Duration::from_secs(1);
    assert!(pending.take().is_empty());
}
