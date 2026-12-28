//! Enumerate launchable apps through the Shell and combine them with
//! explicitly selected files. All COM objects stay on the background thread.
pub use keyra_core::search::{Entry, Item, Usage, rank};
use keyra_core::search::{aliases, apply_aliases};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
use windows::{
    Win32::System::{Com::*, Variant::*},
    core::{GUID, PCWSTR, Result},
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

mod catalog;
mod storage;
#[cfg(test)]
mod tests;
mod workers;
use catalog::apps;
use storage::data_path;
pub use storage::{HistoryWriter, file, load, load_hyper, save, save_hyper};

#[derive(Debug, PartialEq)]
pub enum LookupError {
    ComUnavailable,
}
type Resolution = (OpenRequest, std::result::Result<Option<usize>, LookupError>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Open,
    Missing,
    Available,
}

pub fn status(item: &Item) -> Status {
    if crate::app_window::find(item).is_some() {
        Status::Open
    } else if !item.app && matches!(Path::new(&item.target).try_exists(), Ok(false)) {
        Status::Missing
    } else {
        Status::Available
    }
}

pub struct OpenRequest {
    pub item: Item,
    pub query: String,
    pub cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
enum DocumentJob {
    Visible(Vec<Item>),
    Open(OpenRequest),
}

pub struct Search {
    pub icons: Receiver<Vec<(String, Option<crate::ui::Icon>)>>,
    pub load_icons: Sender<(u32, Vec<Item>)>,
    resolve: Sender<OpenRequest>,
    pub resolved: Receiver<Resolution>,
    inspect: Sender<DocumentJob>,
    pub states: Receiver<Vec<(String, Status)>>,
    pub refresh: Sender<()>,
    pub results: Receiver<Vec<Item>>,
}
impl Search {
    pub fn inspect(&self, items: Vec<Item>) {
        let _ = self.inspect.send(DocumentJob::Visible(items));
    }
    pub fn resolve(&self, request: OpenRequest) -> bool {
        if request.item.app {
            self.resolve.send(request).is_ok()
        } else {
            self.inspect.send(DocumentJob::Open(request)).is_ok()
        }
    }

    pub fn new(window: usize) -> Self {
        let (load_icons, jobs) = mpsc::channel::<(u32, Vec<Item>)>();
        let (ready, icons) = mpsc::channel();
        let (inspect, requests) = mpsc::channel::<DocumentJob>();
        let (updates, states) = mpsc::channel();
        let (resolve, opens) = mpsc::channel::<OpenRequest>();
        let (done, resolved) = mpsc::channel();
        let (refresh, rx) = mpsc::channel();
        let (tx, results) = mpsc::channel();

        workers::spawn("keyra-icons", move || workers::icons(window, jobs, ready));
        let file_done = done.clone();
        workers::spawn("keyra-app-lookup", move || {
            workers::applications(window, opens, done)
        });
        workers::spawn("keyra-status", move || {
            workers::documents(window, requests, updates, file_done)
        });
        workers::spawn("keyra-search", move || workers::catalog(window, rx, tx));
        Self {
            icons,
            load_icons,
            refresh,
            results,
            inspect,
            states,
            resolve,
            resolved,
        }
    }
}
