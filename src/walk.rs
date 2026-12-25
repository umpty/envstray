//! Lists the files of a project.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::{DirEntry, WalkBuilder};

use crate::kind::{Kind, SKIPPED_DIRECTORIES, of};
use crate::pattern::Pattern;
use crate::problem::Problem;

#[derive(Debug, Default)]
pub(crate) struct Listing {
    /// Paths from the root of the project, in order.
    pub(crate) files: Vec<PathBuf>,
    /// The env files among them that git does not ignore.
    pub(crate) shared: HashSet<PathBuf>,
    /// Whether git has something to say about these files.
    pub(crate) knows_git: bool,
    pub(crate) problems: Vec<Problem>,
}

/// Lists every file that git does not ignore, and the env files that it does.
pub(crate) fn list(root: &Path, exclude: &[Pattern]) -> Listing {
    let mut listing = Listing::default();
    let excluded = exclude.to_vec();
    let is_wanted = move |entry: &DirEntry| {
        let name = entry.file_name();
        let is_excluded = is_directory(entry) && is_skipped(name)
            || excluded
                .iter()
                .any(|pattern| pattern.matches(&name.to_string_lossy()));
        entry.depth() == 0 || !is_excluded
    };
    let walk = WalkBuilder::new(root)
        .hidden(false)
        .ignore(false)
        .git_global(false)
        .require_git(false)
        .filter_entry(is_wanted)
        .build();
    for entry in walk {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                listing.problems.push(Problem::Unlisted(error.to_string()));
                continue;
            }
        };
        if is_directory(&entry) {
            env_files(root, entry.path(), exclude, &mut listing.files);
        } else if entry.file_type().is_some_and(|kind| kind.is_file()) {
            let path = relative(root, entry.path());
            if is_env(entry.file_name()) {
                listing.shared.extend(path);
            } else {
                listing.files.extend(path);
            }
        }
    }
    let is_repository = |directory: &Path| directory.join(".git").exists();
    listing.knows_git = listing
        .files
        .iter()
        .any(|path| path.file_name() == Some(OsStr::new(".gitignore")))
        || fs::canonicalize(root).is_ok_and(|root| root.ancestors().any(is_repository));
    listing.files.sort_unstable();
    listing
}

fn is_directory(entry: &DirEntry) -> bool {
    entry.file_type().is_some_and(|kind| kind.is_dir())
}

fn is_skipped(name: &OsStr) -> bool {
    SKIPPED_DIRECTORIES.iter().any(|skipped| name == *skipped)
}

fn is_env(name: &OsStr) -> bool {
    matches!(of(&name.to_string_lossy(), ""), Kind::Env | Kind::Example)
}

/// Env files are mostly ignored by git, so they are looked up by name. A link
/// counts when it leads out of the project: inside, its target is found too.
fn env_files(root: &Path, directory: &Path, exclude: &[Pattern], files: &mut Vec<PathBuf>) {
    // The walk reports a directory that cannot be read.
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name();
        if !is_env(&name)
            || exclude
                .iter()
                .any(|pattern| pattern.matches(&name.to_string_lossy()))
        {
            continue;
        }
        let path = entry.path();
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        let is_file = fs::metadata(&path).is_ok_and(|metadata| metadata.is_file());
        let is_inside = || {
            let (target, root) = (path.canonicalize(), root.canonicalize());
            target.is_ok_and(|target| root.is_ok_and(|root| target.starts_with(root)))
        };
        if is_file && !(is_link && is_inside()) {
            files.extend(relative(root, &path));
        }
    }
}

fn relative(root: &Path, path: &Path) -> Option<PathBuf> {
    path.strip_prefix(root).ok().map(Path::to_path_buf)
}
