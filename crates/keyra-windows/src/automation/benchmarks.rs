use super::*;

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
            let lead = 100u64;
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

#[test]
#[ignore = "read-only: KEYRA_BENCH_HWND and KEYRA_BENCH_POINT=x,y on a visible link"]
fn bench_selection_queue() {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    let window = std::env::var("KEYRA_BENCH_HWND").unwrap().parse().unwrap();
    let coords = std::env::var("KEYRA_BENCH_POINT").unwrap();
    let (x, y) = coords.split_once(',').unwrap();
    let origin = POINT {
        x: x.parse().unwrap(),
        y: y.parse().unwrap(),
    };
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let bounds = scroll::bounds(window).unwrap();
    let screen = Region {
        x: bounds.left,
        y: bounds.top,
        width: bounds.right - bounds.left,
        height: bounds.bottom - bounds.top,
    };
    let (tx, jobs) = mpsc::sync_channel(2);
    let worker = std::thread::spawn(move || run(jobs));
    let (separate, tasks) = mpsc::sync_channel(2);
    let text_worker = std::thread::spawn(move || run(tasks));
    let (mark, times) = mpsc::channel();
    let mut samples = [
        [Vec::new(), Vec::new(), Vec::new()],
        [Vec::new(), Vec::new(), Vec::new()],
    ];
    for i in 0..44 {
        let mode = (i + i / 2) % 2;
        assert_eq!(unsafe { GetForegroundWindow() } as usize, window);
        assert_eq!(
            unsafe { GetAncestor(WindowFromPoint(origin), GA_ROOT) } as usize,
            window
        );
        {
            let view = View {
                window,
                pid: 0,
                bounds,
                screen,
                revision: i,
            };
            tx.send(Job::Scan {
                view,
                owner: 0,
                reply: None,
            })
            .unwrap();
        }
        std::thread::sleep(Duration::from_millis(30));
        // Disconnect without a position: run provider discovery but never Select().
        let (sender, positions) = mpsc::channel();
        drop(sender);
        let lane = if mode == 0 { &tx } else { &separate };
        let start = Instant::now();
        lane.send(Job::Barrier(mark.clone())).unwrap();
        lane.send(Job::SelectText {
            window,
            origin,
            gesture: Default::default(),
            positions,
        })
        .unwrap();
        lane.send(Job::Barrier(mark.clone())).unwrap();
        let ready = times.recv_timeout(Duration::from_secs(5)).unwrap();
        let end = times.recv_timeout(Duration::from_secs(5)).unwrap();
        // Never let one trial's scan delay the next trial.
        tx.send(Job::Barrier(mark.clone())).unwrap();
        times.recv_timeout(Duration::from_secs(5)).unwrap();
        if i >= 4 {
            for (v, t) in samples[mode]
                .iter_mut()
                .zip([ready - start, end - ready, end - start])
            {
                v.push(t.as_secs_f64() * 1000.);
            }
        }
    }
    drop((tx, separate));
    text_worker.join().unwrap();
    worker.join().unwrap();
    for (mode, group) in samples.into_iter().enumerate() {
        for (name, mut values) in ["queue", "probe", "total"].into_iter().zip(group) {
            values.sort_by(f64::total_cmp);
            assert_eq!(values.len(), 20);
            println!(
                "separate={mode} {name} ms median={:.3} p95={:.3}",
                (values[9] + values[10]) / 2.,
                values[18]
            );
        }
    }
}
