use super::*;

impl Route {
    fn send(&mut self, pulse: &Pulse) {
        let window = pulse.window;
        let mut delta = pulse.delta;
        let r = self.root;
        let mut x = r.left.midpoint(r.right);
        let mut y = r.top.midpoint(r.bottom);
        // SAFETY: route only within the active top-level window, never move
        // the real pointer. Windowless controls need UIA instead of child HWNDs.
        unsafe {
            let mut dest: windows_sys::Win32::Foundation::HWND = std::ptr::null_mut();
            if let Some(p) = &self.target {
                let a = p.area;
                x = r.left + a.x + a.w / 2;
                y = r.top + a.y + a.h / 2;
                if a.native != 0
                    && GetAncestor(a.native as _, GA_ROOT) == window as _
                    && IsWindowVisible(a.native as _) != 0
                {
                    dest = a.native as _;
                }
                if (dest.is_null() || dest == window as _)
                    && let Some(pattern) = &p.pattern
                {
                    self.remainder += delta;
                    if self.remainder.abs() < 120 {
                        return;
                    }
                    let amount = if self.remainder > 0 {
                        ScrollAmount_SmallDecrement
                    } else {
                        ScrollAmount_SmallIncrement
                    };
                    let step = self.remainder.signum() * 120;
                    while self.remainder.abs() >= 120 {
                        if pulse.cancelled() || GetForegroundWindow() != window as _ {
                            return;
                        }
                        if pattern.Scroll(ScrollAmount_NoAmount, amount).is_err() {
                            break;
                        }
                        self.remainder -= step;
                    }
                    delta = self.remainder / 120 * 120;
                    self.remainder %= 120;
                    if delta == 0 {
                        return;
                    }
                }
            } else if self.focus != 0 && GetAncestor(self.focus as _, GA_ROOT) == window as _ {
                dest = self.focus as _;
            }
            if dest.is_null() {
                dest = WindowFromPoint(POINT { x, y });
                if GetAncestor(dest, GA_ROOT) != window as _ {
                    dest = window as _;
                }
            }
            if pulse.cancelled() || GetForegroundWindow() != window as _ {
                return;
            }
            let xy = ((y as u16 as isize) << 16) | x as u16 as isize;
            PostMessageW(dest, WM_MOUSEWHEEL, (delta as u16 as usize) << 16, xy);
        }
    }
}

pub(super) fn worker(rx: mpsc::Receiver<Pulse>) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        {
            let api: Option<IUIAutomation> =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
            let mut current: Option<(usize, Route)> = None;
            loop {
                let mut pulse = match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(pulse) => pulse,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        current = None;
                        let Ok(pulse) = rx.recv() else { break };
                        pulse
                    }
                    Err(_) => break,
                };
                pulse.drain();
                let window = pulse.window;
                if pulse.cancelled()
                    || pulse.time.elapsed() > Duration::from_millis(350)
                    || GetForegroundWindow() != window as _
                {
                    continue;
                }
                let Some(root) = bounds(window) else { continue };
                let focus = focus_handle();
                if current.as_ref().is_none_or(|(w, r)| {
                    *w != window
                        || r.root != root
                        || r.focus != focus
                        || r.pin != pulse.pin
                        || (pulse.start && r.created.elapsed() > Duration::from_millis(450))
                }) {
                    let target = direct(window, root, focus, pulse.pin)
                        .or_else(|| {
                            if pulse.pin.is_none() {
                                native_content(window, root, focus)
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            api.as_ref()
                                .and_then(|api| discover(api, window, root, pulse.pin))
                        });
                    current = Some((
                        window,
                        Route {
                            pin: pulse.pin,
                            created: Instant::now(),
                            root,
                            target,
                            focus,
                            remainder: 0,
                        },
                    ));
                }
                if let Some((_, route)) = &mut current
                    && pulse.delta != 0
                    && GetForegroundWindow() == window as _
                    && pulse.time.elapsed() < Duration::from_millis(500)
                {
                    if pulse.start {
                        route.remainder = 0;
                    }
                    route.send(&pulse);
                }
            }
        }
        CoUninitialize();
    }
}
