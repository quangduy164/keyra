//! Enumerate launchable apps through the Shell and combine them with
//! explicitly selected files. All COM objects stay on the background thread.
use nucleo_matcher::{Config, Matcher, Utf32Str};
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
    aliases: Vec<String>,
    pub name: String,
    pub target: String,
    pub app: bool,
    pub executable: Option<String>,
    pub logo: Option<PathBuf>,
}
pub type Item = std::sync::Arc<Entry>;

// Aliases can only refer to names in the enumerated application catalog.
// Resolve collisions by keyword: a local entry overrides a shipped one.
fn aliases(local: &str) -> BTreeMap<String, Vec<String>> {
    let mut names = BTreeMap::new();
    for line in include_str!("../../../config/aliases.txt")
        .lines()
        .chain(local.trim_start_matches('\u{feff}').lines())
    {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let Some((key, name)) = line.split_once('=') else {
            continue;
        };
        let key = fold(key.trim());
        if !key.is_empty() {
            names.insert(key, fold(name.trim()));
        }
    }
    let mut result = BTreeMap::<String, Vec<String>>::new();
    for (key, name) in names {
        if !name.is_empty() {
            result.entry(name).or_default().push(key);
        }
    }
    result
}

fn apply_aliases(apps: &mut [Item], by_name: &BTreeMap<String, Vec<String>>) {
    for app in apps {
        if let Some(keys) = by_name.get(&app.lower) {
            std::sync::Arc::make_mut(app).aliases = keys.clone();
        }
    }
}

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
            aliases: Vec::new(),
            target,
            app,
            executable,
            logo: None,
        })
    }
    fn score(
        &self,
        q: &str,
        needle: Utf32Str<'_>,
        matcher: &mut Matcher,
        buf: &mut Vec<char>,
        indices: &mut Vec<u32>,
    ) -> Option<(u8, i64)> {
        let lower = self.lower.as_str();
        let class = if lower == q {
            0
        } else if self.aliases.iter().any(|a| a == q) {
            1
        } else if lower.starts_with(q) || self.aliases.iter().any(|a| a.starts_with(q)) {
            2
        } else if self.app && self.initials.starts_with(q) {
            3
        } else if lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s.starts_with(q))
        {
            4
        } else if lower.contains(q) {
            5
        } else if q.contains(char::is_whitespace) && q.split_whitespace().all(|s| lower.contains(s))
        {
            6
        } else if needle.len() >= 2 {
            // A boundary bonus alone can favor "slow-long-key" over "Slack"
            // for "slk". Prefer compact matches even within long titles.
            indices.clear();
            let quality = matcher.fuzzy_indices(Utf32Str::new(lower, buf), needle, indices)?;
            let gaps = indices.last()? - indices.first()? + 1 - indices.len() as u32;
            return Some((7, i64::from(quality) - 2 * i64::from(gaps)));
        } else {
            return None;
        };
        Some((class, 0))
    }
}

type Counts = BTreeMap<String, (u64, f64)>;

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

    fn save(&self, usage: &Usage) {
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

#[derive(Default)]
pub struct Usage {
    global: Counts,
    queries: BTreeMap<String, Counts>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Usage {
    const WEEK: u64 = 7 * 24 * 3600;
    const LIMIT: usize = 512;

    // Three columns are the original global counts. Only completed searches
    // have a fourth column. A single atomic rename keeps the two in sync.
    fn parse(body: &str) -> Self {
        let mut usage = Self::default();
        for line in body.lines() {
            let mut fields = line.split('\t');
            let (Some(at), Some(score), Some(id)) = (
                fields.next().and_then(|s| s.parse().ok()),
                fields.next().and_then(|s| s.parse::<f64>().ok()),
                fields.next(),
            ) else {
                continue;
            };
            if !score.is_finite() || score <= 0. || id.is_empty() {
                continue;
            }
            match fields.next() {
                None => {
                    usage.global.insert(id.to_owned(), (at, score));
                }
                Some(q) if !q.is_empty() && fields.next().is_none() => {
                    usage
                        .queries
                        .entry(q.to_owned())
                        .or_default()
                        .insert(id.to_owned(), (at, score));
                }
                _ => {}
            }
        }
        usage.trim_history();
        usage
    }

    pub fn load() -> Self {
        data_path("usage.tsv")
            .and_then(fs::read_to_string)
            .map(|body| Self::parse(&body))
            .unwrap_or_default()
    }

    fn weight(counts: &Counts, item: &Item, time: u64) -> f64 {
        counts.get(&item.target).map_or(0., |&(at, score)| {
            score * 0.5_f64.powf(time.saturating_sub(at) as f64 / Self::WEEK as f64)
        })
    }
    fn increment(counts: &mut Counts, item: &Item, time: u64) {
        let score = Self::weight(counts, item, time) + 1.;
        counts.insert(item.target.clone(), (time, score));
    }
    fn add(&mut self, item: &Item, time: u64) {
        Self::increment(&mut self.global, item, time);
    }

    fn trim_history(&mut self) {
        let mut recent: Vec<_> = self
            .queries
            .iter()
            .flat_map(|(q, counts)| counts.iter().map(move |(id, (at, _))| (*at, q, id)))
            .collect();
        if recent.len() <= Self::LIMIT {
            return;
        }
        recent.sort_unstable();
        let remove: Vec<_> = recent
            .iter()
            .take(recent.len() - Self::LIMIT)
            .map(|(_, q, id)| ((*q).clone(), (*id).clone()))
            .collect();
        for (q, id) in remove {
            if let Some(counts) = self.queries.get_mut(&q) {
                counts.remove(&id);
            }
        }
        self.queries.retain(|_, c| !c.is_empty());
    }

    fn remove(&mut self, target: &str) {
        self.global.remove(target);
        self.queries.retain(|_, counts| {
            counts.remove(target);
            !counts.is_empty()
        });
    }
    pub fn forget(&mut self, target: &str, history: &HistoryWriter) {
        self.remove(target);
        history.save(self);
    }
    fn learn(&mut self, item: &Item, query: &str, time: u64) {
        self.add(item, time);
        let q = fold(query.trim());
        if !q.is_empty() && !q.contains(['\n', '\r', '\t']) {
            Self::increment(self.queries.entry(q).or_default(), item, time);
            self.trim_history();
        }
    }
    pub fn record(&mut self, item: &Item, query: &str, history: &HistoryWriter) {
        if item.target.contains(['\n', '\r', '\t']) {
            return;
        }
        self.learn(item, query, now());
        history.save(self);
    }
    fn serialize(&self) -> String {
        use std::fmt::Write;
        let mut body = String::new();
        for (id, (at, score)) in &self.global {
            let _ = writeln!(body, "{at}\t{score}\t{id}");
        }
        for (q, counts) in &self.queries {
            for (id, (at, score)) in counts {
                let _ = writeln!(body, "{at}\t{score}\t{id}\t{q}");
            }
        }
        body
    }
}

// Reuse Nucleo's scoring workspace across keystrokes. Both inputs already
// use Keyra's Vietnamese folding, so Nucleo must not normalize them again.
thread_local! {
    static MATCHER: std::cell::RefCell<Matcher> = std::cell::RefCell::new({
        let mut config = Config::DEFAULT;
        config.normalize = false;
        config.ignore_case = false;
        config.prefer_prefix = true;
        Matcher::new(config)
    });
}

pub fn rank(apps: &[Item], files: &[Item], query: &str, usage: &Usage) -> Vec<Item> {
    let query = query.trim();
    let q = fold(query);
    let time = now();
    let learned = usage.queries.get(&q);
    let mut buf = Vec::new();
    let needle = Utf32Str::new(&q, &mut buf);
    let mut scratch = Vec::new();
    let mut indices = Vec::new();
    let mut rows: Vec<_> = MATCHER.with_borrow_mut(|matcher| {
        apps.iter()
            .chain(files)
            .filter_map(|item| {
                item.score(&q, needle, matcher, &mut scratch, &mut indices)
                    .map(|s| (s, item))
            })
            .collect()
    });
    rows.sort_by_cached_key(|&((class, quality), i)| {
        let weight = Usage::weight(&usage.global, i, time);
        let affinity = learned.map_or(0., |counts| Usage::weight(counts, i, time));
        // One accidental selection cannot displace a stronger match. Repeated
        // choices may cross match classes but never outrank an exact name.
        let promoted = affinity >= 1.25;
        (
            if class <= 1 {
                class
            } else if promoted {
                2
            } else {
                class + 1
            },
            class == 0 && i.name.to_lowercase() != query.to_lowercase(),
            Reverse((affinity * 10000.) as u64),
            class,
            Reverse(quality),
            Reverse((weight * 10000.) as u64),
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
                    let found =
                        crate::documents::Documents::scan().find(&request.item, Some(&active));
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
            usage.add(app, now());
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
    fn vietnamese_file_history_preserves_exact_names() {
        let files = [r"D:\Đề án mới.txt", r"D:\De an moi.txt"].map(|p| file(Path::new(p)).unwrap());
        let mut usage = Usage::default();
        usage.add(&files[0], now());
        assert_eq!(rank(&[], &files, "de an", &usage)[0], files[0]);
        assert_eq!(rank(&[], &files, "de an moi.txt", &usage)[0], files[1]);
        assert_eq!(fold("ĐƯỜNG lối"), "duong loi");
    }
    #[test]
    fn usage_breaks_ties_but_never_promotes_a_later_word_over_a_name_prefix() {
        let apps = ["Character Map", "ChatGPT", "Google Chrome", "Chat"]
            .map(|name| Entry::indexed(name.into(), name.into(), true, None));
        let mut usage = Usage::default();
        let time = now();
        usage.add(&apps[2], time - 100);
        usage.add(&apps[2], time - 50);
        usage.add(&apps[1], time);
        assert_eq!(rank(&apps, &[], "", &usage)[0], apps[2]);
        for query in ["c", "ch", " CH "] {
            let rows = rank(&apps, &[], query, &usage);
            assert_eq!(rows[0], apps[1]);
            assert_eq!(rows.last(), Some(&apps[2]));
        }
        assert_eq!(rank(&apps, &[], "chat", &usage)[0], apps[3]);
        assert_eq!(rank(&apps, &[], "chr", &usage)[0], apps[2]);
    }
    #[test]
    fn old_favorites_fade_and_bad_rows_do_not_break_history() {
        let time = now();
        let usage = Usage::parse(&format!(
            "broken\n{}\t8\tOld\n{time}\t1\tNew\n0\tNaN\tBad",
            time - 4 * Usage::WEEK
        ));
        let apps = ["Old", "New"].map(|name| Entry::indexed(name.into(), name.into(), true, None));
        assert_eq!(usage.global.len(), 2);
        assert_eq!(rank(&apps, &[], "", &usage)[0], apps[1]);
    }
    #[test]
    fn vs_code_and_leading_initials_beat_visual_studio_tools() {
        let mut apps = [
            "Visual Studio Code",
            "Visual Studio 2022",
            "Visual Studio Installer",
            "Developer PowerShell for VS 2022",
            "Developer Command Prompt for VS 2022",
            "x64 Native Tools Command Prompt for VS 2022",
            "x86 Native Tools Command Prompt for VS 2022",
        ]
        .map(|name| Entry::indexed(name.into(), name.into(), true, None));
        let mut usage = Usage::default();
        apply_aliases(&mut apps, &aliases(""));
        for app in &apps[1..] {
            usage.add(app, now());
        }
        for q in ["vs", "VSC", "vs code", "vscode"] {
            assert_eq!(rank(&apps, &[], q, &usage)[0], apps[0], "{q}");
        }
        let rows = rank(&apps, &[], "vs", &usage);
        assert_eq!(rows[..3], apps[..3]);
        assert_eq!(rank(&apps, &[], "vs 2022", &usage)[0], apps[3]);
    }
    #[test]
    fn local_alias_overrides_defaults_without_changing_other_queries() {
        let mut apps = ["Visual Studio Code", "Visual Studio 2022", "Google Chrome"]
            .map(|name| Entry::indexed(name.into(), name.into(), true, None));
        apply_aliases(
            &mut apps,
            &aliases(" VS =Visual Studio 2022\ngc=Google Chrome\ninvalid"),
        );
        let usage = Usage::default();
        for (query, i) in [("vs", 1), ("vsc", 0), ("gc", 2)] {
            assert_eq!(rank(&apps, &[], query, &usage)[0], apps[i]);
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
            usage.record(&other, "rm", &writer);
            for _ in 0..20 {
                usage.record(&item, "ed", &writer);
            }
            usage.forget(&other.target, &writer);
        }
        let body = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(body, usage.serialize());
        assert!(!body.contains("removed"));
        assert!(Usage::parse(&body).queries["ed"]["editor"].1 > 19.);
    }

    #[test]
    fn query_learning_survives_reload_without_overriding_exact_names() {
        let apps = ["ChatGPT", "Google Chrome", "Chat"]
            .map(|name| Entry::indexed(name.into(), name.into(), true, None));
        let mut usage = Usage::default();
        let time = now();
        for _ in 0..10 {
            usage.learn(&apps[0], "chatgpt", time);
        }
        usage.learn(&apps[1], " CH ", time);
        assert_eq!(rank(&apps, &[], "ch", &usage)[0], apps[0]);
        usage.learn(&apps[1], "ch", time);
        usage.learn(&apps[0], "chat", time);
        usage.learn(&apps[0], "chat", time);
        let saved = usage.serialize();
        let restored = Usage::parse(&saved);
        assert_eq!(rank(&apps, &[], "ch", &restored)[0], apps[1]);
        assert_eq!(rank(&apps, &[], "c", &restored)[0], apps[0]);
        assert_eq!(rank(&apps, &[], "chat", &restored)[0], apps[2]);
        assert_eq!(rank(&apps, &[], "", &restored)[0], apps[0]);
    }
    #[test]
    fn closer_fuzzy_matches_win_and_forgotten_files_lose_their_history() {
        let files = [r"C:\slow-long-key.txt", r"C:\Slack.txt"].map(|p| file(Path::new(p)).unwrap());
        let mut usage = Usage::default();
        assert_eq!(rank(&[], &files, "slk", &usage)[0], files[1]);
        usage.learn(&files[0], "slk", now());
        usage.learn(&files[0], "slk", now());
        assert_eq!(rank(&[], &files, "slk", &usage)[0], files[0]);
        usage.remove(&files[0].target);
        assert!(usage.serialize().is_empty());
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
