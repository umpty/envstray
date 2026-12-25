//! Files of `NAME=value` lines.
//!
//! The loaders do not agree on this format. This reader follows what most of
//! them do, which `docs/env-files.md` shows. It keeps names and line numbers
//! only: a value never leaves this module, and neither does the text of a line
//! that it does not understand, because that may be a part of a value. A part of
//! a value can also look like a name. [`EnvFile::used`] and the entries that are
//! doubtful may be that, so nobody may see them unless another file has the name.

use std::collections::HashMap;

use crate::read::is_name;
use crate::source::Source;

/// Begin the first and the last line of a key in text form.
const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";

/// What a file says about names.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct EnvFile {
    /// Names that are given a value, which may be empty.
    pub entries: Vec<Entry>,
    /// Names in a line such as `# NAME=value`.
    pub commented: Vec<Entry>,
    /// What follows a `$` in values, as in `URL=http://$HOST`. In a password it
    /// is a part of the password.
    pub used: Vec<Entry>,
    /// Lines that are neither an assignment nor a comment.
    pub unclear: Vec<u32>,
    /// Lines with a value that begins with a quote and never ends. Some loaders
    /// take the rest of the file for the value, and some refuse the file.
    pub open: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub line: u32,
    /// Whether it may be a part of a value instead of a name.
    pub is_doubtful: bool,
    /// Whether the file gives the name another value before.
    pub is_changed: bool,
}

/// How far the next lines can be trusted to be lines of their own.
#[derive(Debug, Default)]
struct Doubt {
    /// Something above was opened and never closed, so all of it may be a value.
    is_lasting: bool,
    /// The line above goes on, or is none that can be understood.
    is_next: bool,
}

/// Reads the names in an env file.
pub fn parse(source: &Source) -> EnvFile {
    let mut file = EnvFile::default();
    let mut doubt = Doubt::default();
    let mut values: HashMap<&str, &str> = HashMap::new();
    let text = source.text();
    let last_end = text.rfind(END).unwrap_or_default();
    let mut at = 0;
    while at < text.len() {
        let end = end_of_line(text, at);
        let line = source.line(at);
        let mut next = end;
        let content = text[at..end].trim();
        if content.is_empty() {
            at = end + 1;
            continue;
        }
        let is_after = std::mem::take(&mut doubt.is_next);
        if let Some(comment) = content.strip_prefix('#') {
            let comment = comment.trim_start_matches('#').trim_start();
            if let Some((name, _)) = assignment(comment)
                && crate::read::is_loud_name(name)
            {
                file.commented.push(Entry {
                    name: name.to_owned(),
                    line,
                    is_doubtful: false,
                    is_changed: false,
                });
            }
        } else if content.starts_with(BEGIN) {
            file.unclear.push(line);
            let last = if at < last_end {
                text[at..].find(END)
            } else {
                None
            };
            match last {
                Some(length) => next = end_of_line(text, at + length),
                None => doubt.is_lasting = true,
            }
        } else if let Some((name, value)) = assignment(content) {
            let start = value.as_ptr() as usize - text.as_ptr() as usize;
            let value = Value::read(text, start, end, last_end, doubt.is_lasting);
            next = value.end;
            let looks_encoded = looks_encoded(name, value.text);
            let plain = without_comment(value.text);
            let before = values.insert(name, plain);
            file.entries.push(Entry {
                name: name.to_owned(),
                line,
                is_doubtful: doubt.is_lasting || is_after || looks_encoded,
                is_changed: before.is_some_and(|before| before != plain)
                    && !used_names(plain).any(|(_, used)| used == name),
            });
            if value.is_open {
                file.open.push(line);
            }
            if value.is_expanded {
                file.used
                    .extend(used_names(value.text).map(|(at, name)| Entry {
                        name: name.to_owned(),
                        line: source.line(start + at),
                        is_doubtful: true,
                        is_changed: false,
                    }));
            }
            doubt.is_lasting |= value.is_open || value.is_unfinished;
            doubt.is_next = value.text.ends_with('\\') || is_after && looks_encoded;
        } else {
            let name = content.strip_prefix("export ").unwrap_or(content).trim();
            // `NAME` alone passes a variable on, in Docker and Compose.
            if crate::read::is_loud_name(name) && name.contains('_') {
                file.commented.push(Entry {
                    name: name.to_owned(),
                    line,
                    is_doubtful: false,
                    is_changed: false,
                });
            } else {
                file.unclear.push(line);
            }
            doubt.is_next = true;
        }
        at = next + 1;
    }
    file
}

/// A line ends at `\n`, `\r\n` or a `\r` alone.
fn end_of_line(text: &str, from: usize) -> usize {
    memchr::memchr2(b'\n', b'\r', &text.as_bytes()[from..])
        .map_or(text.len(), |length| from + length)
}

/// Splits `export NAME = value` into the name and the rest of the line.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let line = match line.strip_prefix("export") {
        Some(rest) if rest.starts_with([' ', '\t']) => rest.trim_start(),
        _ => line,
    };
    let (name, rest) = if let quote @ (b'\'' | b'"') = line.bytes().next()? {
        line[1..].split_once(char::from(quote))?
    } else {
        let length = line
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'));
        line.split_at(length.count())
    };
    let is_valid = !name.is_empty() && is_name(&format!("_{}", name.replace(['.', '-'], "_")));
    if !is_valid {
        return None;
    }
    let rest = rest.trim_start_matches([' ', '\t']);
    let value = rest.strip_prefix('=').or_else(|| {
        // `NAME: value`, which half of the loaders read.
        let value = rest.strip_prefix(':')?;
        value.starts_with([' ', '\t']).then_some(value)
    })?;
    Some((name, value))
}

struct Value<'a> {
    text: &'a str,
    /// Where the last line of the value ends.
    end: usize,
    is_expanded: bool,
    is_open: bool,
    /// Whether the lines that follow may belong to it, without a quote that
    /// says so.
    is_unfinished: bool,
}

impl<'a> Value<'a> {
    /// `is_doubted` tells that an end was already searched for and not found.
    fn read(
        text: &'a str,
        start: usize,
        end_of_first: usize,
        last_end: usize,
        is_doubted: bool,
    ) -> Self {
        let blank = text[start..end_of_first]
            .bytes()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
        let start = start + blank;
        let rest = &text[start..];
        for quote in ["\"\"\"", "'''", "\"", "'", "`"] {
            let Some(content) = rest.strip_prefix(quote) else {
                continue;
            };
            let Some(length) = closing(content, quote) else {
                continue;
            };
            let after = start + quote.len() + length + quote.len();
            let end = end_of_line(text, after);
            let rest = text[after..end].trim_start();
            // Text after the last quote of several lines: it was another quote.
            let is_mixed_up = content[..length].contains(['\n', '\r'])
                && !(rest.is_empty() || rest.starts_with('#'));
            return Self {
                text: &content[..length],
                end,
                is_expanded: quote.starts_with('"'),
                is_open: false,
                is_unfinished: is_mixed_up,
            };
        }
        let line = &text[start..end_of_first.max(start)];
        let value = Self {
            text: line,
            end: end_of_first,
            is_expanded: true,
            is_open: line.starts_with(['"', '\'']),
            is_unfinished: line.contains("<<"),
        };
        // A key or a document without quotes. Its lines can look like
        // assignments.
        let end = if line.starts_with(BEGIN) {
            if start < last_end {
                rest.find(END)
            } else {
                None
            }
        } else if line.starts_with(['{', '[', '(', '$', '`']) && !is_closed(line) {
            if is_doubted {
                None
            } else {
                closing_bracket(rest)
            }
        } else {
            return value;
        };
        match end {
            Some(length) => Self {
                text: "",
                end: end_of_line(text, start + length),
                ..value
            },
            None => Self {
                is_unfinished: true,
                ..value
            },
        }
    }
}

fn without_comment(value: &str) -> &str {
    let end = value.find(" #").unwrap_or(value.len());
    value[..end].trim()
}

/// Whether as many brackets are closed as were opened.
fn is_closed(line: &str) -> bool {
    line.bytes().map(change_of_depth).sum::<isize>() <= 0
        && line.bytes().filter(|byte| *byte == b'`').count() % 2 == 0
}

/// Where the bracket that `text` begins with is closed again.
fn closing_bracket(text: &str) -> Option<usize> {
    let mut depth = 0;
    text.bytes().position(|byte| {
        let change = change_of_depth(byte);
        depth += change;
        change < 0 && depth <= 0
    })
}

fn change_of_depth(byte: u8) -> isize {
    match byte {
        b'{' | b'[' | b'(' => 1,
        b'}' | b']' | b')' => -1,
        _ => 0,
    }
}

/// Where the quote that ends `content` is, over any number of lines.
fn closing(content: &str, quote: &str) -> Option<usize> {
    let first = content.find(quote)?;
    if !content[..first].contains('\\') {
        return Some(first);
    }
    let bytes = content.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'\\' {
            at += 2;
        } else if bytes[at..].starts_with(quote.as_bytes()) {
            return Some(at);
        } else {
            at += 1;
        }
    }
    None
}

/// Whether a line may be the end of encoded data, which is padded with `=`,
/// instead of an assignment. Its beginning would then be a part of a secret.
fn looks_encoded(name: &str, value: &str) -> bool {
    /// Encoded data comes in blocks of at least so many letters.
    const BLOCK: usize = 8;
    let padding = value.trim().trim_end_matches(',');
    if !padding.bytes().all(|byte| byte == b'=') {
        return false;
    }
    if !padding.is_empty() {
        return true;
    }
    let has = |test: fn(&u8) -> bool| name.as_bytes().iter().any(test);
    let is_mixed = has(u8::is_ascii_lowercase) && has(u8::is_ascii_uppercase);
    let mut parts = name.split(['_', '-', '.']);
    let is_word = |part: &str| {
        let letters = part.trim_end_matches(|last: char| last.is_ascii_digit());
        part.len() < BLOCK / 2 || !letters.bytes().any(|byte| byte.is_ascii_digit())
    };
    let is_name = !is_mixed && parts.all(is_word);
    !is_name || name.len() >= BLOCK && !name.contains('_')
}

/// The names after a `$` in a value.
pub(crate) fn used_names(value: &str) -> impl Iterator<Item = (usize, &str)> {
    let bytes = value.as_bytes();
    memchr::memchr_iter(b'$', bytes).filter_map(move |at| {
        let start = at + 1 + usize::from(bytes.get(at + 1) == Some(&b'{'));
        let length = bytes[start.min(bytes.len())..]
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
            .count();
        let name = value.get(start..start + length)?;
        let is_escaped = at > 0 && bytes[at - 1] == b'\\';
        (is_name(name) && !is_escaped).then_some((at, name))
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn names(text: &str) -> Vec<String> {
        let entries = parse(&Source::new(text.as_bytes())).entries.into_iter();
        entries
            .map(|entry| format!("{}:{}", entry.name, entry.line))
            .collect()
    }

    /// The answers of ten loaders to these are in `docs/env-files.md`.
    #[test]
    fn reads_what_most_loaders_read() {
        for (text, expected) in [
            ("A=1\nB=two\n", &["A:1", "B:2"][..]),
            ("A = 1\n B=2\nC= 3\nD =4\n", &["A:1", "B:2", "C:3", "D:4"]),
            (
                "export A=1\n  export  B=2\nexport\tC=3\n",
                &["A:1", "B:2", "C:3"],
            ),
            (
                "# X=0\n  # Y=0\nA=1 # Z=0\nB=1#c\nC=\"1\" # W=0\n",
                &["A:3", "B:4", "C:5"],
            ),
            ("A=\"x # y\"\nB='x # y'\nC=2\n", &["A:1", "B:2", "C:3"]),
            ("A=\"one\nB=two\nthree\"\nC=3\n", &["A:1", "C:4"]),
            ("A='one\nB=two\nthree'\nC=3\n", &["A:1", "C:4"]),
            ("A=`one\nB=two\nthree`\nC=3\n", &["A:1", "C:4"]),
            ("A=\"\"\"x\nB=2\n\"\"\"\nC=3\n", &["A:1", "C:4"]),
            ("A: 1\nB:2\nC=3\n", &["A:1", "C:3"]),
            ("A=\nB=\"\"\nC=3\n", &["A:1", "B:2", "C:3"]),
            ("A\nB=2\n", &["B:2"]),
            ("A=it's\nB=2\nC=don't\n", &["A:1", "B:2", "C:3"]),
            ("A=x\"y\nB=2\"z\n", &["A:1", "B:2"]),
            ("A=1\r\nB=\"x\r\nC=y\"\r\nD=4\r\n", &["A:1", "B:2", "D:4"]),
            ("\u{feff}A=1\n", &["A:1"]),
            (
                "A.B=1\na-b=1\n1A=1\na=1\n",
                &["A.B:1", "a-b:2", "1A:3", "a:4"],
            ),
            ("A=1\nA=2\n", &["A:1", "A:2"]),
            ("A=\"a\\\"b\nB=3\"\nC=4\n", &["A:1", "C:3"]),
            ("A=\"x\" B=2\nC=3\n", &["A:1", "C:2"]),
            ("A=x\\\nB=2\n", &["A:1", "B:2"]),
            ("'A'=1\n\"B\"=2\n", &["A:1", "B:2"]),
            ("A==x\nB=2=3\n", &["A:1", "B:2"]),
            ("A B=1\nA[0]=1\n\u{c9}T=1\nC=2\n", &["C:4"]),
        ] {
            assert_eq!(names(text), expected, "{text:?}");
        }
    }

    #[test]
    fn an_open_quote_ends_with_its_line() {
        for quote in ['"', '\''] {
            let file = parse(&Source::new(format!("A={quote}one\nB=2\n").as_bytes()));
            assert_eq!((file.entries.len(), file.open), (2, vec![1]));
        }
    }

    #[test]
    fn finds_names_in_comments_and_values() {
        let text = "#A=1\n# B = 1\n## C=1\n# see d=1\nE=\"${F} $G\"\nH='$I'\nJ=\\$K\nL_M\n";
        let file = parse(&Source::new(text.as_bytes()));
        let names = |entries: &[Entry]| -> Vec<String> {
            entries.iter().map(|entry| entry.name.clone()).collect()
        };
        // One letter could be anything in a comment.
        assert_eq!(names(&file.commented), ["L_M"]);
        assert_eq!(names(&file.used), ["F", "G"]);
        let file = parse(&Source::new(
            b"#AB=1\n# export CD = 1\n#\tEF=1\n# say gh=1\n",
        ));
        assert_eq!(names(&file.commented), ["AB", "CD", "EF"]);
    }

    #[test]
    fn encoded_lines_may_be_no_names() {
        for (name, value, expected) in [
            ("ijkl", "=", true),
            ("JBSWY3DPEHPK3PXP", "=====", true),
            ("ijkl", "==,", true),
            ("ijkl", "==x", false),
            ("QmFzZTY0IGRhdGE", "", true),
            ("JBSWY3DPEHPK3PXP", "", true),
            ("ORSXGZDFMZTWQ", "", true),
            ("aB3_x9Zk-Q", "", true),
            ("nextAuthSecret", "", true),
            ("DATABASE_URL", "", false),
            ("S3_KEY", "", false),
            ("OAUTH2_ID", "", false),
            ("TOKEN", "", false),
            ("api_key", "", false),
            ("QmFzZTY0IGRhdGE", "value", false),
        ] {
            assert_eq!(looks_encoded(name, value), expected, "{name}");
        }
    }

    #[test]
    fn lines_that_may_belong_to_a_value_are_doubtful() {
        for (text, expected) in [
            ("A=1\nB=2\n", &[][..]),
            ("A=\"one\nB=2\nC=3\n", &["B:2", "C:3"]),
            ("A=\"x\ny\" z\"\nB=2\n", &["B:3"]),
            ("A=x\\\nB=2\nC=3\n", &["B:2"]),
            ("what is this\nB=2\nC=3\n", &["B:2"]),
            ("what is this\r\n\r\nB=2\r\nC=3\r\n", &["B:3"]),
            ("A=$(cat <<E\nB=2\nE\n)\nC=3\n", &["C:5"]),
            ("A={\n\"b\": 1,\nC=1\n}\nD=1\n", &[]),
            ("A={\nB=1\nC=1\n", &["B:2", "C:3"]),
            ("A=${B:-1}\nC=[1]\nD=(\nE=1\n)\nF=1\n", &[]),
            ("-----BEGIN X-----\nB=\n-----END X-----\nC=1\n", &[]),
            ("-----BEGIN X-----\nB=\nC=1\n", &["B:2", "C:3"]),
        ] {
            let entries = parse(&Source::new(text.as_bytes())).entries.into_iter();
            let doubtful: Vec<String> = entries
                .filter(|entry| entry.is_doubtful)
                .map(|entry| format!("{}:{}", entry.name, entry.line))
                .collect();
            assert_eq!(doubtful, expected, "{text:?}");
        }
    }

    proptest! {
        #[test]
        fn never_fails_and_names_are_names(text in "([A-Za-z_ ='\"`#$\\\\{}:\r\n-]|export |-----BEGIN |-----END ){0,200}") {
            let source = Source::new(text.as_bytes());
            let file = parse(&source);
            let last = source.line(text.len());
            for entry in file.entries.iter().chain(&file.commented).chain(&file.used) {
                prop_assert!(entry.line >= 1 && entry.line <= last);
                prop_assert!(!entry.name.contains(char::is_whitespace));
            }
        }

        #[test]
        fn a_written_name_is_read_back(name in "[A-Z][A-Z0-9_]{1,20}", value in "[a-z0-9 #$/:.-]{0,30}", quote in "[\"']") {
            let text = format!("{name}={quote}{value}{quote}\n{name}_2=\n");
            prop_assert_eq!(names(&text), [format!("{name}:1"), format!("{name}_2:2")]);
        }
    }
}
