use crate::Result;
use gtk::{gio, glib, prelude::*};
use keyra_core::search::{Entry, Item, Usage, aliases, apply_aliases, rank};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub type Window = (u64, Option<String>, String);

pub struct Catalog {
    root: PathBuf,
    pub apps: BTreeMap<String, gio::AppInfo>,
    index: Vec<Item>,
    pub files: Vec<Item>,
    usage: Usage,
    pub windows: Vec<Window>,
}

fn read(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        data => Ok(data?),
    }
}

fn history(root: &Path) -> Result<Usage> {
    let path = root.join("usage.tsv");
    if path.try_exists()? {
        return Ok(Usage::parse(&read(&path)?));
    }
    // Preview 3 used {query: {target: [score, timestamp]}}.
    type Legacy = BTreeMap<String, serde_json::Value>;
    let mut data = String::new();
    let old = read(&root.join("usage.json"))?;
    for (query, entries) in serde_json::from_str::<Legacy>(&old).unwrap_or_default() {
        let Some(entries) = entries.as_object() else {
            continue;
        };
        for (key, pair) in entries {
            if key.contains(['\t', '\n', '\r']) || query.contains(['\t', '\n', '\r']) {
                continue;
            }
            if let (Some(score), Some(at)) = (pair[0].as_f64(), pair[1].as_f64()) {
                data.push_str(&format!("{}\t{score}\t{key}", at as u64));
                if !query.is_empty() {
                    data.push('\t');
                    data.push_str(&query)
                }
                data.push('\n');
            }
        }
    }
    Ok(Usage::parse(&data))
}

impl Catalog {
    pub fn load(root: PathBuf) -> Result<Self> {
        let apps: BTreeMap<_, _> = gio::AppInfo::all()
            .into_iter()
            .filter(|a| a.should_show())
            .filter_map(|a| Some((a.id()?.to_string(), a)))
            .collect();
        let mut index: Vec<_> = apps
            .iter()
            .map(|(id, a)| Entry::indexed(a.display_name().into(), id.clone(), true, None))
            .collect();
        apply_aliases(&mut index, &aliases(&read(&root.join("aliases.txt"))?));
        let mut catalog = Self {
            usage: history(&root)?,
            root,
            apps,
            index,
            files: vec![],
            windows: vec![],
        };
        let files = read(&catalog.root.join("files.txt"))?;
        for path in files.trim_start_matches('\u{feff}').lines() {
            catalog.add(path);
        }
        Ok(catalog)
    }
    pub fn add(&mut self, key: &str) {
        if key.contains(['\n', '\r', '\0']) || self.files.iter().any(|i| i.target == key) {
            return;
        }
        if let Some(name) = Path::new(key).file_name().and_then(|s| s.to_str()) {
            self.files
                .push(Entry::indexed(name.into(), key.into(), false, None));
        }
    }
    pub fn search(&self, query: &str, manage: bool) -> Vec<Item> {
        let mut rows = rank(
            if manage { &[] } else { &self.index },
            &self.files,
            query,
            &self.usage,
        );
        if !manage {
            rows.truncate(60)
        }
        rows
    }
    fn save(&self, name: &str, data: &str) -> Result {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.root)?;
        glib::file_set_contents(self.root.join(name), data.as_bytes())?;
        Ok(())
    }
    pub fn save_files(&self) -> Result {
        self.save(
            "files.txt",
            &self
                .files
                .iter()
                .map(|i| i.target.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    pub fn remove(&mut self, key: &str) -> Result {
        self.files.retain(|i| i.target != key);
        self.save_files()?;
        self.usage.remove(key);
        self.save("usage.tsv", &self.usage.serialize())
    }
    pub fn record(&mut self, item: &Item, query: &str) -> Result {
        self.usage.record(item, query);
        self.save("usage.tsv", &self.usage.serialize())
    }
    pub fn running(&self, item: &Item) -> Option<u64> {
        if item.app {
            return self
                .windows
                .iter()
                .find(|(_, app, _)| app.as_ref() == Some(&item.target))
                .map(|w| w.0);
        }
        let matches = |title: &str, name: &str| {
            title.strip_prefix(name).is_some_and(|s| {
                s.is_empty() || [" — ", " - ", " – "].iter().any(|d| s.starts_with(d))
            })
        };
        if let Some(w) = self.windows.iter().find(|w| matches(&w.2, &item.target)) {
            return Some(w.0);
        }
        let mut hits = self.windows.iter().filter(|w| matches(&w.2, &item.name));
        let id = hits.next()?.0;
        (hits.next().is_none() && self.files.iter().filter(|f| f.name == item.name).count() == 1)
            .then_some(id)
    }
}

#[test]
fn import_history_and_aliases() {
    let tmp = tempfile::tempdir().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let legacy = serde_json::json!({"ch":{"chrome":[3,now]}});
    fs::write(tmp.path().join("usage.json"), legacy.to_string()).unwrap();
    let mut usage = history(tmp.path()).unwrap();
    let mut apps = vec![
        Entry::indexed("Google Chrome".into(), "chrome".into(), true, None),
        Entry::indexed("ChatGPT".into(), "chat".into(), true, None),
        Entry::indexed("Visual Studio Code".into(), "code".into(), true, None),
        Entry::indexed("Visual Studio".into(), "vs".into(), true, None),
    ];
    apply_aliases(&mut apps, &aliases("gc=Google Chrome"));
    for (query, key) in [
        ("ch", "chrome"),
        ("vs", "code"),
        ("gc", "chrome"),
        ("chat", "chat"),
    ] {
        assert_eq!(rank(&apps, &[], query, &usage)[0].target, key);
    }
    usage.remove("chrome");
    assert_eq!(rank(&apps, &[], "ch", &usage)[0].target, "chat");
}
