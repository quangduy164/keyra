//! Platform-independent search index, ranking and history.
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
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
pub fn aliases(local: &str) -> BTreeMap<String, Vec<String>> {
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

pub fn apply_aliases(apps: &mut [Item], by_name: &BTreeMap<String, Vec<String>>) {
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
    pub fn indexed(name: String, target: String, app: bool, executable: Option<String>) -> Item {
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
    pub fn parse(body: &str) -> Self {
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

    pub fn remove(&mut self, target: &str) {
        self.global.remove(target);
        self.queries.retain(|_, counts| {
            counts.remove(target);
            !counts.is_empty()
        });
    }
    fn learn(&mut self, item: &Item, query: &str, time: u64) {
        self.add(item, time);
        let q = fold(query.trim());
        if !q.is_empty() && !q.contains(['\n', '\r', '\t']) {
            Self::increment(self.queries.entry(q).or_default(), item, time);
            self.trim_history();
        }
    }
    pub fn record(&mut self, item: &Item, query: &str) {
        if item.target.contains(['\n', '\r', '\t']) {
            return;
        }
        self.learn(item, query, now());
    }
    pub fn serialize(&self) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vietnamese_file_history_preserves_exact_names() {
        let files = [r"D:\Đề án mới.txt", r"D:\De an moi.txt"]
            .map(|p| Entry::indexed(p.rsplit('\\').next().unwrap().into(), p.into(), false, None));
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
        let files = [r"C:\slow-long-key.txt", r"C:\Slack.txt"]
            .map(|p| Entry::indexed(p.rsplit('\\').next().unwrap().into(), p.into(), false, None));
        let mut usage = Usage::default();
        assert_eq!(rank(&[], &files, "slk", &usage)[0], files[1]);
        usage.learn(&files[0], "slk", now());
        usage.learn(&files[0], "slk", now());
        assert_eq!(rank(&[], &files, "slk", &usage)[0], files[0]);
        usage.remove(&files[0].target);
        assert!(usage.serialize().is_empty());
    }
}
