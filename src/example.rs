//! Completes the example files with the names that are missing from them.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::Path;

use crate::check::{Finding, Problem as Wrong};
use crate::env_file;
use crate::problem::{Problem, escape};
use crate::project::Project;
use crate::source::Source;

/// The file that is made when a project has no example file.
const DEFAULT: &str = ".env.example";

/// The lines that one example file lacks.
#[derive(Debug, PartialEq, Eq)]
pub struct Addition {
    pub path: String,
    /// Whether the file is there already.
    pub is_there: bool,
    pub names: Vec<Missing>,
}

/// A name that an example file lacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub name: String,
    /// The first file that uses it.
    pub used_in: String,
    pub is_optional: bool,
}

/// Decides which names go into which file.
pub fn plan(project: &Project, findings: &[Finding]) -> Vec<Addition> {
    let mut files: BTreeMap<(String, bool), BTreeMap<String, Missing>> = BTreeMap::new();
    let missing = findings.iter().filter(|finding| {
        matches!(finding.problem, Wrong::Undefined | Wrong::Undocumented) && !finding.is_for_scripts
    });
    for finding in missing {
        for found in &finding.uses {
            let nearest = match &finding.example {
                Some(example) => Some(example),
                None => project
                    .nearest_example(&found.path)
                    .map(|example| &example.path),
            };
            let file = nearest.map_or((DEFAULT.to_owned(), false), |path| (path.clone(), true));
            let names = files.entry(file).or_default();
            names
                .entry(finding.name.clone())
                .or_insert_with(|| Missing {
                    name: finding.name.clone(),
                    used_in: found.path.clone(),
                    is_optional: finding.is_optional,
                });
        }
    }
    files
        .into_iter()
        .map(|((path, is_there), names)| Addition {
            path,
            is_there,
            names: names.into_values().collect(),
        })
        .collect()
}

/// Appends the names to their file, or makes it. What is in the file stays as
/// it is, with its owner, its permissions and its other names. Returns the names
/// that were added: one that another program added meanwhile is left out.
pub fn write(root: &Path, addition: &Addition) -> Result<Vec<Missing>, Problem> {
    let path = root.join(&addition.path);
    let unwritable = |error| Problem::Unwritable(addition.path.clone(), error);
    if !addition.is_there {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(unwritable)?;
        let text = lines(&addition.names, "\n");
        file.write_all(text.trim_start().as_bytes())
            .map_err(unwritable)?;
        return Ok(addition.names.clone());
    }
    let is_link = path
        .symlink_metadata()
        .is_ok_and(|found| found.is_symlink());
    if is_link {
        return Err(Problem::Outside(addition.path.clone()));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .append(true)
        .open(&path)
        .map_err(unwritable)?;
    lock(&file).map_err(unwritable)?;
    let mut content = Vec::new();
    file.read_to_end(&mut content).map_err(unwritable)?;
    let there = env_file::parse(&Source::new(&content));
    if let Some(line) = there.open.first() {
        return Err(Problem::OpenQuote(addition.path.clone(), *line));
    }
    let there: Vec<String> = there
        .entries
        .into_iter()
        .chain(there.commented)
        .map(|entry| entry.name)
        .collect();
    let names: Vec<Missing> = addition
        .names
        .iter()
        .filter(|name| !there.contains(&name.name))
        .cloned()
        .collect();
    if names.is_empty() {
        return Ok(names);
    }
    let is_windows = memchr::memmem::find(&content, b"\r\n").is_some();
    let line_break = if is_windows { "\r\n" } else { "\n" };
    let mut text = String::new();
    if !content.is_empty() && !content.ends_with(b"\n") {
        text.push_str(line_break);
    }
    let block = lines(&names, line_break);
    text.push_str(if content.is_empty() {
        block.trim_start()
    } else {
        &block
    });
    // One write, so that a program that is stopped leaves all of it or nothing.
    file.write_all(text.as_bytes()).map_err(unwritable)?;
    Ok(names)
}

/// Keeps a second run on the same file waiting. Some network file systems have
/// no locks, and there the runs are not kept apart.
fn lock(file: &File) -> io::Result<()> {
    match file.lock() {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => Ok(()),
        result => result,
    }
}

/// Writes an empty line, the file that uses the name, and the name without a
/// value. A name with a fallback is commented out, because an empty value would
/// take the place of the fallback.
fn lines(names: &[Missing], line_break: &str) -> String {
    let mut text = String::new();
    let mut last = "";
    let mut sorted: Vec<&Missing> = names.iter().collect();
    sorted.sort_by_key(|name| (&name.used_in, &name.name));
    for name in sorted {
        if name.used_in != last {
            text.push_str(line_break);
            text.push_str("# ");
            text.push_str(&escape(&name.used_in));
            text.push_str(line_break);
            last = &name.used_in;
        }
        if name.is_optional {
            text.push_str("# ");
        }
        text.push_str(&name.name);
        text.push('=');
        text.push_str(line_break);
    }
    text
}
