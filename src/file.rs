//! Reads one file of a project.

use std::fs::File;
use std::io::{self, Read as _, Seek as _};
use std::path::{Path, PathBuf};

use crate::config::{self, Config, Definition, Scope};
use crate::env_file;
use crate::kind::{self, Kind};
use crate::lexer::Language;
use crate::problem::{Note, slashes};
use crate::read::{self, Facts, Need, Read, is_name};
use crate::shell;
use crate::source::Source;
use crate::walk::Listing;

/// Larger files are data, when nothing says that they are more.
const MAX_SIZE: u64 = 4 * 1024 * 1024;
/// Code and env files may be larger, when a program has written them. More than
/// this does not fit into the memory of a small runner many times.
const MAX_CODE_SIZE: u64 = 32 * 1024 * 1024;
/// Nobody writes lines like this by hand. Bundlers do.
const LONGEST_LINE: usize = 5000;
/// How much of a file is searched for a zero byte, which text has none of.
const PROBE: usize = 8000;

/// What one file says about variables.
#[derive(Debug)]
pub(crate) struct FileFacts {
    /// The path from the root, with `/` between its parts.
    pub(crate) path: String,
    pub(crate) kind: Kind,
    pub(crate) is_aside: bool,
    /// Whether it is an env file that everybody gets, because git has it.
    pub(crate) is_shared: bool,
    /// Whether it is an env file that only this machine has.
    pub(crate) is_private: bool,
    pub(crate) facts: Facts,
    pub(crate) definitions: Vec<Definition>,
    /// Names that an example mentions in a comment.
    pub(crate) commented: Vec<env_file::Entry>,
    pub(crate) foreign_env_files: Vec<String>,
    pub(crate) notes: Vec<Note>,
}

/// The content of a file, or nothing when it is no text that people write.
pub(crate) enum Content {
    Text(Source),
    TooLarge,
    Binary,
}

/// Reads the beginning of a file. On Windows nobody can read a file that another
/// run of this program has locked, so this waits until it is free.
fn bytes(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    const LOCKED: i32 = 33;
    let mut bytes = Vec::new();
    let file = File::open(path)?;
    match (&file).take(most).read_to_end(&mut bytes) {
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(LOCKED) => {
            file.lock_shared()?;
            bytes.clear();
            (&file).rewind()?;
            (&file).take(most).read_to_end(&mut bytes)?;
        }
        result => {
            result?;
        }
    }
    Ok(bytes)
}

/// Reads a file that is of this kind by its name.
pub(crate) fn content(path: &Path, kind: Kind) -> io::Result<Content> {
    let limit = if kind == Kind::Other {
        MAX_SIZE
    } else {
        MAX_CODE_SIZE
    };
    let bytes = bytes(path, limit + 1)?;
    if memchr::memchr(0, &bytes[..bytes.len().min(PROBE)]).is_some() {
        return Ok(Content::Binary);
    }
    if bytes.len() as u64 <= limit {
        return Ok(Content::Text(Source::new(&bytes)));
    }
    // No part of the program is that large in lines that people write.
    let is_bundle = kind == Kind::Code(Language::JavaScript)
        && bytes
            .split(|byte| *byte == b'\n')
            .any(|line| line.len() > LONGEST_LINE);
    if kind == Kind::Other || is_bundle {
        Ok(Content::TooLarge)
    } else {
        Err(io::Error::other("larger than 32 MiB"))
    }
}

pub(crate) fn kind_of(path: &str, source: &Source) -> Kind {
    let text = source.text();
    let kind = kind::of(path, text.lines().next().unwrap_or_default());
    let is_yaml = matches!(kind::extension(path), "yml" | "yaml");
    let has_services = || text.starts_with("services:") || text.contains("\nservices:\n");
    let has_programs = || text.contains("    image:") || text.contains("    build:");
    // A pipeline of Woodpecker has services next to its steps.
    let has_steps = || text.starts_with("steps:") || text.contains("\nsteps:\n");
    // Compose takes a file of any name with `--file`.
    if kind == Kind::Other && is_yaml && has_services() && has_programs() && !has_steps() {
        return Kind::Compose;
    }
    kind
}

/// Reads the file at `path` below `root`.
pub(crate) fn read_file(root: &Path, path: &PathBuf, listing: &Listing) -> io::Result<FileFacts> {
    let name = slashes(path);
    let kind = kind::of(&name, "");
    let is_in_git = listing.shared.contains(path);
    let is_for_everybody = kind::is_for_everybody(&name);
    // Without git the name has to tell. An example is often in git although a
    // rule such as `.env*` covers it.
    let is_public = kind == Kind::Example || is_in_git && (listing.knows_git || is_for_everybody);
    let mut found = FileFacts {
        kind,
        is_aside: kind::is_aside(&name),
        is_shared: is_in_git && is_for_everybody,
        is_private: matches!(kind, Kind::Env | Kind::Example) && !is_public,
        path: name,
        facts: Facts::default(),
        definitions: Vec::new(),
        commented: Vec::new(),
        foreign_env_files: Vec::new(),
        notes: Vec::new(),
    };
    if found.kind == Kind::Ignored {
        return Ok(found);
    }
    let source = match content(&root.join(path), kind)? {
        Content::Text(source) => source,
        Content::TooLarge => {
            found.notes.push(Note::TooLarge(path.clone()));
            found.kind = Kind::Ignored;
            return Ok(found);
        }
        Content::Binary => {
            if matches!(found.kind, Kind::Env | Kind::Example) {
                found.notes.push(Note::NotText(path.clone()));
            }
            found.kind = Kind::Ignored;
            return Ok(found);
        }
    };
    found.kind = kind_of(&found.path, &source);
    found.read(&source, path);
    Ok(found)
}

impl FileFacts {
    fn read(&mut self, source: &Source, path: &Path) {
        let text = source.text();
        match self.kind {
            Kind::Env | Kind::Example => self.read_env(source, path),
            Kind::Code(Language::JavaScript) if source.longest_line() > LONGEST_LINE => {}
            Kind::Code(language) => {
                read::read(language, source, 0, text.len(), &mut self.facts);
            }
            Kind::Template(language) => {
                if language == Language::Php {
                    symfony(source, &mut self.facts);
                }
                for (from, to) in code_regions(language, text) {
                    read::read(language, source, from, to, &mut self.facts);
                }
            }
            Kind::Html => {
                for (at, name) in read::html_names(text) {
                    self.facts.reads.push(Read {
                        name: name.to_owned(),
                        need: Need::Plain,
                        line: source.line(at),
                    });
                }
            }
            Kind::Shell => {
                shell::read(text, |offset| source.line(offset), &mut self.facts);
                if kind::extension(&self.path) == "envrc" {
                    // It holds secrets as an env file does.
                    self.facts.in_values = std::mem::take(&mut self.facts.reads);
                }
            }
            Kind::Compose => self.take(config::compose(text), path),
            Kind::Workflow => self.take(config::workflow(text), path),
            Kind::GitLab => self.take(config::gitlab(text), path),
            Kind::Other => {
                symfony(source, &mut self.facts);
                if text.contains("<%") {
                    for (from, to) in code_regions(Language::Ruby, text) {
                        read::read(Language::Ruby, source, from, to, &mut self.facts);
                    }
                }
            }
            Kind::Ignored => {}
        }
    }

    fn read_env(&mut self, source: &Source, path: &Path) {
        let file = env_file::parse(source);
        self.definitions = file
            .entries
            .into_iter()
            .map(|entry| Definition {
                name: entry.name,
                line: entry.line,
                block: 0,
                is_own: true,
                is_doubtful: entry.is_doubtful,
                is_changed: entry.is_changed,
                scope: Scope::Program,
            })
            .collect();
        self.commented = file.commented;
        self.facts.in_values = file
            .used
            .into_iter()
            .map(|entry| Read {
                name: entry.name,
                need: Need::Optional,
                line: entry.line,
            })
            .collect();
        if self.is_aside {
            return;
        }
        let open = file.open.into_iter();
        self.notes
            .extend(open.map(|line| Note::OpenQuote(path.to_path_buf(), line)));
        let unclear = file.unclear.into_iter();
        self.notes
            .extend(unclear.map(|line| Note::Unclear(path.to_path_buf(), line)));
    }

    fn take(&mut self, config: Result<Config, crate::yaml::Invalid>, path: &Path) {
        match config {
            Ok(config) => {
                self.facts = config.facts;
                self.definitions = config.definitions;
                self.foreign_env_files = config.foreign_env_files;
            }
            Err(error) => {
                self.notes
                    .push(Note::NotYaml(path.to_path_buf(), error.line));
                self.kind = Kind::Other;
            }
        }
    }
}

/// Where the code is in a file that is mostly text.
pub(crate) fn code_regions(language: Language, text: &str) -> Vec<(usize, usize)> {
    // What announces code, how much of that is not code yet, and what ends it.
    let marks: &[(&str, usize, &str)] = if language == Language::Php {
        &[
            ("<?php", 5, "?>"),
            ("<?=", 3, "?>"),
            ("{{", 2, "}}"),
            ("{!!", 3, "!!}"),
            ("@php", 4, "@endphp"),
            ("@if", 1, "\n"),
            ("@elseif", 1, "\n"),
            ("@unless", 1, "\n"),
        ]
    } else {
        &[("<%", 2, "%>")]
    };
    let find = |from: usize, what: &str| {
        let found = memchr::memmem::find(&text.as_bytes()[from..], what.as_bytes());
        found.map(|found| from + found)
    };
    let mut next: Vec<Option<usize>> = marks.iter().map(|(open, ..)| find(0, open)).collect();
    let mut regions = Vec::new();
    while let Some((at, which)) = next
        .iter()
        .enumerate()
        .filter_map(|(which, at)| at.map(|at| (at, which)))
        .min()
    {
        let (_, skipped, close) = marks[which];
        let start = at + skipped;
        let end = find(start, close).unwrap_or(text.len());
        // `<%# comment %>`, `<%%` that stands for a `<%` in the output, and a
        // comment of the file around it.
        let is_comment = text[start..].starts_with(['#', '%'])
            || language == Language::Ruby && is_after_hash(text, at);
        if !is_comment {
            regions.push((start, end));
        }
        let after = (end + close.len()).min(text.len());
        for (at, (open, ..)) in next.iter_mut().zip(marks) {
            if at.is_some_and(|at| at < after) {
                *at = find(after, open);
            }
        }
    }
    regions
}

/// Whether the line begins with a `#`, not too far before `at`.
fn is_after_hash(text: &str, at: usize) -> bool {
    const FAR: usize = 500;
    let before = &text.as_bytes()[at.saturating_sub(FAR)..at];
    let line = memchr::memrchr(b'\n', before).map_or(before, |end| &before[end + 1..]);
    line.trim_ascii_start().starts_with(b"#")
}

/// Finds `%env(int:NAME)%` in the configuration of Symfony.
fn symfony(source: &Source, facts: &mut Facts) {
    let text = source.text();
    for at in memchr::memmem::find_iter(text.as_bytes(), b"%env(") {
        let rest = &text[at + 5..];
        let Some(end) = rest.find(")%").filter(|end| *end < 200) else {
            continue;
        };
        let mut parts = rest[..end].rsplit(':');
        let name = parts.next().unwrap_or_default();
        let has_default = parts.any(|part| part == "default");
        if is_name(name) {
            facts.reads.push(Read {
                name: name.to_owned(),
                need: if has_default {
                    Need::Optional
                } else {
                    Need::Plain
                },
                line: source.line(at),
            });
        }
    }
}
