//! Prefix-free home-row labels. A frequent target can keep a single key
//! even if the last few keys need a second letter.
const KEYS: &[u8] = b"ASDFJKLQWERUIOZXCVNM";
pub const LIMIT: usize = KEYS.len() * KEYS.len();

pub fn labels(count: usize) -> Vec<String> {
    let n = KEYS.len();
    let count = count.min(LIMIT);
    let singles = n - count.saturating_sub(n).div_ceil(n - 1);
    (0..count)
        .map(|i| {
            if i < singles {
                return char::from(KEYS[i]).to_string();
            }
            let j = i - singles;
            format!("{}{}", KEYS[singles + j / n] as char, KEYS[j % n] as char)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_target_is_reachable_without_premature_selection() {
        for count in 0..=LIMIT {
            let mut codes = labels(count);
            assert_eq!(codes.len(), count);
            codes.sort();
            assert!(codes.windows(2).all(|pair| !pair[1].starts_with(&pair[0])));
        }
    }
}
