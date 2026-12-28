use super::*;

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

    pub(super) fn start(path: PathBuf) -> io::Result<Self> {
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

pub(super) fn data_path(name: &str) -> io::Result<PathBuf> {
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

pub fn load_keys() -> Option<String> {
    fs::read_to_string(data_path("keys.txt").ok()?).ok()
}

pub fn save_keys(body: String) -> io::Result<()> {
    write_list(data_path("keys.txt")?, body)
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
