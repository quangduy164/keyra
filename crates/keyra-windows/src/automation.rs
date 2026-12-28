//! COM interfaces never cross threads. UI receives only physical screen points.
use crate::overlay::{Region, click};
use crate::scroll::{self, Area};
#[derive(Clone, Copy, PartialEq)]
pub struct HintPoint {
    pub point: (i32, i32),
    pub area: Option<Area>,
    pub rect: Option<RECT>,
}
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
                tx.send(Job::Scan {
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
        tx.send(Job::Scan {
            view,
            owner: 0,
            reply: Some((send, selection)),
        })
        .unwrap();
        let points = results.recv().unwrap();
        let elapsed = start.elapsed();
        drop(select);
        let panes = points.iter().filter(|p| p.area.is_some()).count();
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

pub enum Job {
    Scan {
        view: View,
        owner: usize,
        reply: Option<(Sender<Vec<HintPoint>>, Receiver<usize>)>,
    },
    Terminal {
        point: POINT,
        reply: Sender<bool>,
    },
    SelectText {
        window: usize,
        origin: POINT,
        positions: Receiver<POINT>,
    },
}

// Dragging a link with the mouse can navigate, download or reorder a row.
// Ask the enclosing text provider for a selection without invoking the link.
fn select_text(
    api: &IUIAutomation,
    window: usize,
    origin: POINT,
    positions: Receiver<POINT>,
) -> Result<()> {
    use TextPatternRangeEndpoint_End as END;
    use TextPatternRangeEndpoint_Start as START;
    let point = |p: POINT| windows::Win32::Foundation::POINT { x: p.x, y: p.y };
    let inside = |p: POINT| unsafe {
        GetForegroundWindow() == window as _
            && GetAncestor(WindowFromPoint(p), GA_ROOT) == window as _
    };
    if !inside(origin) {
        return Ok(());
    }
    unsafe {
        let walker = api.RawViewWalker()?;
        let mut element = api.ElementFromPoint(point(origin))?;
        for _ in 0..24 {
            if element.CurrentIsPassword()?.as_bool() {
                break;
            }
            if let Ok(text) =
                element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                && text.SupportedTextSelection()? != SupportedTextSelection_None
            {
                let anchor = text.RangeFromPoint(point(origin))?;
                while let Ok(mut p) = positions.recv() {
                    // The pointer can move faster than a remote provider replies.
                    for newer in positions.try_iter() {
                        p = newer;
                    }
                    if !inside(p) {
                        break;
                    }
                    let end = text.RangeFromPoint(point(p))?;
                    let range = anchor.Clone()?;
                    if anchor.CompareEndpoints(START, &end, START)? > 0 {
                        range.MoveEndpointByRange(END, &anchor, START)?;
                        range.MoveEndpointByRange(START, &end, START)?;
                    } else {
                        range.MoveEndpointByRange(END, &end, START)?;
                    }
                    if !inside(origin) {
                        break;
                    }
                    range.Select()?;
                }
                break;
            }
            if element.CurrentControlType()? == UIA_WindowControlTypeId {
                break;
            }
            element = walker.GetParentElement(&element)?;
        }
    }
    Ok(())
}

// Windows Terminal hosts tabs and terminal panes in the same XAML window.
// Only the terminal surface may start a drag when the I-beam is missing.
fn terminal_surface(api: &IUIAutomation, point: POINT) -> Result<bool> {
    unsafe {
        let hit = api.ElementFromPoint(windows::Win32::Foundation::POINT {
            x: point.x,
            y: point.y,
        })?;
        Ok(hit.CurrentClassName()? == "TermControl")
    }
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
        let (view, owner, reply) = match job {
            Job::Scan { view, owner, reply } => (view, owner, reply),
            Job::Terminal { point, reply } => {
                let _ = reply.send(terminal_surface(&api, point).unwrap_or(false));
                continue;
            }
            Job::SelectText {
                window,
                origin,
                positions,
            } => {
                let _ = select_text(&api, window, origin, positions);
                continue;
            }
        };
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
        let Some((send, selection)) = reply else {
            continue;
        };
        let Some((_, _, snapshot)) = &cached else {
            continue;
        };
        if send.send(snapshot.points.clone()).is_err() {
            continue;
        }
        if owner != 0 {
            unsafe {
                PostMessageW(owner as _, crate::hints::READY, 0, 0);
            }
        }
        if let Ok(index) = selection.recv() {
            let activated = index
                .checked_sub(snapshot.offset)
                .and_then(|i| snapshot.targets.get(i))
                .is_some_and(|t| activate(&api, view, t).unwrap_or(false));
            if !activated && owner != 0 {
                unsafe {
                    PostMessageW(owner as _, crate::hints::MISSED, view.window, 0);
                }
            }
            cached = None;
        }
    }
    Ok(())
}

fn clickable(kind: UIA_CONTROLTYPE_ID) -> bool {
    [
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
}

// Chromium exposes both a list item and its actual button. Their centers
// can differ by one pixel, or the list item can wrap an entire group.
fn represented_by_child(row: RECT, action: RECT) -> bool {
    let mid = row.top.midpoint(row.bottom);
    let x = row.left.midpoint(row.right);
    let inside = action.left >= row.left.saturating_sub(2)
        && action.right <= row.right.saturating_add(2)
        && action.top >= row.top.saturating_sub(2)
        && action.bottom <= row.bottom.saturating_add(2);
    inside
        && (((action.left..action.right).contains(&x)
            && (action.top..action.bottom).contains(&mid))
            || (action.right.saturating_sub(action.left) >= row.right.saturating_sub(row.left) / 2
                && action.top.abs_diff(row.top) <= 2))
}

// Wide sibling buttons can overlap at the edge of a scrolled list. When
// the nominal center is covered, use the middle of the exposed strip.
fn exposed_center(mut visible: RECT, previous: impl Iterator<Item = RECT>) -> (i32, i32) {
    let width = visible.right.saturating_sub(visible.left);
    if width >= 100 && width >= visible.bottom.saturating_sub(visible.top).saturating_mul(2) {
        for other in previous {
            let y = visible.top.midpoint(visible.bottom);
            if other.left > visible.left + 2
                || other.right < visible.right - 2
                || !(other.top..other.bottom).contains(&y)
            {
                continue;
            }
            if other.top < visible.top && other.bottom < visible.bottom {
                visible.top = other.bottom;
            } else if other.bottom > visible.bottom && other.top > visible.top {
                visible.bottom = other.top;
            }
        }
    }
    (
        visible.left.midpoint(visible.right),
        visible.top.midpoint(visible.bottom),
    )
}

fn contains(r: RECT, (x, y): (i32, i32)) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

// A web notification shares the renderer HWND with the page. Its own
// buttons must survive, even when their centres coincide with a button below.
struct Surface {
    rect: RECT,
    element: IUIAutomationElement,
}

fn exposed(api: &IUIAutomation, window: usize, t: &Target, surfaces: &[Surface]) -> bool {
    let (x, y) = t.point;
    unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        if hit.is_null() || GetAncestor(hit, GA_ROOT) as usize != window {
            return false;
        }
        if let Ok(native) = t.element.CachedNativeWindowHandle()
            && !native.0.is_null()
            && native.0 != hit
            && IsChild(native.0, hit) == 0
        {
            return false;
        }
        for layer in surfaces.iter().filter(|s| contains(s.rect, t.point)) {
            if !ancestor_without_intervening_action(api, &t.element, &layer.element)
                .unwrap_or(false)
            {
                return false;
            }
        }
    }
    true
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
        cache.AddProperty(UIA_AriaRolePropertyId)?;
        for id in [UIA_ControlTypePropertyId, UIA_BoundingRectanglePropertyId] {
            cache.AddProperty(id)?;
        }
        // Filter in the provider before it builds and marshals the cache.
        let visible = api.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &false.into())?;
        let enabled = api.CreatePropertyCondition(UIA_IsEnabledPropertyId, &true.into())?;
        let filter = api.CreateAndCondition(&visible, &enabled)?;
        // Skip static text before marshalling the tree. Keep scrolling text
        // providers; native scrolling controls are also collected above.
        let text = api
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_TextControlTypeId.0.into())?;
        let scrollable =
            api.CreatePropertyCondition(UIA_ScrollVerticallyScrollablePropertyId, &true.into())?;
        // Chromium maps role=alert to UIA_Text, despite its interactive children.
        let alert = api.CreatePropertyCondition(UIA_AriaRolePropertyId, &"alert".into())?;
        let status = api.CreatePropertyCondition(UIA_AriaRolePropertyId, &"status".into())?;
        let useful = api.CreateOrCondition(
            &api.CreateNotCondition(&text)?,
            &api.CreateOrCondition(&scrollable, &api.CreateOrCondition(&alert, &status)?)?,
        )?;
        let filter = api.CreateAndCondition(&filter, &useful)?;
        #[cfg(test)]
        let setup = begin.elapsed();
        let all = root.FindAllBuildCache(TreeScope_Subtree, &filter, &cache)?;
        #[cfg(test)]
        let fetch = begin.elapsed() - setup;
        let mut targets: Vec<Target> = Vec::new();
        let mut rows = Vec::new();
        let mut occupied = std::collections::HashSet::new();
        let mut surfaces = Vec::new();
        let mut candidates = Vec::new();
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
            if !clickable(kind) {
                if rect.right > rect.left
                    && rect.bottom > rect.top
                    && (kind == UIA_MenuControlTypeId
                        || element.CachedAriaRole().is_ok_and(|role| {
                            matches!(
                                role.to_string().as_str(),
                                "alert" | "alertdialog" | "dialog" | "menu" | "status"
                            )
                        }))
                {
                    surfaces.push(Surface { rect, element });
                }
                continue;
            }
            candidates.push((element, kind, rect));
        }
        for (element, kind, rect) in candidates {
            if targets.len() >= LIMIT {
                break;
            }
            let left = rect.left.max(s.x).max(bounds.left);
            let top = rect.top.max(s.y).max(bounds.top);
            let right = rect.right.min(s.x + s.width).min(bounds.right);
            let bottom = rect.bottom.min(s.y + s.height).min(bounds.bottom);
            if right <= left || bottom <= top {
                continue;
            }
            let point = exposed_center(
                RECT {
                    left,
                    right,
                    top,
                    bottom,
                },
                targets.iter().map(|t| t.rect),
            );
            let target = Target {
                element,
                rect,
                point,
            };
            if !exposed(api, window, &target, &surfaces) {
                continue;
            }
            if [
                UIA_ListItemControlTypeId,
                UIA_DataItemControlTypeId,
                UIA_TreeItemControlTypeId,
            ]
            .contains(&kind)
            {
                if rows.len() < LIMIT {
                    rows.push(target);
                }
            } else {
                // Chromium can round the centers of a nested button and link
                // one pixel apart. Keep the innermost action, never a sibling.
                if let Some(outer) = targets
                    .iter_mut()
                    .rev()
                    .find(|t| t.point.0.abs_diff(point.0) <= 1 && t.point.1.abs_diff(point.1) <= 1)
                    && (outer.point == point || !occupied.contains(&point))
                    && ancestor_without_intervening_action(api, &target.element, &outer.element)
                        .unwrap_or(false)
                {
                    occupied.remove(&outer.point);
                    occupied.insert(point);
                    *outer = target;
                } else if occupied.insert(point) {
                    targets.push(target);
                }
            }
        }
        let actions = targets.len();
        for row in rows {
            if targets.len() == LIMIT {
                break;
            }
            if !targets[..actions]
                .iter()
                .any(|a| represented_by_child(row.rect, a.rect))
                && occupied.insert(row.point)
            {
                targets.push(row);
            }
        }
        columns.append(bounds, &mut panes);
        for p in panes {
            let (x, y) = p.area.anchor(bounds);
            if !surfaces.iter().any(|layer| contains(layer.rect, (x, y)))
                && GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) as usize == window
                && (s.x..s.x + s.width).contains(&x)
                && (s.y..s.y + s.height).contains(&y)
                && !areas.iter().any(|hint: &HintPoint| {
                    hint.point == (x, y) || hint.area.is_some_and(|a| a.matches(p.area))
                })
            {
                areas.push(HintPoint {
                    point: (x, y),
                    area: Some(p.area),
                    rect: None,
                });
            }
        }
        targets.sort_by_key(|t| (t.point.1, t.point.0));
        areas.sort_by_key(|h| (h.point.1, h.point.0));
        areas.truncate(LIMIT);
        let offset = areas.len();
        areas.extend(targets.iter().take(LIMIT - offset).map(|t| HintPoint {
            point: t.point,
            area: None,
            rect: Some(t.rect),
        }));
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

#[test]
fn chat_buttons_win_over_row_wrappers_and_avoid_sticky_headers() {
    let row = RECT {
        left: 10,
        right: 386,
        top: 127,
        bottom: 167,
    };
    let button = RECT { bottom: 165, ..row };
    let header = RECT {
        top: 112,
        bottom: 150,
        ..row
    };
    assert!(represented_by_child(row, button));
    assert!(represented_by_child(button, button));
    assert!(represented_by_child(RECT { bottom: 430, ..row }, button));
    assert!(!represented_by_child(
        row,
        RECT {
            left: 350,
            right: 376,
            top: 133,
            bottom: 159
        }
    ));
    assert!(!represented_by_child(row, header));
    assert_eq!(exposed_center(button, [header].into_iter()), (198, 157));
    assert_eq!(
        exposed_center(
            RECT {
                top: 597,
                bottom: 635,
                ..button
            },
            [header].into_iter()
        ),
        (198, 616)
    );
}

#[test]
#[ignore = "open tests/notification.html in Chrome and set KEYRA_BENCH_HWND"]
fn verify_notification() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let window: usize = std::env::var("KEYRA_BENCH_HWND").unwrap().parse().unwrap();
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let api: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let bounds = scroll::bounds(window).unwrap();
        let screen = Region {
            x: bounds.left,
            y: bounds.top,
            width: bounds.right - bounds.left,
            height: bounds.bottom - bounds.top,
        };
        let snapshot = scan(
            &api,
            View {
                window,
                screen,
                bounds,
                pid: 0,
                revision: 4,
            },
        )
        .unwrap();
        println!("fixture targets={}", snapshot.targets.len());
        let names: Vec<_> = snapshot
            .targets
            .iter()
            .map(|t| t.element.CurrentName().unwrap_or_default().to_string())
            .collect();
        for name in ["OK", "No thanks", "Close", "Outside"] {
            assert!(names.iter().any(|n| n == name), "missing {name}");
        }
        for name in ["Behind OK", "Hidden", "Partial"] {
            assert!(!names.iter().any(|n| n == name), "covered {name}");
        }
        drop((snapshot, api));
        CoUninitialize();
    }
}

#[test]
#[ignore = "read-only sidebar hit test on a foreground Codex window"]
fn verify_sidebar_hits() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let window: usize = std::env::var("KEYRA_BENCH_HWND").unwrap().parse().unwrap();
        assert_eq!(GetForegroundWindow() as usize, window);
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let api: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let bounds = scroll::bounds(window).unwrap();
        let screen = Region {
            x: bounds.left,
            y: bounds.top,
            width: bounds.right - bounds.left,
            height: bounds.bottom - bounds.top,
        };
        let snapshot = scan(
            &api,
            View {
                window,
                screen,
                bounds,
                pid: 0,
                revision: 4,
            },
        )
        .unwrap();
        let mut count = 0;
        let mut missed = 0;
        for t in &snapshot.targets {
            let w = t.rect.right - t.rect.left;
            let h = t.rect.bottom - t.rect.top;
            if t.rect.left - bounds.left < 100 && (250..=410).contains(&w) && (25..=50).contains(&h)
            {
                count += 1;
                if !hit_matches(&api, t).unwrap_or(false) {
                    missed += 1;
                    println!("missed {:?}", t.point);
                }
            }
        }
        println!("sidebar targets={count}, missed={missed}");
        assert_eq!(GetForegroundWindow() as usize, window);
        drop((snapshot, api));
        CoUninitialize();
        assert!(count > 0);
        assert_eq!(missed, 0);
    }
}

#[test]
#[ignore = "needs two overlapping test buttons in the Keyra test fixture"]
fn verify_fixture() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let api: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = |key: &str| {
            let h = std::env::var(key).unwrap().parse::<usize>().unwrap();
            api.ElementFromHandle(HWND(h as _)).unwrap()
        };
        for (key, expected) in [("KEYRA_TEST_TOP", true), ("KEYRA_TEST_BELOW", false)] {
            let element = element(key);
            let rect = element.CurrentBoundingRectangle().unwrap();
            let point = (
                rect.left.midpoint(rect.right),
                rect.top.midpoint(rect.bottom),
            );
            assert_eq!(
                hit_matches(
                    &api,
                    &Target {
                        element,
                        rect,
                        point,
                    }
                )
                .unwrap(),
                expected
            );
        }
        drop(api);
        CoUninitialize();
    }
}

fn ancestor_without_intervening_action(
    api: &IUIAutomation,
    child: &IUIAutomationElement,
    ancestor: &IUIAutomationElement,
) -> Result<bool> {
    unsafe {
        let walker = api.RawViewWalker()?;
        let mut current = child.clone();
        for _ in 0..16 {
            current = walker.GetParentElement(&current)?;
            if api.CompareElements(&current, ancestor)?.as_bool() {
                return Ok(true);
            }
            if clickable(current.CurrentControlType()?) {
                break;
            }
        }
        Ok(false)
    }
}

// A label or icon inside a button can be the deepest hit. Accept its
// ancestors, but never cross another actionable control on the way up.
fn hit_matches(api: &IUIAutomation, t: &Target) -> Result<bool> {
    unsafe {
        let (x, y) = t.point;
        let point = windows::Win32::Foundation::POINT { x, y };
        let mut hit = api.ElementFromPoint(point)?;
        // Chromium can return a page-sized group while the renderer is
        // resolving a new point. Retry the lookup, never the click.
        for _ in 0..2 {
            let kind = hit.CurrentControlType()?;
            if ![
                UIA_GroupControlTypeId,
                UIA_DocumentControlTypeId,
                UIA_PaneControlTypeId,
            ]
            .contains(&kind)
            {
                break;
            }
            let r = hit.CurrentBoundingRectangle()?;
            if r.right.abs_diff(r.left) <= t.rect.right.abs_diff(t.rect.left)
                && r.bottom.abs_diff(r.top) <= t.rect.bottom.abs_diff(t.rect.top)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
            hit = api.ElementFromPoint(point)?;
        }
        if api.CompareElements(&hit, &t.element)?.as_bool() {
            return Ok(true);
        }
        if clickable(hit.CurrentControlType()?) {
            return Ok(false);
        }
        if ancestor_without_intervening_action(api, &hit, &t.element).unwrap_or(false) {
            return Ok(true);
        }
        // Some providers only report the enclosing pane. Require a real
        // ancestor of this target, not just another pane at the same point.
        ancestor_without_intervening_action(api, &t.element, &hit)
    }
}

// Fractional DPI and hover borders can shift an edge by a physical pixel.
fn still_on_target(original: RECT, current: RECT, (x, y): (i32, i32)) -> bool {
    (current.left..current.right).contains(&x)
        && (current.top..current.bottom).contains(&y)
        && original.left.abs_diff(current.left) <= 2
        && original.top.abs_diff(current.top) <= 2
        && original.right.abs_diff(current.right) <= 2
        && original.bottom.abs_diff(current.bottom) <= 2
}

fn activate(api: &IUIAutomation, view: View, t: &Target) -> Result<bool> {
    let hwnd = view.window as _;
    let (x, y) = t.point;
    unsafe {
        let window_matches = || {
            GetForegroundWindow() == hwnd
                && scroll::bounds(view.window) == Some(view.bounds)
                && GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == hwnd
        };
        let available = || -> Result<bool> {
            Ok(
                still_on_target(t.rect, t.element.CurrentBoundingRectangle()?, t.point)
                    && t.element.CurrentIsEnabled()?.as_bool()
                    && !t.element.CurrentIsOffscreen()?.as_bool(),
            )
        };
        if !available()? || !window_matches() || SetCursorPos(x, y) == 0 {
            return Ok(false);
        }
        // Let hover settle before asking the provider which control is on top.
        std::thread::sleep(std::time::Duration::from_millis(32));
        if !window_matches() {
            return Ok(false);
        }
        // A dedicated child HWND is a direct hit even if the accessibility
        // provider cannot resolve the point. Shared host windows are not.
        let under = WindowFromPoint(POINT { x, y });
        let native = under != hwnd
            && !under.is_null()
            && scroll::bounds(under as usize) == Some(t.rect)
            && t.element
                .CurrentNativeWindowHandle()
                .is_ok_and(|h| h.0 == under);
        if !native && !hit_matches(api, t)? {
            return Ok(false);
        }
        Ok(available()?
            && window_matches()
            && WindowFromPoint(POINT { x, y }) == under
            && click(x, y))
    }
}

#[test]
fn hover_rounding_must_keep_the_click_inside_the_same_control() {
    let r = RECT {
        left: -80,
        top: 50,
        right: -30,
        bottom: 90,
    };
    let hover = RECT {
        left: -79,
        bottom: 92,
        ..r
    };
    assert!(still_on_target(r, hover, (-55, 70)));
    assert!(!still_on_target(r, hover, (-80, 70)));
    assert!(!still_on_target(
        r,
        RECT {
            left: -70,
            right: -20,
            ..r
        },
        (-55, 70)
    ));
}
