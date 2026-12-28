//! Separate process, no global shortcuts, foreground changes or document opens.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
};

fn sample(label: &str) {
    unsafe {
        let process = GetCurrentProcess();
        let mut mem = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of_val(&mem) as u32;
        mem.cb = size;
        assert_ne!(
            K32GetProcessMemoryInfo(process, (&raw mut mem).cast(), size),
            0
        );
        let mut handles = 0;
        assert_ne!(GetProcessHandleCount(process, &mut handles), 0);
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        assert_ne!(snapshot, INVALID_HANDLE_VALUE);
        let mut thread = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut threads = 0;
        let mut ok = Thread32First(snapshot, &mut thread);
        while ok != 0 {
            threads += u32::from(thread.th32OwnerProcessID == GetCurrentProcessId());
            ok = Thread32Next(snapshot, &mut thread);
        }
        CloseHandle(snapshot);
        let mb = |bytes: usize| bytes as f64 / 1048576.;
        println!(
            "{label}: privateWS={:.2} commit={:.2} WS={:.2} MiB handles={handles} threads={threads} GDI={} USER={}",
            mb(mem.PrivateWorkingSetSize),
            mb(mem.PrivateUsage),
            mb(mem.WorkingSetSize),
            GetGuiResources(process, GR_GDIOBJECTS),
            GetGuiResources(process, GR_USEROBJECTS)
        );
    }
}

fn pump(app: &mut Launcher) {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if !app.process(&msg) {
                DispatchMessageW(&msg);
            }
        }
    }
}

#[test]
#[ignore = "release memory benchmark with desktop and Shell"]
fn bench_launcher_memory() {
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    sample("start");
    let mut app = Launcher::new().unwrap();
    let apps = app
        .search
        .results
        .recv_timeout(Duration::from_secs(15))
        .unwrap();
    assert!(!apps.is_empty());
    println!("apps={} files=100 scale=125%", apps.len());
    MODEL.with_borrow_mut(|m| {
        m.apps = apps;
        m.loaded = true;
        m.usage = Default::default();
        m.files = (0..100)
            .map(|i| search::file(Path::new(&format!(r"C:\Example\fixture-{i:03}.txt"))).unwrap())
            .collect();
    });
    app.resize_controls(650);
    unsafe {
        SetWindowPos(
            app.hwnd,
            null_mut(),
            -30000,
            -30000,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 650, 368);
        ReleaseDC(null_mut(), screen);
        assert!(!bitmap.is_null());
        let old = SelectObject(dc, bitmap);
        let render = |hwnd| {
            SendMessageW(
                hwnd,
                WM_PRINT,
                dc as usize,
                (PRF_CLIENT | PRF_CHILDREN) as isize,
            );
        };
        let cycle = |app: &mut Launcher| {
            KillTimer(app.hwnd, IDLE_TIMER);
            MODEL.with_borrow_mut(|m| {
                m.files_only = false;
                m.states.clear();
                m.inspecting.clear();
            });
            let _ = app.search.refresh.send(());
            app.query(String::new());
            ShowWindow(app.hwnd, SW_SHOWNOACTIVATE);
            assert!(app.visible());
            render(app.hwnd);
            app.query("c".into());
            render(app.hwnd);
            MODEL.with_borrow_mut(|m| m.files_only = true);
            app.query(String::new());
            render(app.hwnd);
            app.hide();
            pump(app);
        };
        sample("catalog");
        let mut elapsed = Vec::new();
        for i in 1..=500 {
            let at = Instant::now();
            cycle(&mut app);
            if i > 20 {
                elapsed.push(at.elapsed().as_micros());
            }
            if matches!(i, 1 | 20 | 100 | 250 | 500) {
                sample(&i.to_string());
            }
        }
        elapsed.sort_unstable();
        println!(
            "warm cycle us n=480 p50={} p95={}",
            elapsed[239], elapsed[455]
        );
        let at = Instant::now();
        while at.elapsed() < Duration::from_secs(16) {
            pump(&mut app);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(MODEL.with_borrow(|m| m.rows.is_empty()));
        sample("idle16s");
        // Stress repeated resource teardown without waiting another 5 min.
        for i in 1..=20 {
            cycle(&mut app);
            app.process(&MSG {
                hwnd: app.hwnd,
                message: WM_TIMER,
                wParam: IDLE_TIMER,
                ..Default::default()
            });
            std::thread::sleep(Duration::from_millis(40));
            pump(&mut app);
            if matches!(i, 1 | 10 | 20) {
                sample(&format!("forced{i}"));
            }
        }
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}
