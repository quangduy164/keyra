use super::*;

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
