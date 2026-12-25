//! What can go wrong, and what is worth telling.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::{Path, PathBuf};

/// Something that kept a run from being complete.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error("{}: not a directory", escape(.0))]
    NotADirectory(String),
    #[error("cannot read {}: {}", escape(.0), escape(&.1.to_string()))]
    Unreadable(String, io::Error),
    #[error("cannot list the files: {}", escape(.0))]
    Unlisted(String),
    #[error("cannot write {}: {}", escape(.0), .1)]
    Unwritable(String, io::Error),
    #[error("{}:{}: not changed, because the quote in this line is never closed", escape(.0), .1)]
    OpenQuote(String, u32),
    #[error("{}: not changed, because it is a link that leads out of the project", escape(.0))]
    Outside(String),
}

/// Something that a run passed over. It is no failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// The file is larger than any that people write by hand.
    TooLarge(PathBuf),
    /// An env file that is not text, or not in UTF-8.
    NotText(PathBuf),
    /// The file is not valid YAML.
    NotYaml(PathBuf, u32),
    /// A line of an env file that is no assignment.
    Unclear(PathBuf, u32),
    /// A line of an env file that may be a part of a value.
    Data(PathBuf, u32),
    /// A `$` in a value of a Compose file, and nothing that it can stand for.
    Dollar(PathBuf, u32),
    /// A value in an env file that begins with a quote and never ends.
    OpenQuote(PathBuf, u32),
    /// Code reads a variable whose name is not in the code.
    Computed(PathBuf, u32),
}

impl Display for Note {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge(path) => write!(out, "{}: too large, left out", show(path)),
            Self::NotText(path) => write!(out, "{}: not UTF-8 text, left out", show(path)),
            Self::NotYaml(path, line) => {
                write!(out, "{}:{line}: not valid YAML, left out", show(path))
            }
            Self::Unclear(path, line) => {
                write!(
                    out,
                    "{}:{line}: neither NAME=value nor a comment",
                    show(path)
                )
            }
            Self::Data(path, line) => {
                write!(
                    out,
                    "{}:{line}: may be a part of a value, left out",
                    show(path)
                )
            }
            Self::Dollar(path, line) => {
                write!(
                    out,
                    "{}:{line}: a $ before a name that nothing defines, write $$ for a dollar sign",
                    show(path)
                )
            }
            Self::OpenQuote(path, line) => {
                write!(out, "{}:{line}: a quote that is never closed", show(path))
            }
            Self::Computed(path, line) => {
                write!(
                    out,
                    "{}:{line}: reads a variable with a computed name",
                    show(path)
                )
            }
        }
    }
}

/// A path as it is shown to people, with `/` on every system.
pub(crate) fn show(path: &Path) -> String {
    escape(&slashes(path))
}

pub(crate) fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Replaces what could control a terminal.
pub(crate) fn escape(text: &str) -> String {
    let is_safe = |character: char| {
        !character.is_control()
            && !matches!(character, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    text.chars()
        .map(|character| {
            if is_safe(character) {
                character.to_string()
            } else {
                character.escape_unicode().to_string()
            }
        })
        .collect()
}
