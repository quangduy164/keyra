use super::*;

impl Entry {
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
