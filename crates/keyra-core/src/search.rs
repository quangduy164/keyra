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

mod aliases;
mod history;
mod ranking;
#[cfg(test)]
mod tests;
pub use aliases::{aliases, apply_aliases};
pub use history::Usage;
use history::now;
pub use ranking::rank;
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
}
