//! COM interfaces never cross threads. UI receives only physical screen points.
use crate::overlay::{Region, click};
use crate::scroll::{self, Area};
pub type HintPoint = ((i32, i32), Option<Area>);
use keyra_core::hints::LIMIT;
use std::sync::mpsc::{Receiver, Sender};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
        UI::Accessibility::*,
    },
    core::Result,
};
use windows_sys::Win32::{
    Foundation::POINT,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

struct Target {
    element: IUIAutomationElement,
    rect: RECT,
    point: (i32, i32),
    edit: bool,
}

#[test]
#[ignore = "read-only scan benchmark: set KEYRA_BENCH_HWND to a visible window"]
fn bench_hint_scan() {
    use std::{sync::mpsc, time::Instant};
    let window = std::env::var("KEYRA_BENCH_HWND").unwrap().parse().unwrap();
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let r = scroll::bounds(window).unwrap();
    let screen = Region {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    };
    let (tx, jobs) = mpsc::channel();
    let worker = std::thread::spawn(move || run(jobs));
    let mut samples = [[0.; 11]; 3];
    let mut counts = std::collections::BTreeSet::new();
    let mut reference = Vec::new();
    let mut identical = 0;
    for i in 0..36 {
        let revision = (i / 3) * 2 + usize::from(i % 3 != 0);
        let view = View {
            window,
            pid: 0,
            bounds: r,
            screen,
            revision,
        };
        if i % 3 < 2 {
            // Simulate Caps held for 100 ms, independent of foreground focus.
            let lead = 100u64.saturating_sub(crate::controls::PREFETCH_MS.into());
            if i % 3 == 1 && lead > 0 {
                tx.send(Job {
                    view,
                    owner: 0,
                    reply: None,
                })
                .unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(lead));
        }
        let (send, results) = mpsc::channel();
        let (select, selection) = mpsc::channel();
        let start = Instant::now();
        tx.send(Job {
            view,
            owner: 0,
            reply: Some((send, selection)),
        })
        .unwrap();
        let points = results.recv().unwrap();
        let elapsed = start.elapsed();
        drop(select);
        let panes = points.iter().filter(|(_, area)| area.is_some()).count();
        counts.insert((points.len() - panes, panes));
        if i % 3 == 0 {
            reference = points;
        } else if i % 3 == 1 && reference == points {
            identical += 1;
        }
        if i >= 3 {
            samples[i % 3][i / 3 - 1] = elapsed.as_secs_f64() * 1000.;
        }
    }
    println!("(clicks, panes)={counts:?} identical pairs={identical}/12");
    for (kind, mut times) in ["no prefetch", "100ms", "cache"].into_iter().zip(samples) {
        times.sort_by(f64::total_cmp);
        println!("{kind} median {:.3} ms max {:.3} ms", times[5], times[10]);
    }
    drop(tx);
    worker.join().unwrap();
}

#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub window: usize,
    pub pid: u32,
    pub bounds: RECT,
    pub screen: Region,
    pub revision: usize,
}

pub struct Job {
    pub view: View,
    pub owner: usize,
    pub reply: Option<(Sender<Vec<HintPoint>>, Receiver<usize>)>,
}

struct Snapshot {
    points: Vec<HintPoint>,
    targets: Vec<Target>,
    offset: usize,
}

pub fn run(jobs: Receiver<Job>) {
    // The worker owns all COM interfaces, including cached targets.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let _ = serve(jobs);
        CoUninitialize();
    }
}

fn serve(jobs: Receiver<Job>) -> Result<()> {
    use std::time::{Duration, Instant};
    const TTL: Duration = Duration::from_millis(1500);
    let api: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let mut cached: Option<(View, Instant, Snapshot)> = None;
    loop {
        let job = match jobs.recv_timeout(TTL) {
            Ok(job) => job,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                cached = None;
                let Ok(job) = jobs.recv() else { break };
                job
            }
            Err(_) => break,
        };
        let view = job.view;
        if (view.pid != 0 && unsafe { GetForegroundWindow() } != view.window as _)
            || scroll::bounds(view.window) != Some(view.bounds)
        {
            continue;
        }
        if cached
            .as_ref()
            .is_none_or(|(key, at, s)| *key != view || at.elapsed() >= TTL || s.points.is_empty())
        {
            cached = None;
            let Ok(snapshot) = scan(&api, view) else {
                continue;
            };
            cached = Some((view, Instant::now(), snapshot));
        }
        let Some((send, selection)) = job.reply else {
            continue;
        };
        let Some((_, _, snapshot)) = &cached else {
            continue;
        };
        if send.send(snapshot.points.clone()).is_err() {
            continue;
        }
        if job.owner != 0 {
            unsafe {
                PostMessageW(job.owner as _, crate::hints::READY, 0, 0);
            }
        }
        if let Ok(index) = selection.recv() {
            if let Some(t) = index
                .checked_sub(snapshot.offset)
                .and_then(|i| snapshot.targets.get(i))
            {
                let _ = activate(view, t);
            }
            cached = None;
        }
    }
    Ok(())
}

fn scan(api: &IUIAutomation, view: View) -> Result<Snapshot> {
    let View {
        window,
        screen: s,
        bounds,
        ..
    } = view;
    unsafe {
        #[cfg(test)]
        let begin = std::time::Instant::now();
        let root = api.ElementFromHandle(HWND(window as _))?;
        let mut areas = Vec::new();
        let mut panes = scroll::native_panes(window, bounds);
        let mut columns = scroll::Columns::default();
        let cache = api.CreateCacheRequest()?;
        scroll::cache(&cache)?;
        for id in [UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId] {
            cache.AddProperty(id)?;
        }
        // Filter in the provider before it builds and marshals the cache.
        let visible = api.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
        let enabled = api.CreatePropertyCondition(UIA_IsEnabledPropertyId, &true.into())?;
        let filter = api.CreateAndCondition(&visible, &enabled)?;
        #[cfg(test)]
        let setup = begin.elapsed();
        let all = root.FindAllBuildCache(TreeScope_Subtree, &filter, &cache)?;
        #[cfg(test)]
        let fetch = begin.elapsed() - setup;
        let mut targets = Vec::new();
        let mut occupied = std::collections::HashSet::new();
        for i in 0..all.Length()?.min(10000) {
            let Ok(element) = all.GetElement(i) else {
                continue;
            };
            let Ok(kind) = element.CachedControlType() else {
                continue;
            };
            let Ok(rect) = element.CachedBoundingRectangle() else {
                continue;
            };
            columns.observe(bounds, rect, kind);
            if let Some(p) = scroll::pane(&element, bounds, rect, kind) {
                panes.push(p);
            }
            if targets.len() >= LIMIT
                || ![
                    UIA_ButtonControlTypeId,
                    UIA_HyperlinkControlTypeId,
                    UIA_EditControlTypeId,
                    UIA_ComboBoxControlTypeId,
                    UIA_CheckBoxControlTypeId,
                    UIA_RadioButtonControlTypeId,
                    UIA_TabItemControlTypeId,
                    UIA_MenuItemControlTypeId,
                    UIA_ListItemControlTypeId,
                    UIA_TreeItemControlTypeId,
                    UIA_SplitButtonControlTypeId,
                    UIA_DataItemControlTypeId,
                ]
                .contains(&kind)
            {
                continue;
            }
            let left = rect.left.max(s.x);
            let top = rect.top.max(s.y);
            let right = rect.right.min(s.x + s.width);
            let bottom = rect.bottom.min(s.y + s.height);
            if right <= left || bottom <= top {
                continue;
            }
            let point = (left + (right - left) / 2, top + (bottom - top) / 2);
            if !occupied.insert(point) {
                continue;
            }
            targets.push(Target {
                element,
                rect,
                point,
                edit: kind == UIA_EditControlTypeId,
            });
        }
        columns.append(bounds, &mut panes);
        for p in panes {
            let (x, y) = p.area.anchor(bounds);
            if (s.x..s.x + s.width).contains(&x)
                && (s.y..s.y + s.height).contains(&y)
                && !areas.iter().any(|(point, a): &HintPoint| {
                    *point == (x, y) || a.is_some_and(|a| a.matches(p.area))
                })
            {
                areas.push(((x, y), Some(p.area)));
            }
        }
        targets.sort_by_key(|t| (t.point.1, t.point.0));
        areas.sort_by_key(|((x, y), _)| (*y, *x));
        areas.truncate(LIMIT);
        let offset = areas.len();
        areas.extend(targets.iter().take(LIMIT - offset).map(|t| (t.point, None)));
        #[cfg(test)]
        if view.revision < 3 {
            println!(
                "setup {setup:?} fetch {fetch:?} rank {:?}",
                begin.elapsed() - setup - fetch
            );
        }
        Ok(Snapshot {
            points: areas,
            targets,
            offset,
        })
    }
}

fn activate(view: View, t: &Target) -> Result<()> {
    let hwnd = HWND(view.window as _);
    unsafe {
        if scroll::bounds(view.window) != Some(view.bounds) {
            return Ok(());
        }
        let (x, y) = t.point;
        if t.element.CurrentBoundingRectangle()? != t.rect
            || !t.element.CurrentIsEnabled()?.as_bool()
            || t.element.CurrentIsOffscreen()?.as_bool()
            || GetForegroundWindow() != hwnd.0
            || GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) != hwnd.0
        {
            return Ok(());
        }
        if !t.edit || t.element.SetFocus().is_err() {
            click(x, y);
        }
    }
    Ok(())
}
