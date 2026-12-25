//! Shell scripts: the variables they use and the ones they set.
//!
//! In a shell, variables of the script and of the environment look the same.
//! Everything that a script assigns is therefore listed too, so that the rest
//! can be told apart.

use std::collections::VecDeque;

use crate::lexer::is_word;
use crate::read::{Facts, Need, Read, Set, is_loud_name};

/// Reads the script `text`. `line` gives the line of an offset in it.
pub(crate) fn read(text: &str, line: impl Fn(usize) -> u32, facts: &mut Facts) {
    let mut scanner = Scanner {
        text,
        bytes: text.as_bytes(),
        at: 0,
        line,
        facts,
        open: Vec::new(),
        heredocs: VecDeque::new(),
        next: Next::Command,
        takes_from_elsewhere: false,
        test: Test::None,
        is_export: false,
    };
    scanner.run();
    if scanner.takes_from_elsewhere {
        for read in &mut facts.reads {
            read.need = Need::Optional;
        }
    }
}

/// The longest name of a heredoc that is looked for.
const MAX_NAME: usize = 200;

/// What the current text is inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    Quote,
    /// `$(...)`, `(...)`
    Bracket,
    Backtick,
    /// The word after the operator in `${NAME:-word}`
    Parameter,
    /// A heredoc that ends at this offset
    Heredoc(usize),
}

/// What the next word is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// A command, so that `NAME=` before it assigns.
    Command,
    /// The name of a variable, as after `read` and `export`.
    Name,
    Argument,
}

/// Whether the command tests its arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Test {
    None,
    Any,
    /// It tests that a value is empty.
    Absence,
}

struct Scanner<'a, L> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    line: L,
    facts: &'a mut Facts,
    open: Vec<Open>,
    heredocs: VecDeque<(&'a str, bool)>,
    next: Next,
    /// Whether the script runs what another file or program gives it, which can
    /// set any variable.
    takes_from_elsewhere: bool,
    test: Test,
    /// Whether the command is `export`.
    is_export: bool,
}

/// Words that another command follows.
const OPERATORS: &[&str] = &[
    "if", "then", "else", "elif", "do", "while", "until", "time", "!", "{", "exec", "eval", "env",
    "sudo", "command",
];
/// Commands that give a value to the variables they name.
const TAKES_NAMES: &[&str] = &[
    "local",
    "declare",
    "typeset",
    "read",
    "for",
    "select",
    "mapfile",
    "readarray",
    "getopts",
    "readonly",
    "export",
];

impl<'a, L: Fn(usize) -> u32> Scanner<'a, L> {
    fn run(&mut self) {
        while let Some(&byte) = self.bytes.get(self.at) {
            if let Some(Open::Heredoc(end)) = self.open.last()
                && self.at >= *end
            {
                self.open.pop();
                continue;
            }
            let is_quoted = matches!(self.open.last(), Some(Open::Quote | Open::Heredoc(_)));
            match byte {
                b'\\' => {
                    self.at += if self.bytes[self.at..].starts_with(b"\\\r\n") {
                        3
                    } else {
                        2
                    };
                }
                b'$' => self.dollar(),
                b'`' => self.toggle(Open::Backtick),
                b'"' if !matches!(self.open.last(), Some(Open::Heredoc(_))) => {
                    self.toggle(Open::Quote);
                }
                b'}' if self.open.last() == Some(&Open::Parameter) => {
                    self.open.pop();
                    self.at += 1;
                }
                _ if is_quoted => self.at += 1,
                b'\'' => {
                    let rest = &self.bytes[self.at + 1..];
                    let length = memchr::memchr(b'\'', rest);
                    self.at += length.map_or(1, |length| length + 2);
                    // `mapfile -d '' NAME`
                    if self.next != Next::Name {
                        self.next = Next::Argument;
                    }
                }
                b'\n' => {
                    self.at += 1;
                    self.start_command();
                    self.heredoc_bodies();
                }
                b'#' if self.at == 0 || is_blank(self.bytes[self.at - 1]) => {
                    self.at = self.end_of_line(self.at);
                }
                b'<' if self.bytes[self.at..].starts_with(b"<<") => self.heredoc(),
                b'(' => {
                    self.open.push(Open::Bracket);
                    self.at += 1;
                    self.start_command();
                }
                b')' => {
                    if self.open.last() == Some(&Open::Bracket) {
                        self.open.pop();
                    }
                    self.at += 1;
                    self.start_command();
                }
                b';' | b'|' | b'&' => {
                    self.at += 1;
                    self.start_command();
                }
                b'[' if self.next == Next::Command => {
                    self.at += 1;
                    self.test = Test::Any;
                    self.next = Next::Argument;
                }
                b if is_word(b) || matches!(b, b'-' | b'!' | b'{' | b'.') => self.word(),
                _ => {
                    self.at += 1;
                }
            }
        }
    }

    fn start_command(&mut self) {
        self.next = Next::Command;
        self.test = Test::None;
        self.is_export = false;
    }

    fn toggle(&mut self, what: Open) {
        self.at += 1;
        if self.open.last() == Some(&what) {
            self.open.pop();
        } else {
            self.open.push(what);
            if what == Open::Backtick {
                self.start_command();
            }
        }
    }

    fn end_of_line(&self, from: usize) -> usize {
        memchr::memchr(b'\n', &self.bytes[from..]).map_or(self.bytes.len(), |length| from + length)
    }

    fn name_at(&self, from: usize) -> &'a str {
        let rest = &self.bytes[from..];
        let length = rest
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
            .count();
        self.text.get(from..from + length).unwrap_or_default()
    }

    fn set(&mut self, name: &str, at: usize) {
        if is_loud_name(name) {
            self.facts.sets.push(Set {
                name: name.to_owned(),
                line: (self.line)(at),
                is_exported: self.is_export,
            });
        }
    }

    fn read(&mut self, name: &str, at: usize, need: Need) {
        if is_loud_name(name) {
            self.facts.reads.push(Read {
                name: name.to_owned(),
                need,
                line: (self.line)(at),
            });
        }
    }

    fn need(&self) -> Need {
        if self.test == Test::Absence && self.stops_soon() {
            Need::Required
        } else if self.test != Test::None {
            Need::Optional
        } else {
            Need::Plain
        }
    }

    fn word(&mut self) {
        let start = self.at;
        let length = self.bytes[start..]
            .iter()
            .position(|b| !is_word(*b) && !matches!(b, b'-' | b'.' | b'/' | b'!' | b'{' | b':'))
            .unwrap_or(self.bytes.len() - start);
        let word = self.text.get(start..start + length).unwrap_or_default();
        self.at = start + length;
        let is_part =
            start > 0 && !is_blank(self.bytes[start - 1]) && self.bytes[start - 1] != b';';
        let next = &self.bytes[self.at..];
        let is_assigned = next.starts_with(b"=")
            || next.starts_with(b"+=")
            || next.starts_with(b"[")
                && memchr::memmem::find(&next[..next.len().min(80)], b"]=").is_some();
        let name = self.name_at(start);
        if is_assigned && name == word && !is_part && self.next != Next::Argument {
            self.set(name, start);
            self.at += 1;
            return;
        }
        if self.next == Next::Name && !is_part && name == word {
            self.set(name, start);
            return;
        }
        if word == "test" {
            self.test = Test::Any;
        }
        if word == "-z" {
            self.test = Test::Absence;
        }
        if self.next == Next::Command && !is_part {
            self.takes_from_elsewhere |= matches!(word, "source" | "." | "eval");
            self.is_export |= word == "export";
            if TAKES_NAMES.contains(&word) {
                self.next = Next::Name;
            } else if !OPERATORS.contains(&word) {
                self.next = Next::Argument;
            }
        } else if self.next == Next::Name {
            if word == "in" {
                self.next = Next::Argument;
            }
        } else if !word.starts_with('-') {
            self.next = Next::Argument;
        }
    }

    fn dollar(&mut self) {
        let start = self.at;
        self.at += 1;
        match self.bytes.get(self.at) {
            Some(b'(') => {
                self.takes_from_elsewhere |= self.next == Next::Command && self.open.is_empty();
                self.open.push(Open::Bracket);
                self.at += 1;
                self.start_command();
            }
            Some(b'\'') if !matches!(self.open.last(), Some(Open::Quote | Open::Heredoc(_))) => {
                // `$'text'`, in which a backslash can hide the end.
                self.at += 1;
                while let Some(&byte) = self.bytes.get(self.at) {
                    self.at += if byte == b'\\' { 2 } else { 1 };
                    if byte == b'\'' {
                        break;
                    }
                }
            }
            Some(b'{') => {
                self.at += 1;
                let is_marked = matches!(self.bytes.get(self.at), Some(b'#' | b'!'));
                self.at += usize::from(is_marked);
                let name = self.name_at(self.at);
                self.at += name.len();
                let rest = &self.bytes[self.at..];
                let operator = rest.first().copied().unwrap_or_default();
                let operator = if operator == b':' {
                    rest.get(1).copied().unwrap_or_default()
                } else {
                    operator
                };
                let need = match operator {
                    b'-' | b'+' | b'=' => Need::Optional,
                    b'?' => Need::Required,
                    _ => self.need(),
                };
                if operator == b'=' {
                    self.set(name, start);
                }
                self.read(name, start, need);
                if rest.first() == Some(&b'}') {
                    self.at += 1;
                } else {
                    self.open.push(Open::Parameter);
                }
            }
            _ => {
                let name = self.name_at(self.at);
                self.at += name.len();
                let need = self.need();
                self.read(name, start, need);
            }
        }
        if !matches!(self.open.last(), Some(Open::Bracket)) {
            self.next = Next::Argument;
        }
    }

    fn heredoc(&mut self) {
        if self.bytes[self.at..].starts_with(b"<<<") {
            self.at += 3;
            return;
        }
        let end = self.bytes.len().min(self.at + MAX_NAME);
        let line = memchr::memchr(b'\n', &self.bytes[self.at..end]);
        let end = line.map_or(end, |length| self.at + length);
        let Some(rest) = self.text.get(self.at + 2..end) else {
            self.at += 2;
            return;
        };
        let name = rest.trim_start_matches('-').trim_start();
        let bare = name.trim_start_matches(['\'', '"', '\\']);
        let length = bare.bytes().take_while(|byte| is_word(*byte)).count();
        self.at += 2 + rest.len() - bare.len() + length;
        if length > 0 {
            let is_plain = bare.len() < name.len();
            self.heredocs.push_back((&bare[..length], is_plain));
        }
    }

    /// Goes into the first heredoc that was announced on the line before.
    fn heredoc_bodies(&mut self) {
        while let Some((name, is_plain)) = self.heredocs.pop_front() {
            let mut end = self.at;
            while end < self.bytes.len() {
                let line = self
                    .text
                    .get(end..self.end_of_line(end))
                    .unwrap_or_default();
                if line.trim() == name {
                    break;
                }
                end = (self.end_of_line(end) + 1).min(self.bytes.len());
            }
            if is_plain {
                self.at = self.end_of_line(end);
            } else {
                self.open.push(Open::Heredoc(end));
                return;
            }
        }
    }

    /// Whether the script ends soon after the test at the current place.
    fn stops_soon(&self) -> bool {
        const NEAR: usize = 300;
        let rest = &self.bytes[self.at..self.bytes.len().min(self.at + NEAR)];
        let end = memchr::memmem::find(rest, b"fi\n").unwrap_or(rest.len());
        memchr::memmem::find(&rest[..end], b"exit ").is_some()
    }
}

fn is_blank(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b';' | b'(' | b'|' | b'&')
}
