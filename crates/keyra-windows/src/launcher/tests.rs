use super::*;
use actions::window_args;
use picker::picked;
#[test]
fn failed_refresh_keeps_selection_and_recovers() {
    let original = search::file(std::path::Path::new(r"C:\B.txt")).unwrap();
    let extra = search::file(std::path::Path::new(r"C:\A.txt")).unwrap();
    let mut model = Model::default();
    model.catalog(vec![original.clone()], true);
    model.catalog(vec![], true);
    assert!(model.catalog_error);
    assert_eq!(model.rows[0], original);
    model.catalog(vec![extra, original.clone()], true);
    assert!(!model.catalog_error);
    assert_eq!(model.rows[model.selected], original);
}

#[test]
fn parses_picker_paths_with_spaces_and_unicode() {
    let single = picked(&wide("D:\\Đề án\\test data.pdf\0"));
    assert_eq!(single[0].name, "test data.pdf");
    let multi = picked(&wide("D:\\Đề án\0test data.pdf\0file hai.md\0"));
    assert_eq!(multi[0], single[0]);
    assert_eq!(multi[1].target, "D:\\Đề án\\file hai.md");
}

#[test]
fn new_window_preserves_file_argument_and_special_shortcuts() {
    let file = Path::new(r"C:\Tài liệu\a & b.txt");
    let cmd = window_args(Path::new(r"C:\VS Code\Code.exe"), None, Some(file)).unwrap();
    assert!(
        cmd.get_args()
            .eq([std::ffi::OsStr::new("--new-window"), file.as_os_str()])
    );
    let browser = Path::new(r"C:\Browser\chrome.exe");
    assert!(window_args(browser, Some("Chrome"), None).is_some());
    assert!(window_args(browser, Some("Chrome.Profile2"), None).is_none());
    assert!(window_args(Path::new(r"C:\other.exe"), None, Some(file)).is_none());
}

#[test]
#[ignore = "desktop integration: opens a non-activating launcher window"]
fn catalog_update_preserves_document_request_until_query_changes() {
    let mut launcher = Launcher::new().unwrap();
    unsafe {
        ShowWindow(launcher.hwnd, SW_SHOWNA);
    }
    let cancelled = Arc::new(AtomicBool::new(false));
    launcher.pending.replace(Some(cancelled.clone()));
    launcher.error("Đang tìm cửa sổ tài liệu…");
    let refresh = MSG {
        hwnd: launcher.hwnd,
        message: RESULTS,
        ..Default::default()
    };
    assert!(launcher.process(&refresh));
    assert!(!cancelled.load(Ordering::Acquire));
    assert!(MODEL.with_borrow(|m| m.error.is_some()));
    launcher.query("other".into());
    assert!(cancelled.load(Ordering::Acquire));
    assert!(MODEL.with_borrow(|m| m.error.is_none()));
}

#[test]
#[ignore = "interactive: measure Enter until lookup completes, without launching anything"]
fn bench_enter_lookup() {
    use std::time::{Duration, Instant};
    let mut launcher = Launcher::new().unwrap();
    let apps = launcher
        .search
        .results
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
    let mut app = apps[0].clone();
    let entry = Arc::make_mut(&mut app);
    entry.target = r"shell:AppsFolder\Keyra.Nonexistent.Bench".into();
    entry.executable = None;
    BENCH_LOOKUP.set(true);
    launcher.toggle();
    for item in [
        app,
        search::file(Path::new(r"C:\KeyraAbsentBench.txt")).unwrap(),
    ] {
        let mut samples = [[0.; 30]; 2];
        for i in 0..32 {
            assert_eq!(unsafe { GetForegroundWindow() }, launcher.hwnd);
            MODEL.with_borrow_mut(|m| {
                m.rows = vec![item.clone()];
                m.selected = 0;
                m.top = 0;
            });
            let t = Instant::now();
            launcher.open(false);
            let blocked = t.elapsed();
            while launcher.pending.borrow().is_some() {
                let mut msg = MSG::default();
                unsafe {
                    assert!(GetMessageW(&mut msg, null_mut(), 0, 0) > 0);
                    if !launcher.process(&msg) {
                        DispatchMessageW(&msg);
                    }
                }
            }
            let elapsed = t.elapsed();
            assert!(elapsed < Duration::from_millis(2500));
            if i >= 2 {
                for (times, d) in samples.iter_mut().zip([blocked, elapsed]) {
                    times[i - 2] = d.as_secs_f64() * 1000.;
                }
            }
        }
        for (name, mut times) in ["blocked", "lookup"].into_iter().zip(samples) {
            times.sort_by(f64::total_cmp);
            println!(
                "app={} {name} n=30 median={:.3} p95={:.3} ms",
                item.app,
                (times[14] + times[15]) / 2.,
                times[28]
            );
        }
    }
    launcher.hide();
}

#[test]
#[ignore = "release benchmark; shows the launcher on the interactive desktop"]
fn bench_launcher_ui() {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut launcher = Launcher::new().unwrap();
    let apps = launcher
        .search
        .results
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
    assert!(!apps.is_empty());
    MODEL.with_borrow_mut(|m| {
        m.apps = apps;
        m.loaded = true;
    });
    let mut samples = [[0.; 31]; 4];
    for i in 0..34 {
        let start = Instant::now();
        // Include message queue delay but don't synthesize global Win+Space.
        // This test owns both HWNDs; no input goes to the active user's app.
        unsafe {
            assert_ne!(
                PostMessageW(launcher.hwnd, WM_HOTKEY, crate::HOTKEY as usize, 0),
                0
            );
            loop {
                let mut msg = MSG::default();
                assert!(GetMessageW(&mut msg, null_mut(), 0, 0) > 0);
                if msg.message == WM_HOTKEY && msg.hwnd == launcher.hwnd {
                    break;
                }
                if !launcher.process(&msg) {
                    DispatchMessageW(&msg);
                }
            }
        }
        let toggle = Instant::now();
        launcher.toggle();
        assert!(launcher.visible());
        unsafe {
            assert_eq!(GetFocus(), launcher.edit);
            assert_eq!(GetForegroundWindow(), launcher.hwnd);
        }
        let ready = start.elapsed();
        unsafe {
            UpdateWindow(launcher.hwnd);
        }
        let open = toggle.elapsed();
        if i == 0 {
            println!(
                "first focus ms={:.3} toggle through paint ms={:.3}",
                ready.as_secs_f64() * 1000.,
                open.as_secs_f64() * 1000.
            );
        }
        let start = Instant::now();
        unsafe {
            SendMessageW(launcher.edit, WM_CHAR, b'c' as usize, 1);
        }
        launcher.sync_edit();
        MODEL.with_borrow(|m| assert_eq!(m.query, "c"));
        unsafe {
            UpdateWindow(launcher.hwnd);
        }
        let query = start.elapsed();
        let start = Instant::now();
        launcher.hide();
        let hide = start.elapsed();
        if i >= 3 {
            for (sample, time) in samples.iter_mut().zip([open, query, hide, ready]) {
                sample[i - 3] = time.as_secs_f64() * 1000.;
            }
        }
    }
    for (name, mut times) in ["open", "query", "hide", "hotkey message to focus"]
        .into_iter()
        .zip(samples)
    {
        times.sort_by(f64::total_cmp);
        println!("{name} ms median={:.3} p95={:.3}", times[15], times[29]);
    }
}

#[test]
#[ignore = "desktop fixture: render synthetic file list to BGRA for visual inspection"]
fn file_list_preview() {
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    use windows::Win32::System::Com::*;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let mut app = Launcher::new().unwrap();
    MODEL.with_borrow_mut(|m| {
        m.files_only = true;
        m.loaded = true;
        m.rows = [
            "meeting-notes.txt",
            "Kế hoạch tháng 12.txt",
            "console.txt",
            "console_git.txt",
        ]
        .map(|name| search::file(&Path::new(r"C:\Example\Desktop").join(name)).unwrap())
        .to_vec();
        m.states
            .insert(m.rows[0].target.clone(), search::Status::Open);
        m.inspecting = m.rows.clone();
    });
    for width in [520, 650, 780] {
        app.resize_controls(width);
        let height = HEIGHT * width / WIDTH;
        unsafe {
            app.refresh_rows();
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bits.is_null());
            let old = SelectObject(dc, bitmap);
            for mode in ["files", "search"] {
                MODEL.with_borrow_mut(|m| {
                    m.files_only = mode == "files";
                    if m.files_only {
                        m.rows[0] =
                            search::file(Path::new(r"C:\Example\Desktop\meeting-notes.txt"))
                                .unwrap();
                        m.rows[1] =
                            search::file(Path::new(r"C:\Example\Desktop\Kế hoạch tháng 12.txt"))
                                .unwrap();
                    } else {
                        for (i, (name, path)) in [
                            ("File Explorer", r"C:\Windows\explorer.exe"),
                            ("Notepad", r"C:\Windows\System32\notepad.exe"),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let item = search::Entry::indexed(
                                name.into(),
                                path.into(),
                                true,
                                Some(path.into()),
                            );
                            m.icons.insert(
                                Icon::key(&item, icon_side(width)),
                                Icon::load(&item, icon_side(width)),
                            );
                            m.rows[i] = item;
                        }
                    }
                    m.inspecting = m.rows.clone();
                });
                app.refresh_rows();
                SendMessageW(
                    app.hwnd,
                    WM_PRINT,
                    dc as usize,
                    (PRF_CLIENT | PRF_CHILDREN) as isize,
                );
                GdiFlush();
                let data =
                    std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize);
                if let Some(dir) = std::env::var_os("KEYRA_PREVIEW_DIR") {
                    std::fs::write(Path::new(&dir).join(format!("{mode}-{width}.bgra")), data)
                        .unwrap();
                }
                assert!(
                    data.as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[..3] == [255, 245, 240])
                );
                if mode == "files" {
                    let sample = |x, y| {
                        let index = ((y * width / WIDTH * width + x * width / WIDTH) * 4) as usize;
                        &data[index..index + 3]
                    };
                    assert_eq!(
                        sample(469i32, LIST_Y + 7),
                        [255, 245, 240],
                        "button corner must match selection"
                    );
                }
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
    }
    drop(app);
    unsafe {
        CoUninitialize();
    }
}

#[test]
#[ignore = "desktop: checks live launcher pixels after a modal dialog disables its owner"]
fn launcher_keeps_rows_after_modal() {
    let mut app = Launcher::new().unwrap();
    app.resize_controls(650);
    MODEL.with_borrow_mut(|m| {
        m.files_only = true;
        m.rows = vec![search::file(Path::new(r"C:\Example\Desktop\test.txt")).unwrap()];
        m.inspecting = m.rows.clone();
    });
    app.refresh_rows();
    // Read the live surface, not WM_PRINT: printing would repaint and mask
    // any drawing by the default control procedure between WM_PAINT events.
    unsafe {
        ShowWindow(app.hwnd, SW_SHOWNOACTIVATE);
        UpdateWindow(app.hwnd);
        let sample = || {
            let dc = GetDC(app.hwnd);
            let color = GetPixel(dc, 380, 110);
            ReleaseDC(app.hwnd, dc);
            color
        };
        let before = sample();
        assert_eq!(before, 0xfff5f0);
        EnableWindow(app.hwnd, 0);
        EnableWindow(app.hwnd, 1);
        assert_eq!(sample(), before, "modal owner background changed");
        SendMessageW(app.hwnd, WM_UPDATEUISTATE, 0x30001, 0);
        SendMessageW(app.hwnd, WM_UPDATEUISTATE, 0x30002, 0);
        assert_eq!(sample(), before, "keyboard focus cues covered the rows");
    }
}

#[test]
#[ignore = "desktop fixture: drives the shortcut screen and renders it to BGRA"]
fn shortcut_screen_records_validates_and_renders() {
    use crate::bindings::{self, Bindings, Slot};
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    bindings::init(Bindings::default(), Bindings::default());
    let mut app = Launcher::new().unwrap();
    app.resize_controls(650);
    app.settings(true);
    assert!(MODEL.with_borrow(|m| m.rows.is_empty() && m.settings));
    let snapshot = |app: &Launcher, name: &str| unsafe {
        let (width, height) = (650, 340 * 650 / WIDTH);
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bits.is_null());
        let old = SelectObject(dc, bitmap);
        SendMessageW(
            app.hwnd,
            WM_PRINT,
            dc as usize,
            (PRF_CLIENT | PRF_CHILDREN) as isize,
        );
        GdiFlush();
        let data = std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize);
        if let Some(dir) = std::env::var_os("KEYRA_PREVIEW_DIR") {
            std::fs::write(Path::new(&dir).join(format!("{name}-650.bgra")), data).unwrap();
        }
        // The selected row is painted, and the window is tall enough for five.
        let pixel = |x: i32, y: i32| {
            let i = ((y * 650 / WIDTH * width + x * 650 / WIDTH) * 4) as usize;
            data[i..i + 3].to_vec()
        };
        let rows: Vec<_> = (0..5).map(|i| pixel(300, LIST_Y + i * ROW_H + 4)).collect();
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        rows
    };
    let rows = snapshot(&app, "keys");
    assert_eq!(rows[0], [255, 245, 240]);
    assert_eq!(rows[4], [255, 255, 255]);

    // Hints may not take the toggle key; the row keeps waiting for a fix.
    app.record(Some(1));
    app.recorded(VK_H, 0);
    assert!(app.take_keys().is_none());
    assert!(MODEL.with_borrow(|m| m.recording && m.error.is_some()));
    app.recorded(VK_RETURN, 0);
    app.recorded(VK_F5, keyra_core::keys::CTRL);
    assert!(app.take_keys().is_none());
    let rows = snapshot(&app, "keys-recording");
    assert_eq!(rows[1], [255, 245, 240]);
    app.recorded(VK_G, 0);
    let next = app.take_keys().expect("free key accepted");
    assert_eq!(next.label(Slot::Hints), "Caps + G");
    bindings::store(next);
    app.keys_applied(None);
    assert!(MODEL.with_borrow(|m| !m.recording && m.error.is_none()));

    // The launcher needs a modifier, and Esc leaves the row untouched.
    app.record(Some(0));
    app.recorded(VK_K, 0);
    assert!(app.take_keys().is_none());
    app.recorded(VK_K, keyra_core::keys::CTRL | keyra_core::keys::ALT);
    let next = app.take_keys().unwrap();
    assert_eq!(next.label(Slot::Launcher), "Ctrl + Alt + K");
    app.keys_applied(Some("Phím này đang được Windows hoặc ứng dụng khác dùng."));
    assert_eq!(bindings::label(Slot::Launcher), "Win + Space");
    app.record(Some(2));
    app.recorded(VK_ESCAPE, 0);
    assert!(app.take_keys().is_none() && MODEL.with_borrow(|m| !m.recording));

    // Backspace restores one row, the button restores all.
    app.record(Some(1));
    app.recorded(VK_BACK, 0);
    assert_eq!(app.take_keys().unwrap(), Bindings::default());
    app.reset_keys(true);
    assert_eq!(app.take_keys().unwrap(), Bindings::default());
    app.hide();
}
