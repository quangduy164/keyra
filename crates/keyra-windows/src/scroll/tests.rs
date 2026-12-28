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
        let mut times = Vec::new();
        let mut previous = None;
        for i in 0..33 {
            let t = Instant::now();
            assert_eq!(
                GetForegroundWindow(),
                window as _,
                "benchmark window must be in front"
            );
            let target = discover(&api, window, root, None).expect("no scroll target");
            let elapsed = t.elapsed();
            if let Some(old) = previous {
                assert_eq!(target.area, old, "scroll target changed");
            }
            previous = Some(target.area);
            if i >= 2 {
                times.push(elapsed.as_secs_f64() * 1000.);
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "scroll target lookup n=31 median={:.3} p95={:.3} ms",
            times[15], times[29]
        );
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
