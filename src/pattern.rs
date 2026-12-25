//! Patterns with `*` and `?` for names of variables and files.

use std::str::FromStr;

/// Matches a whole name. `*` stands for any number of characters and `?` for
/// one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(Vec<char>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("use a name, with * and ? as wildcards and without a /")]
pub struct InvalidPattern;

impl FromStr for Pattern {
    type Err = InvalidPattern;

    fn from_str(text: &str) -> Result<Self, InvalidPattern> {
        if text.is_empty() || text.contains(['/', '\\']) {
            return Err(InvalidPattern);
        }
        Ok(Self(text.chars().collect()))
    }
}

impl Pattern {
    /// Tells whether `name` matches, in time proportional to the product of
    /// both lengths at worst.
    pub fn matches(&self, name: &str) -> bool {
        let name: Vec<char> = name.chars().collect();
        let (mut at_pattern, mut at_name) = (0, 0);
        let mut retry = None;
        while at_name < name.len() {
            match self.0.get(at_pattern) {
                Some('*') => {
                    retry = Some((at_pattern + 1, at_name));
                    at_pattern += 1;
                }
                Some(expected) if *expected == '?' || *expected == name[at_name] => {
                    at_pattern += 1;
                    at_name += 1;
                }
                _ => {
                    let Some((after_star, start)) = retry else {
                        return false;
                    };
                    retry = Some((after_star, start + 1));
                    at_pattern = after_star;
                    at_name = start + 1;
                }
            }
        }
        self.0[at_pattern..].iter().all(|expected| *expected == '*')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, name: &str) -> bool {
        pattern.parse::<Pattern>().unwrap().matches(name)
    }

    #[test]
    fn matches_whole_names() {
        for (pattern, name, expected) in [
            ("A", "A", true),
            ("A", "AB", false),
            ("A*", "A", true),
            ("*_KEY", "API_KEY", true),
            ("*_KEY", "API_KEYS", false),
            ("A*B*C", "AXBXBC", true),
            ("A?C", "ABC", true),
            ("A?C", "AC", false),
            ("a", "A", false),
        ] {
            assert_eq!(matches(pattern, name), expected, "{pattern} {name}");
        }
    }

    #[test]
    fn stays_fast_with_many_wildcards() {
        assert!(!matches(&"*a".repeat(50), &"a".repeat(49)));
    }

    #[test]
    fn refuses_paths_and_nothing() {
        assert_eq!("".parse::<Pattern>(), Err(InvalidPattern));
        assert_eq!("a/b".parse::<Pattern>(), Err(InvalidPattern));
    }
}
