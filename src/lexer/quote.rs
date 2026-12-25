//! Where a string ends, and where the code inside it begins.

/// How a string is written.
#[derive(Debug, Clone, Copy)]
pub(super) struct Quote<'a> {
    close: Close<'a>,
    inside: Inside,
    has_escapes: bool,
    /// Whether it has to end on the line that it begins on.
    pub(super) is_line: bool,
    pub(super) is_pattern: bool,
}

#[derive(Debug, Clone, Copy)]
enum Close<'a> {
    Byte(u8),
    Triple(u8),
    /// Rust: a quote with this many `#`.
    Hashes(usize),
    /// Ruby: `%w(a (b))`.
    Paired(u8, u8),
    /// A line that begins with this word.
    Heredoc(&'a str),
}

/// How code is marked inside a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Inside {
    Nothing,
    /// `${code}`
    DollarBrace,
    /// `#{code}`
    HashBrace,
    /// `{code}`, and `{{` for a brace
    Brace,
    /// `{$code}`, `${code}` and `$name`
    Php,
    /// The code that was found is only a `$name`.
    Variable,
}

pub(super) enum End {
    Closed {
        content: usize,
        after: usize,
    },
    Code {
        content: usize,
        after: usize,
    },
    /// The line ended first, so it was no string.
    Broken,
}

impl<'a> Quote<'a> {
    fn new(close: Close<'a>) -> Self {
        Self {
            close,
            inside: Inside::Nothing,
            has_escapes: true,
            is_line: false,
            is_pattern: false,
        }
    }

    pub(super) fn line(quote: u8) -> Self {
        Self {
            is_line: true,
            ..Self::new(Close::Byte(quote))
        }
    }

    pub(super) fn block(quote: u8) -> Self {
        Self::new(Close::Byte(quote))
    }

    pub(super) fn pattern() -> Self {
        Self {
            is_pattern: true,
            ..Self::line(b'/')
        }
    }

    pub(super) fn triple(quote: u8) -> Self {
        Self::new(Close::Triple(quote))
    }

    pub(super) fn hashes(count: usize) -> Self {
        Self::new(Close::Hashes(count)).raw()
    }

    pub(super) fn paired(open: u8) -> Self {
        Self::new(match open {
            b'(' => Close::Paired(b'(', b')'),
            b'[' => Close::Paired(b'[', b']'),
            b'{' => Close::Paired(b'{', b'}'),
            b'<' => Close::Paired(b'<', b'>'),
            other => Close::Byte(other),
        })
    }

    pub(super) fn heredoc(word: &'a str) -> Self {
        Self::new(Close::Heredoc(word))
    }

    pub(super) fn with(self, inside: Inside) -> Self {
        Self { inside, ..self }
    }

    pub(super) fn raw(self) -> Self {
        Self {
            has_escapes: false,
            ..self
        }
    }

    /// Tells apart the three marks that a string on one line begins with.
    pub(super) fn index(&self) -> usize {
        match self.close {
            Close::Byte(b'"') => 1,
            Close::Byte(b'/') => 2,
            _ => 0,
        }
    }

    /// Reads on from `from`, up to the end of the string or the code in it.
    pub(super) fn scan(&self, text: &str, from: usize) -> (End, Inside) {
        let bytes = text.as_bytes();
        let mut at = from;
        let (mut depth, mut is_in_set) = (0_u32, false);
        while let Some(&byte) = bytes.get(at) {
            let rest = &bytes[at..];
            if byte == b'\\' && self.has_escapes {
                at += if rest.starts_with(b"\\\r\n") { 3 } else { 2 };
                continue;
            }
            if byte == b'\n' && self.is_line {
                return (End::Broken, Inside::Nothing);
            }
            if self.is_pattern && matches!(byte, b'[' | b']') {
                is_in_set = byte == b'[';
            }
            let closing = match self.close {
                Close::Byte(quote) => (byte == quote && !is_in_set).then_some(1),
                Close::Triple(quote) => rest.starts_with(&[quote; 3]).then_some(3),
                Close::Hashes(count) => {
                    let hashes = rest[1..].iter().take(count).take_while(|b| **b == b'#');
                    (byte == b'"' && hashes.count() == count).then_some(1 + count)
                }
                Close::Paired(open, close) => {
                    if byte == open {
                        depth += 1;
                    }
                    let is_end = byte == close && depth == 0;
                    if byte == close && !is_end {
                        depth -= 1;
                    }
                    is_end.then_some(1)
                }
                Close::Heredoc(word) => {
                    let is_start = at == from || bytes[at - 1] == b'\n';
                    is_start.then(|| heredoc_end(rest, word)).flatten()
                }
            };
            if let Some(length) = closing {
                let after = at + length;
                return (End::Closed { content: at, after }, Inside::Nothing);
            }
            if let Some((skipped, inside)) = self.code(rest) {
                let after = at + skipped;
                return (End::Code { content: at, after }, inside);
            }
            at += if self.inside == Inside::Brace && rest.starts_with(b"{{") {
                2
            } else {
                1
            };
        }
        if self.is_line {
            return (End::Broken, Inside::Nothing);
        }
        let end = bytes.len();
        (
            End::Closed {
                content: end,
                after: end,
            },
            Inside::Nothing,
        )
    }

    /// How many bytes come before the code that begins here, if any does.
    fn code(&self, rest: &[u8]) -> Option<(usize, Inside)> {
        let is_name = |byte: Option<&u8>| {
            byte.is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        };
        let braces = match self.inside {
            Inside::Nothing | Inside::Variable => return None,
            Inside::DollarBrace => rest.starts_with(b"${").then_some(2),
            Inside::HashBrace => rest.starts_with(b"#{").then_some(2),
            Inside::Brace => (rest[0] == b'{' && !rest.starts_with(b"{{")).then_some(1),
            Inside::Php if rest.starts_with(b"{$") => Some(1),
            Inside::Php if rest.starts_with(b"${") => Some(2),
            Inside::Php if rest[0] == b'$' && is_name(rest.get(1)) => {
                return Some((0, Inside::Variable));
            }
            Inside::Php => None,
        };
        braces.map(|length| (length, self.inside))
    }
}

/// The length of the line start that ends a heredoc.
fn heredoc_end(rest: &[u8], word: &str) -> Option<usize> {
    let blank = rest
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let line = &rest[blank..];
    let is_end = line.starts_with(word.as_bytes())
        && line
            .get(word.len())
            .is_none_or(|byte| !super::is_word(*byte));
    is_end.then_some(blank + word.len())
}
