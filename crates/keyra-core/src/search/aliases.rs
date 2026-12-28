use super::*;

// Aliases can only refer to names in the enumerated application catalog.
// Resolve collisions by keyword: a local entry overrides a shipped one.
pub fn aliases(local: &str) -> BTreeMap<String, Vec<String>> {
    let mut names = BTreeMap::new();
    for line in include_str!("../../../../config/aliases.txt")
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
