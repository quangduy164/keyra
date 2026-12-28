use super::*;

#[test]
fn multiline_drag_matches_left_mouse_selection() {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::UI::Controls::{EM_GETSEL, EM_POSFROMCHAR, EM_SETSEL},
        core::w,
    };
    unsafe {
        // Drive a private EDIT directly, without injecting input into the desktop.
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            w!("above\r\nsecond line\r\nbelow"),
            WS_POPUP | ES_MULTILINE as u32,
            30,
            40,
            400,
            120,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!edit.is_null());
        let mut offset = POINT::default();
        assert_ne!(
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(edit, &mut offset),
            0
        );
        let at = |i| {
            let pos = SendMessageW(edit, EM_POSFROMCHAR, i, 0);
            assert_ne!(pos, -1);
            POINT {
                x: offset.x + pos as i16 as i32,
                y: offset.y + (pos >> 16) as i16 as i32 + 1,
            }
        };
        let select = |a: POINT, b: POINT| {
            let pack = |p: POINT| ((p.x - offset.x) | ((p.y - offset.y) << 16)) as isize;
            SendMessageW(edit, EM_SETSEL, 0, 0);
            SendMessageW(edit, WM_LBUTTONDOWN, 1, pack(a));
            SendMessageW(edit, WM_MOUSEMOVE, 1, pack(b));
            SendMessageW(edit, WM_LBUTTONUP, 0, pack(b));
            let sel = SendMessageW(edit, EM_GETSEL, 0, 0);
            (sel & 0xffff, sel >> 16)
        };
        let decode = |input: INPUT| {
            let mi = input.Anonymous.mi;
            let axis = |v: i32, start, size| {
                GetSystemMetrics(start)
                    + (i64::from(v) * i64::from(GetSystemMetrics(size)) / 65536) as i32
            };
            POINT {
                x: axis(mi.dx, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN),
                y: axis(mi.dy, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN),
            }
        };
        for (a, b, expected) in [
            // Only "co" inside "second", even with the caret at document start.
            (9, 11, (9, 11)),
            (11, 9, (9, 11)),
            (7, 13, (7, 13)),
            (13, 7, (7, 13)),
            (9, 21, (9, 21)),
            (21, 9, (9, 21)),
        ] {
            let (a, b) = (at(a), at(b));
            let reference = select(a, b);
            assert_eq!(reference, expected);
            let [start, end] = drag_inputs(a, b);
            assert_ne!(start.Anonymous.mi.dwFlags & MOUSEEVENTF_LEFTDOWN, 0);
            assert_eq!(select(decode(start), decode(end)), reference);
        }
        DestroyWindow(edit);
    }
}

#[test]
#[ignore = "set KEYRA_CONSOLE_HWND to a classic PowerShell console"]
fn console_drag_is_limited_to_client_area() {
    use windows_sys::Win32::UI::HiDpi::*;
    let hwnd = std::env::var("KEYRA_CONSOLE_HWND")
        .unwrap()
        .parse::<usize>()
        .unwrap() as HWND;
    let mut origin = POINT::default();
    let mut rect = windows_sys::Win32::Foundation::RECT::default();
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        assert_ne!(
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin),
            0
        );
        assert_ne!(GetClientRect(hwnd, &mut rect), 0);
        let mut info = CURSORINFO {
            flags: CURSOR_SHOWING,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            ptScreenPos: POINT {
                x: origin.x + 10,
                y: origin.y + 10,
            },
            ..Default::default()
        };
        assert!(text_target(hwnd, &info));
        info.flags = 0;
        assert!(text_target(hwnd, &info));
        info.flags = CURSOR_SHOWING;
        info.ptScreenPos.y = origin.y - 1;
        assert!(!text_target(hwnd, &info));
        info.ptScreenPos.y = origin.y + 10;
        info.ptScreenPos.x = origin.x + rect.right;
        assert!(!text_target(hwnd, &info));
    }
}

#[test]
#[ignore = "interactive: moves the pointer and drags inside a temporary EDIT window"]
fn native_caps_swipe() {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::UI::{
            Controls::{EM_GETSEL, EM_POSFROMCHAR, EM_SETSEL},
            HiDpi::*,
        },
        core::w,
    };
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut saved = POINT::default();
        assert_ne!(GetPhysicalCursorPos(&mut saved), 0);
        let edit = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("EDIT"),
            w!("above\r\nsecond line\r\nbelow"),
            WS_POPUP | ES_MULTILINE as u32,
            200,
            200,
            400,
            120,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!edit.is_null());
        struct Restore(HWND, POINT);
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    DestroyWindow(self.0);
                    SetPhysicalCursorPos(self.1.x, self.1.y);
                }
            }
        }
        let _restore = Restore(edit, saved);
        ShowWindow(edit, SW_SHOW);
        SetForegroundWindow(edit);
        let pump = || {
            let mut msg = MSG::default();
            for _ in 0..10 {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        pump();
        let point = |i| {
            let pos = SendMessageW(edit, EM_POSFROMCHAR, i, 0);
            let mut pt = POINT {
                x: pos as i16 as i32,
                y: (pos >> 16) as i16 as i32 + 7,
            };
            assert_ne!(
                windows_sys::Win32::Graphics::Gdi::ClientToScreen(edit, &mut pt),
                0
            );
            pt
        };
        let mut scanner = crate::hints::Scanner::default();
        for (a, b, quick) in [(9, 12, false), (12, 9, false), (9, 12, true), (12, 9, true)] {
            let (from, to) = (point(a), point(b));
            SendMessageW(edit, EM_SETSEL, 0, 0);
            assert_ne!(SetPhysicalCursorPos(from.x, from.y), 0);
            pump();
            assert_eq!(GetForegroundWindow(), edit);
            assert_eq!(WindowFromPoint(from), edit);
            // Low-level keyboard callbacks can enter under the process
            // default DPI context instead of the UI thread's context.
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE);
            let id = keyboard::simulate_caps(true);
            SetThreadDpiAwarenessContext(previous);
            assert_ne!(SetPhysicalCursorPos(to.x, to.y), 0);
            pump();
            if quick {
                keyboard::simulate_caps(false);
            }
            let mut drag = Drag::arm(&mut scanner, id).expect("EDIT should accept drag");
            assert_eq!((drag.origin.x, drag.origin.y), (from.x, from.y));
            assert_eq!(WindowFromPoint(to), edit);
            if !quick {
                assert_eq!(drag.update(&mut scanner), Some(true));
                pump();
                keyboard::simulate_caps(false);
            }
            drag.finish(&mut scanner);
            drop(drag);
            pump();
            let sel = SendMessageW(edit, EM_GETSEL, 0, 0);
            assert_eq!((sel & 0xffff, sel >> 16), (9, 12));
        }
    }
}

#[test]
#[ignore = "interactive: moves the pointer and holds the left button over a temporary window"]
fn free_drag_needs_a_longer_swipe() {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::UI::HiDpi::*, core::w};
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut saved = POINT::default();
        assert_ne!(GetPhysicalCursorPos(&mut saved), 0);
        let target = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("BUTTON"),
            w!("Drag fixture"),
            WS_POPUP,
            300,
            300,
            320,
            200,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!target.is_null());
        struct Restore(HWND, POINT);
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    DestroyWindow(self.0);
                    SetPhysicalCursorPos(self.1.x, self.1.y);
                }
            }
        }
        let _restore = Restore(target, saved);
        ShowWindow(target, SW_SHOW);
        SetForegroundWindow(target);
        let pump = || {
            let mut msg = MSG::default();
            for _ in 0..10 {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        let down = || GetAsyncKeyState(VK_LBUTTON.into()) < 0;
        let from = POINT { x: 360, y: 380 };
        assert_ne!(SetPhysicalCursorPos(from.x, from.y), 0);
        pump();
        assert_eq!(
            GetForegroundWindow(),
            target,
            "focus unavailable; rerun on an idle desktop"
        );
        assert_eq!(WindowFromPoint(from), target);
        let id = keyboard::simulate_caps(true);
        let mut scanner = crate::hints::Scanner::default();
        let mut drag = Drag::arm(&mut scanner, id).expect("plain window should accept drag");
        assert!(matches!(drag.target, Target::Free));
        // Enough for text, too short for anything that could be picked up.
        assert_ne!(SetPhysicalCursorPos(from.x + 8, from.y), 0);
        pump();
        assert_eq!(drag.update(&mut scanner), Some(false));
        assert!(!down());
        assert_ne!(SetPhysicalCursorPos(from.x + 20, from.y), 0);
        pump();
        assert_eq!(drag.update(&mut scanner), Some(true));
        pump();
        assert!(down());
        keyboard::simulate_caps(false);
        drag.finish(&mut scanner);
        drop(drag);
        pump();
        assert!(!down());
    }
}
