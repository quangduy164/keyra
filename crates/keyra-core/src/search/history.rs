use super::*;

type Counts = BTreeMap<String, (u64, f64)>;

#[derive(Default)]
pub struct Usage {
    pub(super) global: Counts,
    pub(super) queries: BTreeMap<String, Counts>,
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Usage {
    pub(super) const WEEK: u64 = 7 * 24 * 3600;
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

    pub(super) fn weight(counts: &Counts, item: &Item, time: u64) -> f64 {
        counts.get(&item.target).map_or(0., |&(at, score)| {
            score * 0.5_f64.powf(time.saturating_sub(at) as f64 / Self::WEEK as f64)
        })
    }
    fn increment(counts: &mut Counts, item: &Item, time: u64) {
        let score = Self::weight(counts, item, time) + 1.;
        counts.insert(item.target.clone(), (time, score));
    }
    pub(super) fn add(&mut self, item: &Item, time: u64) {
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
    pub(super) fn learn(&mut self, item: &Item, query: &str, time: u64) {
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
