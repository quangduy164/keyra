//! COM interfaces never cross threads. UI receives only physical screen points.
use crate::overlay::{Region, click};
use crate::scroll::{self, Area};
#[derive(Clone, PartialEq)]
pub struct HintPoint {
    pub id: Option<Vec<i32>>,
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

#[cfg(test)]
mod benchmarks;
mod scanner;
mod selection;
#[cfg(test)]
mod tests;
mod visibility;
#[cfg(test)]
use scanner::scan;
use scanner::{ScanQuery, scan_with};
use selection::{select_text, terminal_surface};
use visibility::*;
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub window: usize,
    pub pid: u32,
    pub bounds: RECT,
    pub screen: Region,
    pub revision: usize,
}

pub enum Job {
    #[cfg(test)]
    Barrier(Sender<std::time::Instant>),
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
        gesture: crate::keyboard::Gesture,
        positions: Receiver<POINT>,
    },
}

struct Surface {
    rect: RECT,
    element: IUIAutomationElement,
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
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() {
            tracing::warn!(hresult = hr.0, "COM init failed");
            return;
        }
        if let Err(e) = serve(jobs) {
            tracing::warn!(hresult = e.code().0, "UI Automation stopped");
        }
        CoUninitialize();
    }
}

fn serve(jobs: Receiver<Job>) -> Result<()> {
    use std::time::{Duration, Instant};
    const TTL: Duration = Duration::from_millis(1500);
    let api: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let mut query = None;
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
            #[cfg(test)]
            Job::Barrier(done) => {
                let _ = done.send(std::time::Instant::now());
                continue;
            }
            Job::Scan { view, owner, reply } => (view, owner, reply),
            Job::Terminal { point, reply } => {
                let _ = reply.send(terminal_surface(&api, point).unwrap_or(false));
                continue;
            }
            Job::SelectText {
                window,
                origin,
                gesture,
                positions,
            } => {
                if let Err(e) = select_text(&api, window, origin, positions, gesture) {
                    tracing::warn!(hresult = e.code().0, "selection failed");
                }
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
            let query = match &query {
                Some(q) => q,
                None => query.insert(ScanQuery::new(&api)?),
            };
            let at = Instant::now();
            let snapshot = match scan_with(&api, view, query) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!(hresult = e.code().0, "hint scan failed");
                    continue;
                }
            };
            tracing::debug!(
                ms = at.elapsed().as_millis() as u64,
                labels = snapshot.points.len(),
                "hint scan"
            );
            cached = Some((view, Instant::now(), snapshot));
        } else {
            tracing::debug!("hint cache hit");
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
