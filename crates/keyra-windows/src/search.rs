//! Enumerate launchable apps through the Shell and combine them with
//! explicitly selected files. All COM objects stay on the background thread.
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::System::{Com::*, Variant::*},
    core::{GUID, PCWSTR, Result},
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    lower: String,
    initials: String,
    pub name: String,
    pub target: String,
    pub app: bool,
    pub executable: Option<String>,
}
pub type Item = std::sync::Arc<Entry>;

fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| {
            Some(match c {
                'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ'
                | 'ấ' | 'ẩ' | 'ẫ' | 'ậ' => 'a',
                'đ' => 'd',
                'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => {
                    'e'
                }
                'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
                'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ'
                | 'ớ' | 'ở' | 'ỡ' | 'ợ' => 'o',
                'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => {
                    'u'
                }
                'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
                '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0303}' | '\u{0306}' | '\u{0309}'
                | '\u{031b}' | '\u{0323}' => return None,
                other => other,
            })
        })
        .collect()
}

impl Entry {
    fn indexed(name: String, target: String, app: bool, executable: Option<String>) -> Item {
        let lower = fold(&name);
        let initials = if app {
            lower
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .collect()
        } else {
            String::new()
        };
        Item::new(Self {
            name,
            lower,
            initials,
            target,
            app,
            executable,
        })
    }
    fn score(&self, q: &str) -> Option<u8> {
        let lower = self.lower.as_str();
        let score = if lower == q {
            0
        } else if lower.starts_with(q) {
            1
        } else if lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s.starts_with(q))
        {
            2
        } else if lower.contains(q) {
            3
        } else if q.contains(char::is_whitespace) && q.split_whitespace().all(|s| lower.contains(s))
        {
            4
        } else if self.app && self.initials.starts_with(q) {
            5
        } else if self.app && q.chars().count() >= 2 {
            let mut chars = lower.chars();
            if !q.chars().all(|ch| chars.any(|c| c == ch)) {
                return None;
            }
            6
        } else {
            return None;
        };
        Some(score)
    }
}
// One decaying count per app ID or explicitly selected file.
#[derive(Default)]
pub struct Usage(BTreeMap<String, (u64, f64)>);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Usage {
    const WEEK: u64 = 7 * 24 * 3600;

    fn parse(body: &str) -> Self {
        Self(
            body.lines()
                .filter_map(|line| {
                    let mut parts = line.splitn(3, '\t');
                    let at = parts.next()?.parse().ok()?;
                    let score = parts.next()?.parse::<f64>().ok()?;
                    let id = parts.next()?;
                    (score.is_finite() && score > 0. && !id.is_empty())
                        .then(|| (id.to_owned(), (at, score)))
                })
                .collect(),
        )
    }
    pub fn load() -> Self {
        list_path()
            .and_then(|p| fs::read_to_string(p.with_file_name("usage.tsv")))
            .map(|body| Self::parse(&body))
            .unwrap_or_default()
    }
    fn weight(&self, item: &Item, time: u64) -> f64 {
        self.0.get(&item.target).map_or(0., |&(at, score)| {
            score * 0.5_f64.powf(time.saturating_sub(at) as f64 / Self::WEEK as f64)
        })
    }
    pub fn label(&self, item: &Item) -> &'static str {
        let score = self.weight(item, now());
        if score >= 1.5 {
            "Hay dùng"
        } else if score >= 0.25 {
            "Gần đây"
        } else if !item.app {
            ""
        } else {
            "Ứng dụng"
        }
    }
    fn add(&mut self, item: &Item, time: u64) {
        let score = self.weight(item, time) + 1.;
        self.0.insert(item.target.clone(), (time, score));
    }
    pub fn forget(&mut self, target: &str) {
        if self.0.remove(target).is_some() {
            self.persist();
        }
    }
    pub fn record(&mut self, item: &Item) {
        if item.target.contains(['\n', '\r', '\t']) {
            return;
        }
        self.add(item, now());
        self.persist();
    }
    fn persist(&self) {
        let body = self
            .0
            .iter()
            .map(|(id, (at, score))| format!("{at}\t{score}\t{id}\n"))
            .collect::<String>();
        if let Ok(path) = list_path() {
            let _ = write_list(path.with_file_name("usage.tsv"), body);
        }
    }
}

pub fn rank(apps: &[Item], files: &[Item], query: &str, usage: &Usage) -> Vec<Item> {
    let query = query.trim();
    let q = fold(query);
    let time = now();
    let mut rows: Vec<_> = apps
        .iter()
        .chain(files)
        .filter_map(|item| item.score(&q).map(|s| (s, item)))
        .collect();
    rows.sort_by_cached_key(|(s, i)| {
        let weight = usage.weight(i, time);
        // A used word prefix ("ch" in Google Chrome) competes with name
        // prefixes, but never outranks a full name or promotes a weak fuzzy hit.
        let tier = if *s == 2 && weight >= 0.25 { 1 } else { *s };
        (
            tier,
            *s == 0 && i.name.to_lowercase() != query.to_lowercase(),
            Reverse((weight * 10000.) as u64),
            *s,
            !i.app,
            if q.is_empty() { 0 } else { i.name.len() },
            i.lower.as_str(),
        )
    });
    rows.into_iter().map(|(_, i)| i.clone()).collect()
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
            out.push(Entry::indexed(
                name,
                format!("shell:AppsFolder\\{id}"),
                true,
                executable,
            ));
        }
    }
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

fn list_path() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(base).join("Keyra").join("files.txt"))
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

pub struct Search {
    pub inspect: Sender<Vec<Item>>,
    pub states: Receiver<Vec<(String, Status)>>,
    pub refresh: Sender<()>,
    pub results: Receiver<Vec<Item>>,
}
impl Search {
    pub fn new(window: usize) -> Self {
        let (inspect, requests) = mpsc::channel::<Vec<Item>>();
        let (updates, states) = mpsc::channel();
        // Never check disk paths or inspect other processes in the paint callback.
        let _ = std::thread::Builder::new()
            .name("keyra-status".into())
            .spawn(move || {
                while let Ok(mut batch) = requests.recv() {
                    while let Ok(newer) = requests.recv_timeout(Duration::from_millis(45)) {
                        batch = newer;
                    }
                    if batch.is_empty() {
                        continue;
                    }
                    let values = batch
                        .iter()
                        .map(|i| (i.target.clone(), status(i)))
                        .collect();
                    if updates.send(values).is_err() {
                        break;
                    }
                    unsafe {
                        PostMessageW(window as _, super::launcher::STATUS, 0, 0);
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
            refresh,
            results,
            inspect,
            states,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            usage.add(app, now());
        }
        let files: Vec<_> = (0..1000)
            .map(|i| file(Path::new(&format!(r"C:\Demo\Report {i}.pdf"))).unwrap())
            .collect();
        for list in [&files[..0], &files[..]] {
            println!("apps={} files={}", catalog.len(), list.len());
            for q in ["", "c", "ch", "chrome", "vsc", "zzzzzz", "report"] {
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
    fn vietnamese_file_history_preserves_exact_names() {
        let files = [r"D:\Đề án mới.txt", r"D:\De an moi.txt"].map(|p| file(Path::new(p)).unwrap());
        let mut usage = Usage::default();
        usage.add(&files[0], now());
        assert_eq!(rank(&[], &files, "de an", &usage)[0], files[0]);
        assert_eq!(rank(&[], &files, "de an moi.txt", &usage)[0], files[1]);
        assert_eq!(fold("ĐƯỜNG lối"), "duong loi");
    }
    #[test]
    fn frequent_apps_win_short_queries_but_not_exact_names() {
        let apps = ["Calculator", "Chrome", "Google Chrome"]
            .map(|name| Entry::indexed(name.into(), name.into(), true, None));
        let mut usage = Usage::default();
        let time = now();
        usage.add(&apps[2], time - 100);
        usage.add(&apps[2], time - 50);
        usage.add(&apps[1], time);
        for query in ["", "c", "ch"] {
            assert_eq!(rank(&apps, &[], query, &usage)[0], apps[2]);
        }
        assert_eq!(rank(&apps, &[], "Chrome", &usage)[0], apps[1]);
        assert_eq!(rank(&apps, &[], "calc", &usage), apps[..1]);
    }
    #[test]
    fn old_favorites_fade_and_bad_rows_do_not_break_history() {
        let time = now();
        let usage = Usage::parse(&format!(
            "broken\n{}\t8\tOld\n{time}\t1\tNew\n0\tNaN\tBad",
            time - 4 * Usage::WEEK
        ));
        let apps = ["Old", "New"].map(|name| Entry::indexed(name.into(), name.into(), true, None));
        assert_eq!(usage.0.len(), 2);
        assert_eq!(rank(&apps, &[], "", &usage)[0], apps[1]);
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
