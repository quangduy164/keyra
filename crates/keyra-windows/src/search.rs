//! Enumerate launchable apps through the Shell and combine them with
//! explicitly selected files. All COM objects stay on the background thread.
pub use keyra_core::search::{Entry, Item, Usage, rank};
use keyra_core::search::{aliases, apply_aliases};
use std::{
    cell::OnceCell,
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
pub use storage::{HistoryWriter, file, load, load_hyper, load_keys, save, save_hyper, save_keys};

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

type Icons = Vec<(String, Option<crate::ui::Icon>)>;

// Keep the catalog warm. The three interactive workers own no persistent
// data and can release their COM apartments when the launcher goes idle.
pub struct Search {
    window: usize,
    pub icons: Receiver<Icons>,
    ready: Sender<Icons>,
    load_icons: OnceCell<Sender<(u32, Vec<Item>)>>,
    resolve: OnceCell<Sender<OpenRequest>>,
    done: Sender<Resolution>,
    pub resolved: Receiver<Resolution>,
    inspect: OnceCell<Sender<DocumentJob>>,
    updates: Sender<Vec<(String, Status)>>,
    pub states: Receiver<Vec<(String, Status)>>,
    pub refresh: Sender<()>,
    pub results: Receiver<Vec<Item>>,
}
impl Search {
    pub fn idle(&mut self) {
        self.load_icons.take();
        self.inspect.take();
        self.resolve.take();
    }
    pub fn icons(&self, side: u32, items: Vec<Item>) {
        let tx = self.load_icons.get_or_init(|| {
            let window = self.window;
            let ready = self.ready.clone();
            workers::start("keyra-icons", move |jobs| {
                workers::icons(window, jobs, ready)
            })
        });
        let _ = tx.send((side, items));
    }
    fn documents(&self) -> &Sender<DocumentJob> {
        self.inspect.get_or_init(|| {
            let window = self.window;
            let done = self.done.clone();
            let updates = self.updates.clone();
            workers::start("keyra-status", move |requests| {
                workers::documents(window, requests, updates, done)
            })
        })
    }
    pub fn inspect(&self, items: Vec<Item>) {
        if !items.is_empty() || self.inspect.get().is_some() {
            let _ = self.documents().send(DocumentJob::Visible(items));
        }
    }
    pub fn resolve(&self, request: OpenRequest) -> bool {
        if request.item.app {
            let tx = self.resolve.get_or_init(|| {
                let window = self.window;
                let done = self.done.clone();
                workers::start("keyra-app-lookup", move |opens| {
                    workers::applications(window, opens, done)
                })
            });
            tx.send(request).is_ok()
        } else {
            self.documents().send(DocumentJob::Open(request)).is_ok()
        }
    }

    pub fn new(window: usize) -> Self {
        let (ready, icons) = mpsc::channel();
        let (updates, states) = mpsc::channel();
        let (done, resolved) = mpsc::channel();
        let (tx, results) = mpsc::channel();
        let refresh = workers::start("keyra-search", move |rx| workers::catalog(window, rx, tx));
        Self {
            window,
            ready,
            updates,
            done,
            icons,
            refresh,
            results,
            states,
            resolved,
            load_icons: OnceCell::new(),
            inspect: OnceCell::new(),
            resolve: OnceCell::new(),
        }
    }
}
