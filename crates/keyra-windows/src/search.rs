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

// One writer owns the temporary file. Every message is a complete snapshot,
// so a burst can skip intermediate writes without losing a selection.
pub struct HistoryWriter {
    tx: Option<Sender<String>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl HistoryWriter {
    pub fn new() -> io::Result<Self> {
        Self::start(data_path("usage.tsv")?)
    }

    fn start(path: PathBuf) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("keyra-history".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let latest = rx.try_iter().last().unwrap_or(first);
                    if let Err(error) = write_list(path.clone(), latest) {
                        eprintln!("Keyra: cannot write usage history: {error}");
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            worker: Some(worker),
        })
    }

    pub fn load() -> Usage {
        data_path("usage.tsv")
            .and_then(fs::read_to_string)
            .map(|body| Usage::parse(&body))
            .unwrap_or_default()
    }
    pub fn save(&self, usage: &Usage) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(usage.serialize());
        }
    }
}

impl Drop for HistoryWriter {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn object(name: &str) -> Result<IDispatch> {
    unsafe {
        CoCreateInstance(
            &CLSIDFromProgID(PCWSTR(crate::wide(name).as_ptr()))?,
            None,
            CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
        )
    }
}

// Automation passes arguments in reverse order. Only fixed member names from
// the program are used here, never commands or expressions supplied by users.
fn call(obj: &IDispatch, member: &str, args: &mut [VARIANT]) -> Result<VARIANT> {
    let name = crate::wide(member);
    let mut id = 0;
    args.reverse();
    let params = DISPPARAMS {
        rgvarg: args.as_mut_ptr(),
        cArgs: args.len() as u32,
        ..Default::default()
    };
    let mut value = VARIANT::default();
    unsafe {
        obj.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0x400, &mut id)?;
        obj.Invoke(
            id,
            &GUID::zeroed(),
            0x400,
            DISPATCH_METHOD | DISPATCH_PROPERTYGET,
            &params,
            Some(&mut value),
            None,
            None,
        )?;
    }
    Ok(value)
}
fn string(v: VARIANT) -> Option<String> {
    // SAFETY: check the discriminant and copy before VARIANT releases its BSTR.
    unsafe {
        let data = &v.Anonymous.Anonymous;
        (data.vt == VT_BSTR).then(|| data.Anonymous.bstrVal.to_string())
    }
}
fn apps() -> Result<Vec<Item>> {
    let shell = object("Shell.Application")?;
    let folder = IDispatch::try_from(&call(
        &shell,
        "NameSpace",
        &mut ["shell:AppsFolder".into()],
    )?)?;
    let items = IDispatch::try_from(&call(&folder, "Items", &mut [])?)?;
    let count = i32::try_from(&call(&items, "Count", &mut [])?)?;
    let mut out = Vec::new();
    for i in 0..count {
        let Ok(item) = call(&items, "Item", &mut [i.into()]).and_then(|v| IDispatch::try_from(&v))
        else {
            continue;
        };
        let Some(name) = call(&item, "Name", &mut []).ok().and_then(string) else {
            continue;
        };
        let Some(id) = call(&item, "Path", &mut []).ok().and_then(string) else {
            continue;
        };
        if !name.is_empty() && !id.is_empty() {
            let executable = call(
                &item,
                "ExtendedProperty",
                &mut ["System.Link.TargetParsingPath".into()],
            )
            .ok()
            .and_then(string)
            .filter(|p| Path::new(p).is_absolute() && p.to_ascii_lowercase().ends_with(".exe"));
            let mut entry =
                Entry::indexed(name, format!("shell:AppsFolder\\{id}"), true, executable);
            if id.contains('!') {
                let property = |key: &str| {
                    call(&item, "ExtendedProperty", &mut [key.into()])
                        .ok()
                        .and_then(string)
                };
                if let Some(root) = property("System.AppUserModel.PackageInstallPath")
                    && Path::new(&root).is_absolute()
                    && let Some(logo) = property("System.Tile.SmallLogoPath")
                    && !logo.is_empty()
                    && Path::new(&logo)
                        .components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
                {
                    std::sync::Arc::make_mut(&mut entry).logo = Some(Path::new(&root).join(logo));
                }
            }
            out.push(entry);
        }
    }
    let local = data_path("aliases.txt")
        .and_then(fs::read_to_string)
        .unwrap_or_default();
    apply_aliases(&mut out, &aliases(&local));
    Ok(out)
}
pub fn file(path: &Path) -> Option<Item> {
    let target = path.to_str()?;
    if !path.is_absolute() || target.contains(['\r', '\n', '\0']) {
        return None;
    }
    Some(Entry::indexed(
        path.file_name()?.to_str()?.into(),
        target.into(),
        false,
        None,
    ))
}

fn data_path(name: &str) -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(base).join("Keyra").join(name))
}

fn list_path() -> io::Result<PathBuf> {
    data_path("files.txt")
}

pub fn load_hyper() -> Option<bool> {
    fs::read_to_string(data_path("hyper.txt").ok()?)
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn save_hyper(enabled: bool) -> io::Result<()> {
    write_list(data_path("hyper.txt")?, enabled.to_string())
}

pub fn load() -> io::Result<Vec<Item>> {
    match fs::read_to_string(list_path()?) {
        Ok(data) => Ok(data
            .lines()
            .filter_map(|line| file(Path::new(line)))
            .collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

pub fn save(items: &[Item]) -> io::Result<()> {
    let path = list_path()?;
    let body = items
        .iter()
        .map(|item| item.target.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    write_list(path, body)
}

fn write_list(path: PathBuf, body: String) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, body)?;
    fs::rename(tmp, path)
}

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
pub struct Search {
    pub icons: Receiver<Vec<(String, Option<crate::ui::Icon>)>>,
    pub load_icons: Sender<(u32, Vec<Item>)>,
    pub resolve: Sender<OpenRequest>,
    pub resolved: Receiver<(OpenRequest, Option<usize>)>,
    pub inspect: Sender<Vec<Item>>,
    pub states: Receiver<Vec<(String, Status)>>,
    pub refresh: Sender<()>,
    pub results: Receiver<Vec<Item>>,
}
impl Search {
    pub fn new(window: usize) -> Self {
        let (load_icons, jobs) = mpsc::channel::<(u32, Vec<Item>)>();
        let (ready, icons) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("keyra-icons".into())
            .spawn(move || {
                use crate::ui::Icon;
                unsafe {
                    if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                        return;
                    }
                }
                while let Ok(batch) = jobs.recv() {
                    let (side, batch) = jobs.try_iter().last().unwrap_or(batch);
                    let mut result = Vec::new();
                    for item in batch {
                        let key = Icon::key(&item, side);
                        if !result.iter().any(|(k, _)| *k == key) {
                            result.push((key, Icon::load(&item, side)));
                        }
                    }
                    if ready.send(result).is_err() {
                        break;
                    }
                    unsafe {
                        PostMessageW(window as _, super::launcher::ICONS, 0, 0);
                    }
                }
                unsafe {
                    CoUninitialize();
                }
            });
        let (inspect, requests) = mpsc::channel::<Vec<Item>>();
        let (updates, states) = mpsc::channel();
        let (resolve, opens) = mpsc::channel::<OpenRequest>();
        let (done, resolved) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("keyra-documents".into())
            .spawn(move || unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                while let Ok(request) = opens.recv() {
                    let active = || {
                        !request.cancelled.load(std::sync::atomic::Ordering::Acquire)
                            && windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow()
                                as usize
                                == window
                    };
                    if !active() {
                        continue;
                    }
                    // Even a caption lookup enumerates other processes. Keep it off
                    // the keyboard thread, and never scan editor tabs for apps.
                    let find_window = || crate::app_window::find(&request.item).map(|h| h as usize);
                    let mut found = find_window();
                    if found.is_none() && !request.item.app && active() {
                        found =
                            crate::documents::Documents::scan().find(&request.item, Some(&active));
                        if found.is_none() && active() {
                            found = find_window();
                        }
                    }
                    if done.send((request, found)).is_err() {
                        break;
                    }
                    PostMessageW(window as _, super::launcher::RESOLVED, 0, 0);
                }
                CoUninitialize();
            });
        // Refresh only the visible batch; an empty batch suspends all polling.
        let _ = std::thread::Builder::new()
            .name("keyra-status".into())
            .spawn(move || {
                let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
                let mut batch: Vec<Item> = vec![];
                let mut previous = vec![];
                loop {
                    let request = if batch.is_empty() {
                        requests.recv().ok()
                    } else {
                        match requests.recv_timeout(Duration::from_secs(2)) {
                            Ok(items) => Some(items),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(_) => break,
                        }
                    };
                    if let Some(items) = request {
                        batch = items;
                        while let Ok(newer) = requests.recv_timeout(Duration::from_millis(45)) {
                            batch = newer;
                        }
                        previous.clear();
                        if batch.is_empty() {
                            continue;
                        }
                    } else if batch.is_empty() {
                        break;
                    }
                    let mut docs = None;
                    let values: Vec<_> = batch
                        .iter()
                        .map(|i| {
                            let mut state = status(i);
                            if com
                                && !i.app
                                && state == Status::Available
                                && docs
                                    .get_or_insert_with(crate::documents::Documents::scan)
                                    .find(i, None)
                                    .is_some()
                            {
                                state = Status::Open;
                            }
                            (i.target.clone(), state)
                        })
                        .collect();
                    if previous != values {
                        previous = values.clone();
                        if updates.send(values).is_err() {
                            break;
                        }
                        unsafe {
                            PostMessageW(window as _, super::launcher::STATUS, 0, 0);
                        }
                    }
                }
                if com {
                    unsafe {
                        CoUninitialize();
                    }
                }
            });
        let (refresh, rx) = mpsc::channel();
        let (tx, results) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("keyra-search".into())
            .spawn(move || {
                let notify = |update| {
                    if tx.send(update).is_ok() {
                        unsafe {
                            PostMessageW(window as _, super::launcher::RESULTS, 0, 0);
                        }
                    }
                };
                unsafe {
                    if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                        notify(vec![]);
                        return;
                    }
                }
                let mut refreshed = None::<Instant>;
                while rx.recv().is_ok() {
                    if refreshed.is_none_or(|at| at.elapsed() > Duration::from_secs(120)) {
                        if let Ok(entries) = apps()
                            && !entries.is_empty()
                        {
                            notify(entries);
                            refreshed = Some(Instant::now());
                        } else {
                            notify(vec![]);
                        }
                    }
                }
                unsafe {
                    CoUninitialize();
                }
            });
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

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }
    #[test]
    #[ignore = "desktop integration: refresh while launcher results stay unchanged"]
    fn verify_live_status() {
        let path =
            std::env::temp_dir().join(format!("keyra-status-{}-{}.txt", std::process::id(), now()));
        let item = file(&path).unwrap();
        let search = Search::new(0);
        search.inspect.send(vec![item]).unwrap();
        let state = || search.states.recv_timeout(Duration::from_secs(8)).unwrap()[0].1;
        assert_eq!(state(), Status::Missing);
        fs::File::create_new(&path).unwrap();
        let updated = state();
        fs::remove_file(&path).unwrap();
        assert_eq!(updated, Status::Available);
        assert_eq!(state(), Status::Missing);
        search.inspect.send(Vec::new()).unwrap();
    }
    #[test]
    fn moved_file_is_flagged_without_removing_the_entry() {
        let path = std::env::temp_dir().join(format!("keyra-{}-{}.txt", std::process::id(), now()));
        let moved = path.with_extension("moved.txt");
        let item = file(&path).unwrap();
        fs::File::create_new(&path).unwrap();
        let here = status(&item);
        fs::rename(&path, &moved).unwrap();
        let gone = status(&item);
        fs::remove_file(moved).unwrap();
        assert_eq!(here, Status::Available);
        assert_eq!(gone, Status::Missing);
    }
    #[test]
    #[ignore = "release benchmark; requires Windows Shell"]
    fn bench_launcher_rank() {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap() };
        let catalog = apps().unwrap();
        unsafe { CoUninitialize() };
        assert!(!catalog.is_empty());
        let mut usage = Usage::default();
        for app in catalog.iter().step_by(10) {
            usage.record(app, "");
        }
        let files: Vec<_> = (0..1000)
            .map(|i| file(Path::new(&format!(r"C:\Demo\Report {i}.pdf"))).unwrap())
            .collect();
        for list in [&files[..0], &files[..]] {
            println!("apps={} files={}", catalog.len(), list.len());
            for q in ["", "c", "ch", "chrome", "vs", "vsc", "zzzzzz", "report"] {
                let run = || std::hint::black_box(rank(&catalog, list, q, &usage)).len();
                let count = run();
                let mut samples = [0.; 101];
                for sample in &mut samples {
                    let start = Instant::now();
                    for _ in 0..10 {
                        run();
                    }
                    *sample = start.elapsed().as_secs_f64() * 1e5;
                }
                samples.sort_by(f64::total_cmp);
                println!(
                    "{q:?} hits={count} us/op median={:.2} p95={:.2}",
                    samples[50], samples[95]
                );
            }
        }
    }
    #[test]
    fn history_flushes_last_snapshot_on_close() {
        let path = std::env::temp_dir().join(format!(
            "keyra-history-{}-{}.tsv",
            std::process::id(),
            now()
        ));
        let mut usage = Usage::default();
        let item = Entry::indexed("Editor".into(), "editor".into(), true, None);
        let other = Entry::indexed("Removed".into(), "removed".into(), true, None);
        {
            let writer = HistoryWriter::start(path.clone()).unwrap();
            usage.record(&other, "rm");
            writer.save(&usage);
            for _ in 0..20 {
                usage.record(&item, "ed");
                writer.save(&usage);
            }
            usage.remove(&other.target);
            writer.save(&usage);
        }
        let body = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(body, usage.serialize());
        assert!(!body.contains("removed"));
        assert_eq!(Usage::parse(&body).serialize(), body);
    }

    #[test]
    fn ranks_exact_apps_and_filename_tokens() {
        let app = Entry::indexed("Visual Studio Code".into(), "".into(), true, None);
        let file = Entry::indexed("Project code notes.txt".into(), "".into(), false, None);
        let usage = Usage::default();
        assert_eq!(rank(std::slice::from_ref(&app), &[], "vsc", &usage), [app]);
        assert_eq!(
            rank(&[], std::slice::from_ref(&file), "notes project", &usage),
            [file]
        );
        assert!(super::file(Path::new("relative.txt")).is_none());
        assert!(super::file(Path::new("https://example.com")).is_none());
    }
    #[test]
    #[ignore = "requires a Windows shell"]
    fn local_catalog() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        }
        let a = apps().unwrap();
        println!(
            "apps={} notepad={}",
            a.len(),
            rank(&a, &[], "notepad", &Usage::default()).len()
        );
        assert!(!a.is_empty());
        unsafe {
            CoUninitialize();
        }
    }
}
