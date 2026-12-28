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
static TEXT_WORKERS: AtomicUsize = AtomicUsize::new(0);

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
    text_tx: Option<mpsc::SyncSender<automation::Job>>,
    watched: u32,
    hooks: Vec<HWINEVENTHOOK>,
}

#[derive(Debug, PartialEq)]
enum QueueError {
    Busy,
    Unavailable,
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
        let _ = self.submit(unsafe { GetForegroundWindow() }, screen, 0, None);
    }
    fn submit(
        &mut self,
        target: HWND,
        screen: crate::overlay::Region,
        owner: usize,
        reply: Option<(Sender<Vec<automation::HintPoint>>, Receiver<usize>)>,
    ) -> Result<(), QueueError> {
        let window = target as usize;
        let mut pid = 0;
        let Some(bounds) = crate::scroll::bounds(window) else {
            return Err(QueueError::Unavailable);
        };
        unsafe {
            GetWindowThreadProcessId(target, &mut pid);
        }
        if pid == 0 {
            return Err(QueueError::Unavailable);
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
        self.enqueue(automation::Job::Scan { view, owner, reply })
    }
    pub fn select_text(
        &mut self,
        window: HWND,
        origin: POINT,
        gesture: crate::keyboard::Gesture,
    ) -> Sender<POINT> {
        let (sender, positions) = mpsc::channel();
        let _ = self.enqueue(automation::Job::SelectText {
            window: window as usize,
            origin,
            gesture,
            positions,
        });
        sender
    }
    pub fn terminal(&mut self, point: POINT) -> Receiver<bool> {
        let (reply, result) = mpsc::channel();
        let _ = self.enqueue(automation::Job::Terminal { point, reply });
        result
    }
    fn enqueue(&mut self, job: automation::Job) -> Result<(), QueueError> {
        // A slow accessibility tree must not hold up pointer selection.
        let (slot, workers, name) = match job {
            automation::Job::Terminal { .. } | automation::Job::SelectText { .. } => {
                (&mut self.text_tx, &TEXT_WORKERS, "keyra-text")
            }
            _ => (&mut self.tx, &WORKERS, "keyra-uia"),
        };
        if slot.is_none() {
            // Keep one spare slot for recovery if a provider stops responding.
            if workers.load(Ordering::Relaxed) >= 2 {
                tracing::warn!(worker = name, "worker limit reached");
                return Err(QueueError::Busy);
            }
            workers.fetch_add(1, Ordering::Relaxed);
            let (tx, jobs) = mpsc::sync_channel(2);
            if std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    automation::run(jobs);
                    workers.fetch_sub(1, Ordering::Relaxed);
                })
                .is_err()
            {
                workers.fetch_sub(1, Ordering::Relaxed);
                tracing::warn!(worker = name, "worker spawn failed");
                return Err(QueueError::Unavailable);
            }
            *slot = Some(tx);
        }
        match slot.as_ref().ok_or(QueueError::Unavailable)?.try_send(job) {
            Ok(()) => Ok(()),
            Err(mpsc::TrySendError::Full(_)) => {
                tracing::debug!(worker = name, "queue full");
                Err(QueueError::Busy)
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                *slot = None;
                tracing::warn!(worker = name, "worker disconnected");
                Err(QueueError::Unavailable)
            }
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

// Coalesce bursts but allow progress even during a continuous animation.
#[derive(Default)]
struct Layout {
    revision: usize,
    retry_at: Option<Instant>,
    latest: Option<Instant>,
}
impl Layout {
    fn changed(&mut self, revision: usize, now: Instant) -> bool {
        if self.revision == revision {
            return false;
        }
        self.revision = revision;
        let limit = *self.latest.get_or_insert(now + Duration::from_millis(320));
        self.retry_at = Some((now + Duration::from_millis(80)).min(limit));
        true
    }
    fn stale(&self) -> bool {
        self.retry_at.is_some() || self.revision != REVISION.load(Ordering::Relaxed)
    }
}

type Badge = (i32, i32, String, Option<Area>);

// Keep a prefix-free pool at the session high-water mark. Growing the pool
// may split a single key; preserve every surviving code before filling gaps.
fn reconcile(
    old: &[automation::HintPoint],
    badges: &[Badge],
    points: &[automation::HintPoint],
    capacity: usize,
    prefix: &mut String,
) -> Vec<String> {
    let mut pool = labels(capacity);
    let mut codes = vec![String::new(); points.len()];
    let mut retained = 0;
    for (i, p) in points.iter().enumerate() {
        let Some(j) = old.iter().position(|o| match (p.area, o.area) {
            (Some(a), Some(b)) => a.matches(b),
            (None, None) => p.id.is_some() && p.id == o.id,
            _ => false,
        }) else {
            continue;
        };
        let code = &badges[j].2;
        if let Some(k) = pool.iter().position(|c| c == code) {
            codes[i] = pool.remove(k);
            if code.starts_with(prefix.as_str()) {
                retained += 1
            }
        }
    }
    let mut free = pool.into_iter();
    for code in &mut codes {
        if code.is_empty() {
            *code = free.next().unwrap();
        }
    }
    if !prefix.is_empty()
        && (retained == 0
            || retained
                != codes
                    .iter()
                    .filter(|c| c.starts_with(prefix.as_str()))
                    .count()
            || retained
                != badges
                    .iter()
                    .filter(|b| b.2.starts_with(prefix.as_str()))
                    .count())
    {
        prefix.clear();
    }
    codes
}

pub struct Hints {
    layout: Layout,
    owner: HWND,
    target: HWND,
    bounds: RECT,
    overlay: Overlay,
    results: Receiver<Vec<automation::HintPoint>>,
    select: Sender<usize>,
    badges: Vec<Badge>,
    points: Vec<automation::HintPoint>,
    capacity: usize,
    scanning: bool,
    next_scan: Instant,
    pinned: Option<Area>,
    prefix: String,
    pending: Pending,
    deadline: Instant,
    submission: Result<(), QueueError>,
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
        let submission = scanner.submit(target, screen, owner as usize, Some((tx, rx)));
        if unsafe { SetTimer(owner, TIMER, 100, None) } == 0 {
            return None;
        }
        Some(Self {
            layout: Layout {
                revision: REVISION.load(Ordering::Relaxed),
                ..Layout::default()
            },
            owner,
            target,
            bounds,
            overlay,
            results,
            select,
            badges: vec![],
            points: vec![],
            capacity: 0,
            scanning: true,
            next_scan: Instant::now(),
            pinned: router.pin(target as usize),
            prefix: String::new(),
            pending: Pending::default(),
            deadline: Instant::now() + Duration::from_secs(4),
            submission,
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
        let now = Instant::now();
        if self.empty {
            return now < self.deadline;
        }
        self.layout.changed(REVISION.load(Ordering::Relaxed), now);
        if !self.scanning {
            if !self
                .layout
                .retry_at
                .is_some_and(|at| now >= at && now >= self.next_scan)
            {
                return true;
            }
            // Drop the old selection channel before queueing its replacement.
            let (tx, results) = mpsc::channel();
            let (select, rx) = mpsc::channel();
            self.select = select;
            self.results = results;
            self.submission = scanner.submit(
                self.target,
                self.overlay.screen(),
                self.owner as usize,
                Some((tx, rx)),
            );
            self.layout = Layout {
                revision: REVISION.load(Ordering::Relaxed),
                ..Layout::default()
            };
            self.scanning = true;
            self.deadline = now + Duration::from_secs(4);
            self.show_loading_at = None;
            return true;
        }
        let mut message = "Không có nhãn";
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
                tracing::warn!("hint scan timed out");
                message = "Quét quá lâu";
                vec![]
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                message = if self.submission == Err(QueueError::Busy) {
                    "Bộ quét đang bận"
                } else {
                    "Không thể quét cửa sổ"
                };
                vec![]
            }
        };
        self.scanning = false;
        self.next_scan = now + Duration::from_millis(250);
        let s = self.overlay.screen();
        if points.is_empty() {
            self.empty = true;
            self.deadline = Instant::now() + Duration::from_millis(1500);
            self.overlay.display(vec![(
                s.width / 2,
                s.height - 84,
                format!(
                    "{message} · Nhấn {} để quét lại",
                    crate::bindings::label(crate::bindings::Slot::Hints)
                ),
                BadgeKind::Message,
            )]);
        } else {
            self.capacity = self.capacity.max(points.len());
            let first = self.points.is_empty();
            let codes = reconcile(
                &self.points,
                &self.badges,
                &points,
                self.capacity,
                &mut self.prefix,
            );
            let old = std::mem::take(&mut self.badges);
            for (hint, code) in points.iter().zip(codes) {
                let (x, y) = hint.point;
                let area = hint.area;
                let x = (x - s.x).clamp(24, s.width - 24);
                let y = (y - s.y).clamp(12, s.height - 12);
                let preferred = old
                    .iter()
                    .find(|b| b.2 == code)
                    .filter(|b| b.0.abs_diff(x) <= 2 && b.1.abs_diff(y) <= 2)
                    .map(|b| (b.0 - x, b.1 - y));
                let (x, y) = preferred
                    .into_iter()
                    .chain(badge_offsets(hint.rect))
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
            self.points = points;
            if first {
                self.prefix = self.pending.take();
            }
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
        if (self.scanning || self.layout.stale()) && self.badges.iter().any(|b| b.2 == self.prefix)
        {
            // This exact code must still identify the same target after refresh.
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

#[cfg(test)]
mod tests;
