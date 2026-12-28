use super::*;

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
                c.event(ARM, 1);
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
                c.event(DISMISS, 0);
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

#[test]
fn full_queue_keeps_worker_but_disconnect_allows_restart() {
    let (tx, rx) = mpsc::sync_channel(1);
    let mut scanner = Scanner {
        tx: Some(tx),
        text_tx: None,
        watched: 0,
        hooks: vec![],
    };
    let job = || automation::Job::Barrier(mpsc::channel().0);
    assert_eq!(scanner.enqueue(job()), Ok(()));
    assert_eq!(scanner.enqueue(job()), Err(QueueError::Busy));
    assert!(rx.try_recv().is_ok());
    assert_eq!(scanner.enqueue(job()), Ok(()));
    drop(rx);
    assert_eq!(scanner.enqueue(job()), Err(QueueError::Unavailable));
    assert!(scanner.tx.is_none());
}

#[test]
fn layout_burst_waits_for_the_last_change() {
    let now = Instant::now();
    let mut layout = Layout::default();
    assert!(layout.changed(1, now));
    assert!(layout.stale());
    assert!(layout.changed(2, now + Duration::from_millis(60)));
    assert!(!layout.changed(2, now + Duration::from_millis(90)));
    assert!(layout.retry_at.unwrap() > now + Duration::from_millis(100));
}

#[test]
#[ignore = "interactive: moves a button in a temporary window; never clicks"]
fn verify_hint_refresh() {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::UI::HiDpi::*, core::w};
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Hint fixture"),
            WS_POPUP,
            150,
            180,
            410,
            205,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!owner.is_null());
        let button = CreateWindowExW(
            0,
            w!("BUTTON"),
            w!("Test"),
            WS_CHILD | WS_VISIBLE,
            30,
            40,
            120,
            40,
            owner,
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!button.is_null());
        ShowWindow(owner, SW_SHOW);
        SetForegroundWindow(owner);
        assert_eq!(
            GetForegroundWindow(),
            owner,
            "focus unavailable; rerun on an idle desktop"
        );
        let mut scanner = Scanner::default();
        let mut router = Router::default();
        let mut hints = Hints::open(owner, &router, &mut scanner).unwrap();
        assert_eq!(hints.target, owner);
        let wait = |v: &mut Hints, s: &mut Scanner, r: &mut Router| {
            let start = Instant::now();
            while v.scanning || v.layout.retry_at.is_some() {
                assert!(start.elapsed() < Duration::from_secs(5));
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                assert_eq!(GetForegroundWindow(), owner, "fixture lost focus");
                assert!(v.poll(s, r));
                assert!(!v.empty);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        wait(&mut hints, &mut scanner, &mut router);
        assert_eq!(hints.badges.len(), 1);
        let (x, _, label, _) = hints.badges[0].clone();
        assert_ne!(MoveWindow(button, 200, 40, 120, 40, 1), 0);
        // The watcher skips this process, so supply the geometry event explicitly.
        invalidate();

        assert!(hints.poll(&mut scanner, &mut router));
        assert_eq!(hints.badges.len(), 1);
        assert_eq!(hints.badges[0].0, x);
        wait(&mut hints, &mut scanner, &mut router);
        assert_eq!(hints.badges[0].0 - x, 170);
        assert_eq!(hints.badges[0].2, label);
        drop(hints);
        drop(scanner);
        DestroyWindow(owner);
    }
}

#[test]
fn continuous_events_have_a_bounded_wait() {
    let now = Instant::now();
    let mut layout = Layout::default();
    for i in 1..20 {
        layout.changed(i, now + Duration::from_millis(i as u64 * 40));
    }
    assert!(layout.retry_at.unwrap() <= now + Duration::from_millis(360));
}

#[test]
fn preserve_codes_on_reorder_but_do_not_redirect_a_typed_code() {
    let points: Vec<_> = (0..23)
        .map(|id| automation::HintPoint {
            id: Some(vec![id]),
            point: (id * 10, 100),
            rect: None,
            area: None,
        })
        .collect();
    let badges: Vec<_> = labels(points.len())
        .into_iter()
        .map(|c| (0, 0, c, None))
        .collect();
    let mut next = points.clone();
    next.reverse();
    let mut prefix = badges.last().unwrap().2.clone();
    let codes = reconcile(&points, &badges, &next, 23, &mut prefix);
    assert_eq!(codes[0], prefix);
    assert!(!prefix.is_empty());
    next[0].id = Some(vec![500]);
    reconcile(&points, &badges, &next, 23, &mut prefix);
    assert!(prefix.is_empty());
    let mut prefix = badges.last().unwrap().2[..1].to_string();
    reconcile(&points, &badges, &next, 23, &mut prefix);
    assert!(prefix.is_empty());
}
