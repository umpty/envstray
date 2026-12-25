//! Files of `NAME=value` lines.
//!
//! The loaders do not agree on this format. This reader follows what most of
//! them do, which `docs/env-files.md` shows. It keeps names and line numbers
//! only: a value never leaves this module, and neither does the text of a line
//! that it does not understand, because that may be a part of a value.

use crate::read::is_name;
use crate::source::Source;

/// Begins the last line of a key in text form.
const END: &str = "-----END ";

/// What a file says about names.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct EnvFile {
    /// Names that are given a value, which may be empty.
    pub entries: Vec<Entry>,
    /// Names in a line such as `# NAME=value`.
    pub commented: Vec<Entry>,
    /// Names used in values, as in `URL=http://$HOST`.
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
}

/// Reads the names in an env file.
pub fn parse(source: &Source) -> EnvFile {
    let mut file = EnvFile::default();
    let text = source.text();
    let last_end = text.rfind(END).unwrap_or_default();
    let mut at = 0;
    while at < text.len() {
        let end = end_of_line(text, at);
        let line = source.line(at);
        let mut next = end;
        let content = text[at..end].trim();
        if let Some(comment) = content.strip_prefix('#') {
            let comment = comment.trim_start_matches('#').trim_start();
            if let Some((name, _)) = assignment(comment)
                && crate::read::is_loud_name(name)
            {
                file.commented.push(Entry {
                    name: name.to_owned(),
                    line,
                });
            }
        } else if let Some((name, value)) = assignment(content) {
            let start = value.as_ptr() as usize - text.as_ptr() as usize;
            let value = Value::read(text, start, end, last_end);
            next = value.end;
            let is_after_unclear = file.unclear.last().is_some_and(|last| last + 1 == line);
            if looks_encoded(name, value.text, is_after_unclear) {
                file.unclear.push(line);
            } else {
                file.entries.push(Entry {
                    name: name.to_owned(),
                    line,
                });
                if value.is_open {
                    file.open.push(line);
                }
                if value.is_expanded {
                    file.used
                        .extend(used_names(value.text).map(|(at, name)| Entry {
                            name: name.to_owned(),
                            line: source.line(start + at),
                        }));
                }
            }
        } else if !content.is_empty() {
            let name = content.strip_prefix("export ").unwrap_or(content).trim();
            // `NAME` alone passes a variable on, in Docker and Compose.
            if crate::read::is_loud_name(name) && name.contains('_') {
                file.commented.push(Entry {
                    name: name.to_owned(),
                    line,
                });
            } else {
                file.unclear.push(line);
            }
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
}

impl<'a> Value<'a> {
    fn read(text: &'a str, start: usize, end_of_first: usize, last_end: usize) -> Self {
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
            return Self {
                text: &content[..length],
                end: end_of_line(text, after),
                is_expanded: quote.starts_with('"'),
                is_open: false,
            };
        }
        let line = &text[start..end_of_first.max(start)];
        if line.starts_with("-----BEGIN ")
            && start < last_end
            && let Some(length) = rest.find(END)
        {
            // A key without quotes. Its lines can look like assignments.
            return Self {
                text: "",
                end: end_of_line(text, start + length),
                is_expanded: false,
                is_open: false,
            };
        }
        Self {
            text: line,
            end: end_of_first,
            is_expanded: true,
            is_open: line.starts_with(['"', '\'']),
        }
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

/// Whether a line is rather the end of encoded data, which is padded with `=`,
/// than an assignment. Its beginning would then be a part of a secret.
fn looks_encoded(name: &str, value: &str, is_after_unclear: bool) -> bool {
    const SHORTEST: usize = 8;
    let value = value.trim();
    let count = |test: fn(&u8) -> bool| name.as_bytes().iter().filter(|byte| test(byte)).count();
    let (small, digits) = (count(u8::is_ascii_lowercase), count(u8::is_ascii_digit));
    let capitals = count(u8::is_ascii_uppercase);
    if !value.is_empty() && value != "=" || small == 0 || name.contains('_') {
        return false;
    }
    // Words have few capitals and digits, and encoded data has many.
    let is_random = name.len() >= SHORTEST && 3 * (capitals + digits) > name.len();
    value == "=" || is_random || is_after_unclear && capitals + digits > 0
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
    fn encoded_lines_are_no_names() {
        for (name, value, expected) in [
            ("ijkl", "=", true),
            ("QmFzZTY0IGRhdGE", "", true),
            ("MIIEvQIBADANBgkqhkiG9w0BAQEFAASC", "", true),
            ("DATABASE_URL", "", false),
            ("nextAuthSecret", "", false),
            ("apiKey", "", false),
            ("QmFzZTY0IGRhdGE", "value", false),
        ] {
            assert_eq!(looks_encoded(name, value, false), expected, "{name}");
        }
        assert!(looks_encoded("dGE", "", true));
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
