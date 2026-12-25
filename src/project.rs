//! Puts together what the files of a project say about each variable.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use aho_corasick::AhoCorasick;

use crate::check::is_above;
use crate::file::{Content, FileFacts, code_regions, content, kind_of, read_file};
use crate::kind::{self, Kind};
use crate::known::is_laravel;
use crate::lexer::{self, Language, is_word};
use crate::parallel::map;
use crate::pattern::Pattern;
use crate::problem::{Note, Problem, slashes};
use crate::read::{Class, Field, Need, Read};
use crate::walk::list;

/// A line of a file of the project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub path: String,
    pub line: u32,
}

/// Where a variable is used, and how badly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub place: Place,
    pub need: Need,
    pub(crate) by: By,
}

/// What kind of file uses a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    Program,
    /// A Compose file, which is filled in from `.env`.
    Compose,
    /// A shell script or a workflow.
    Script,
    /// A test or an example.
    Aside,
    /// An env file, in the value of another variable.
    EnvFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defined {
    pub place: Place,
    pub origin: Origin,
    pub(crate) block: usize,
    pub(crate) is_own: bool,
    /// Whether the file shows people which variables there are.
    pub(crate) is_shown: bool,
}

/// What kind of file gives a variable its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    EnvFile,
    Example,
    Compose,
    Workflow,
}

/// Everything that a project says about one variable.
#[derive(Debug, Default, Clone)]
pub struct Variable {
    pub uses: Vec<Use>,
    pub definitions: Vec<Defined>,
    /// Lines of code and scripts that set it.
    pub sets: Vec<Place>,
    /// Lines of example files that mention it in a comment.
    pub commented: Vec<Place>,
}

/// An example file, by the directory that it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Example {
    pub(crate) path: String,
    pub(crate) directory: String,
}

#[derive(Debug, Default)]
pub struct Project {
    root: PathBuf,
    threads: Option<NonZeroUsize>,
    files: Vec<PathBuf>,
    pub variables: BTreeMap<String, Variable>,
    pub(crate) examples: Vec<Example>,
    /// Directories with a manifest, which are projects of their own.
    pub(crate) packages: HashSet<String>,
    /// Beginnings of names that the code puts together.
    prefixes: BTreeSet<String>,
    /// Ends of such names.
    endings: BTreeSet<String>,
    maps_fields: bool,
    pub(crate) is_laravel: bool,
    pub notes: Vec<Note>,
    pub problems: Vec<Problem>,
}

/// What looks like a name and may be a part of a value.
#[derive(Debug)]
enum Doubtful {
    Defined(String, Defined),
    Used(String, Use),
}

impl Project {
    /// Reads every file below `root`.
    pub fn read(root: &Path, exclude: &[Pattern], threads: NonZeroUsize) -> Result<Self, Problem> {
        if !root.is_dir() {
            return Err(Problem::NotADirectory(root.to_string_lossy().into_owned()));
        }
        let listing = list(root, exclude);
        let results = map(
            threads,
            &listing.files,
            || (),
            |(), path| read_file(root, path, listing.shared.contains(path)),
        );
        let mut project = Self {
            root: root.to_path_buf(),
            threads: Some(threads),
            problems: listing.problems,
            ..Self::default()
        };
        let mut files = Vec::new();
        for (path, result) in listing.files.iter().zip(results) {
            match result {
                Ok(facts) => files.push(facts),
                Err(error) => project
                    .problems
                    .push(Problem::Unreadable(slashes(path), error)),
            }
        }
        project.packages = packages(&files);
        project.files = listing.files;
        project.combine(files);
        Ok(project)
    }

    /// The example file in the closest directory above `path`. Without one, the
    /// first that does not belong to another package.
    pub(crate) fn nearest_example(&self, path: &str) -> Option<&Example> {
        let mut nearest: Option<&Example> = None;
        for example in &self.examples {
            // Of two in one directory, `.env.example` is meant and not
            // `.env.mail.example`.
            let rank = |example: &Example| {
                (
                    example.directory.len(),
                    std::cmp::Reverse(example.path.len()),
                )
            };
            let is_nearer = nearest.is_none_or(|nearest| rank(example) > rank(nearest));
            if is_nearer && is_above(&example.directory, path) {
                nearest = Some(example);
            }
        }
        nearest.or_else(|| {
            let shared = self.examples.iter();
            shared
                .filter(|example| {
                    !self.packages.iter().any(|package| {
                        *package == example.directory || is_above(package, &example.path)
                    })
                })
                .min_by_key(|example| (example.path.matches('/').count(), example.path.len()))
        })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// How many files were found.
    pub fn count(&self) -> usize {
        self.files.len()
    }

    fn combine(&mut self, mut files: Vec<FileFacts>) {
        resolve_constants(&mut files);
        resolve_helpers(&mut files);
        resolve_classes(&mut files, &mut self.prefixes);
        apply_schemas(&mut files);
        self.is_laravel = files
            .iter()
            .any(|file| file.path == "artisan" || file.path.ends_with("/artisan"));
        if self.is_laravel {
            apply_laravel(&mut files);
        }
        let foreign = foreign_env_files(&files);
        let mut doubtful = Vec::new();
        for file in &mut files {
            // An env file among the tests belongs to them.
            let is_env = matches!(file.kind, Kind::Env | Kind::Example);
            self.notes.append(&mut file.notes);
            if is_env && file.is_aside {
                continue;
            }
            self.maps_fields |= file.facts.maps_fields;
            self.prefixes.extend(file.facts.prefixes.drain(..));
            self.endings.extend(file.facts.endings.drain(..));
            let computed = file.facts.computed.iter();
            let path = PathBuf::from(&file.path);
            self.notes
                .extend(computed.map(|line| Note::Computed(path.clone(), *line)));
            self.add(file, foreign.contains(&file.path), &mut doubtful);
        }
        self.add_known(doubtful);
    }

    /// Adds the doubtful names that something else has as well. The others are
    /// only told by their place.
    fn add_known(&mut self, doubtful: Vec<Doubtful>) {
        for found in doubtful {
            let (name, place) = match &found {
                Doubtful::Defined(name, defined) => (name, &defined.place),
                Doubtful::Used(name, used) => (name, &used.place),
            };
            let known = self.variables.get_mut(name).filter(|variable| {
                !variable.uses.is_empty()
                    || !variable.definitions.is_empty()
                    || !variable.sets.is_empty()
            });
            let path = PathBuf::from(&place.path);
            match (found, known) {
                (Doubtful::Defined(_, defined), Some(variable)) => {
                    variable.definitions.push(defined);
                }
                (Doubtful::Used(_, used), Some(variable)) => variable.uses.push(used),
                (Doubtful::Defined(_, defined), None) => {
                    self.notes.push(Note::Data(path, defined.place.line));
                }
                (Doubtful::Used(_, used), None) if used.by == By::Compose => {
                    self.notes.push(Note::Dollar(path, used.place.line));
                }
                (Doubtful::Used(..), None) => {}
            }
        }
    }

    fn add(&mut self, file: &FileFacts, is_foreign: bool, doubtful: &mut Vec<Doubtful>) {
        let place = |line: u32| Place {
            path: file.path.clone(),
            line,
        };
        let by = match file.kind {
            Kind::Env | Kind::Example => By::EnvFile,
            _ if file.is_aside => By::Aside,
            Kind::Compose if kind::is_in_catalogue(&file.path) => By::Aside,
            Kind::Compose => By::Compose,
            Kind::Shell | Kind::Workflow | Kind::GitLab => By::Script,
            _ if kind::is_script(&file.path) => By::Script,
            _ => By::Program,
        };
        let is_in_test = |read: &Read| {
            let mut tests = file.facts.tests.iter();
            tests.any(|(first, last)| (*first..=*last).contains(&read.line))
        };
        let (tests, others): (Vec<Read>, Vec<Read>) =
            file.facts.reads.iter().cloned().partition(is_in_test);
        for (reads, by) in [(others, by), (tests, By::Aside)] {
            for read in needs_per_file(&reads) {
                let variable = self.variables.entry(read.name).or_default();
                variable.uses.push(Use {
                    place: place(read.line),
                    need: read.need,
                    by,
                });
            }
        }
        doubtful.extend(file.facts.in_values.iter().map(|read| {
            let used = Use {
                place: place(read.line),
                need: read.need,
                by,
            };
            Doubtful::Used(read.name.clone(), used)
        }));
        let origin = match file.kind {
            Kind::Example => Origin::Example,
            Kind::Env => Origin::EnvFile,
            Kind::Compose => Origin::Compose,
            _ => Origin::Workflow,
        };
        for definition in &file.definitions {
            let defined = Defined {
                place: place(definition.line),
                origin,
                block: definition.block,
                is_own: definition.is_own && !is_foreign && !file.is_aside,
                is_shown: origin == Origin::Example || file.is_shared,
            };
            if definition.is_doubtful {
                doubtful.push(Doubtful::Defined(definition.name.clone(), defined));
                continue;
            }
            let variable = self.variables.entry(definition.name.clone()).or_default();
            // Compose services can share a block of definitions.
            let is_known = definition.block == usize::MAX
                && variable
                    .definitions
                    .iter()
                    .any(|known| known.place == defined.place);
            if !is_known {
                variable.definitions.push(defined);
            }
        }
        if !file.is_aside {
            for set in &file.facts.sets {
                let variable = self.variables.entry(set.name.clone()).or_default();
                variable.sets.push(place(set.line));
            }
        }
        if file.kind == Kind::Example {
            for entry in &file.commented {
                let variable = self.variables.entry(entry.name.clone()).or_default();
                variable.commented.push(place(entry.line));
            }
            let directory = file.path.rsplit_once('/').map_or("", |(before, _)| before);
            self.examples.push(Example {
                path: file.path.clone(),
                directory: directory.to_owned(),
            });
        }
    }

    /// The env files that a program from elsewhere reads: they have a name of their
    /// own, such as `proxy.env`, and nothing here uses anything in them.
    pub(crate) fn foreign_files(
        &self,
        is_used: impl Fn(&str, &Variable) -> bool,
    ) -> HashSet<String> {
        let mut files: HashMap<&str, bool> = HashMap::new();
        for (name, variable) in &self.variables {
            let mut is_name_used = None;
            for defined in &variable.definitions {
                let file = defined.place.path.rsplit('/').next().unwrap_or_default();
                if defined.origin == Origin::EnvFile && !file.starts_with('.') {
                    let is_used = *is_name_used.get_or_insert_with(|| is_used(name, variable));
                    *files.entry(&defined.place.path).or_default() |= is_used;
                }
            }
        }
        let foreign = files.into_iter().filter(|(_, is_used)| !is_used);
        foreign.map(|(path, _)| path.to_owned()).collect()
    }

    /// Whether the code uses several other names with the same first word,
    /// which makes this one look like a variable of the project itself.
    pub(crate) fn is_like_own(&self, name: &str) -> bool {
        const SEVERAL: usize = 5;
        let Some((first, _)) = name.split_once('_').filter(|(first, _)| first.len() > 1) else {
            return false;
        };
        let family = format!("{first}_");
        self.variables
            .range(family.clone()..)
            .take_while(|(other, _)| other.starts_with(&family))
            .filter(|(other, variable)| {
                *other != name && variable.uses.iter().any(|found| found.by == By::Program)
            })
            .count()
            >= SEVERAL
    }

    /// What comes before an end that the code puts behind other words. When the
    /// code has that word too, it may build the name from them.
    pub(crate) fn stems<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let endings = self.endings.iter();
        endings
            .filter_map(move |ending| name.strip_suffix(ending.as_str()))
            .filter(|stem| stem.len() > 1)
    }

    /// Whether the code reads names that begin like this one.
    pub(crate) fn has_prefix_of(&self, name: &str) -> bool {
        self.prefixes
            .iter()
            .any(|prefix| prefix.len() > 1 && name.starts_with(prefix.as_str()))
    }

    /// Searches every file that is not an env file for these names, as whole
    /// words outside comments.
    pub(crate) fn mentions(&mut self, names: &[&str]) -> HashMap<String, Mentions> {
        let mut patterns: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        if self.maps_fields {
            patterns.extend(names.iter().map(|name| name.to_ascii_lowercase()));
        }
        let mut found: HashMap<String, Mentions> = HashMap::new();
        if names.is_empty() {
            return found;
        }
        // The number and the length of names are far below what it refuses.
        let Ok(search) = AhoCorasick::builder()
            .match_kind(aho_corasick::MatchKind::LeftmostLongest)
            .build(&patterns)
        else {
            return found;
        };
        let known: HashSet<(&str, &str, u32)> = names
            .iter()
            .filter_map(|name| Some((*name, self.variables.get(*name)?)))
            .flat_map(|(name, variable)| {
                let definitions = variable.definitions.iter().map(|defined| &defined.place);
                let uses = variable.uses.iter().map(|used| &used.place);
                let places = definitions.chain(uses);
                places.map(move |place| (name, place.path.as_str(), place.line))
            })
            .collect();
        let threads = self.threads.unwrap_or(NonZeroUsize::MIN);
        let hits = map(
            threads,
            &self.files,
            || (),
            |(), path| hits(&self.root, path, &search),
        );
        for (hits, path) in hits.iter().zip(&self.files) {
            let path = slashes(path);
            for hit in hits {
                let name = names[hit.pattern % names.len()];
                if known.contains(&(name, path.as_str(), hit.line)) {
                    continue;
                }
                let mentions = found.entry(name.to_owned()).or_default();
                mentions.is_in_code |= hit.is_code;
                mentions.is_in_config |= !hit.is_code && !kind::is_list_of_names(&path);
                mentions.is_deployed |=
                    kind::is_deployment(&path) || hit.is_assigned && kind::has_commands(&path);
            }
        }
        found
    }
}

/// The directories below the root that hold the manifest of a package.
fn packages(files: &[FileFacts]) -> HashSet<String> {
    const MANIFESTS: [&str; 7] = [
        "package.json",
        "pyproject.toml",
        "requirements.txt",
        "go.mod",
        "Cargo.toml",
        "composer.json",
        "Gemfile",
    ];
    files
        .iter()
        .filter_map(|file| file.path.rsplit_once('/'))
        .filter(|(_, name)| MANIFESTS.contains(name))
        .map(|(directory, _)| directory.to_owned())
        .collect()
}

/// Where a name occurs, apart from where it is known to be used or defined.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Mentions {
    pub(crate) is_in_code: bool,
    pub(crate) is_in_config: bool,
    /// Whether that is a file that provides variables to a deployed program.
    pub(crate) is_deployed: bool,
}

/// One place where a name occurs.
struct Hit {
    pattern: usize,
    line: u32,
    is_code: bool,
    /// Whether a `=` follows.
    is_assigned: bool,
}

fn hits(root: &Path, path: &Path, search: &AhoCorasick) -> Vec<Hit> {
    let name = slashes(path);
    if matches!(
        kind::of(&name, ""),
        Kind::Env | Kind::Example | Kind::Ignored
    ) {
        return Vec::new();
    }
    // It was read before. When it is gone now, it mentions nothing.
    let Ok(Content::Text(source)) = content(&root.join(path)) else {
        return Vec::new();
    };
    let text = source.text();
    let bytes = text.as_bytes();
    let words: Vec<(usize, usize, usize)> = search
        .find_iter(text)
        .filter(|found| {
            let before = found.start().checked_sub(1).map(|at| bytes[at]);
            let after = bytes.get(found.end()).copied();
            // `\n` in a string leaves an `n` before the name.
            !before.is_some_and(is_word) && !after.is_some_and(is_word)
        })
        .map(|found| (found.pattern().as_usize(), found.start(), found.end()))
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let regions = match kind_of(&name, &source) {
        Kind::Code(language) => Some((language, vec![(0, text.len())])),
        Kind::Template(language) => Some((language, code_regions(language, text))),
        _ => None,
    };
    let spans = regions
        .as_ref()
        .map(|(language, regions)| code_spans(*language, text, regions));
    // Around the code in `deployment.yaml.erb` is a configuration.
    let is_configuration = regions.is_none()
        || name
            .strip_suffix(".erb")
            .is_some_and(|name| kind::of(name, "") == Kind::Other);
    // An example of a configuration shows most names in comments.
    let is_example = kind::is_example(&name);
    let is_in_code = |at: usize| {
        spans.as_ref().is_some_and(|spans| {
            let after = spans.partition_point(|(start, _)| *start <= at);
            after > 0 && spans[after - 1].1 > at
        })
    };
    let is_in_comment = |at: usize| {
        let start = memchr::memrchr(b'\n', &bytes[..at]).map_or(0, |found| found + 1);
        let line = text[start..at].trim_start();
        ["#", "//", "<!--"]
            .iter()
            .any(|mark| line.starts_with(mark))
    };
    words
        .into_iter()
        .filter_map(|(pattern, at, end)| {
            let is_code = is_in_code(at);
            let is_mentioned = is_code || is_configuration && (is_example || !is_in_comment(at));
            is_mentioned.then(|| Hit {
                pattern,
                line: source.line(at),
                is_code,
                is_assigned: bytes.get(end) == Some(&b'='),
            })
        })
        .collect()
}

/// The parts of the text that are not comments.
fn code_spans(language: Language, text: &str, regions: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    for (from, to) in regions {
        let Some(code) = text.get(*from..*to) else {
            continue;
        };
        let tokens = lexer::split(language, code, *from);
        spans.extend(tokens.iter().map(|token| (token.start, token.end)));
    }
    spans
}

/// Keeps every read, with what the whole file says about the variable.
fn needs_per_file(reads: &[Read]) -> Vec<Read> {
    let mut needs: HashMap<&str, Need> = HashMap::new();
    for read in reads {
        needs
            .entry(&read.name)
            .and_modify(|need| *need = together(*need, read.need))
            .or_insert(read.need);
    }
    let mut seen = HashSet::new();
    let mut kept: Vec<Read> = reads
        .iter()
        .filter(|read| seen.insert((&read.name, read.line)))
        .map(|read| Read {
            need: needs[read.name.as_str()],
            ..read.clone()
        })
        .collect();
    kept.sort_by_key(|read| read.line);
    kept
}

fn language(file: &FileFacts) -> Option<Language> {
    match file.kind {
        Kind::Code(language) | Kind::Template(language) => Some(language),
        _ => None,
    }
}

/// Turns reads through a constant into reads of the variable that it names.
fn resolve_constants(files: &mut [FileFacts]) {
    let mut everywhere: HashMap<(Language, String), BTreeSet<String>> = HashMap::new();
    for file in files.iter() {
        let Some(language) = language(file) else {
            continue;
        };
        for (constant, name) in &file.facts.constants {
            everywhere
                .entry((language, constant.clone()))
                .or_default()
                .insert(name.clone());
        }
    }
    for file in files {
        let Some(language) = language(file) else {
            continue;
        };
        for read in std::mem::take(&mut file.facts.by_constant) {
            let here: BTreeSet<&String> = file
                .facts
                .constants
                .iter()
                .filter(|(constant, _)| *constant == read.name)
                .map(|(_, name)| name)
                .collect();
            let elsewhere = everywhere.get(&(language, read.name.clone()));
            let names: Vec<String> = match elsewhere {
                _ if here.len() == 1 => here.into_iter().cloned().collect(),
                Some(names) if here.is_empty() && names.len() == 1 => {
                    names.iter().cloned().collect()
                }
                _ => {
                    file.facts.computed.push(read.line);
                    continue;
                }
            };
            let reads = names.into_iter().map(|name| Read {
                name,
                ..read.clone()
            });
            file.facts.reads.extend(reads);
        }
    }
}

/// Finds the calls of the project's own functions that read a variable.
fn resolve_helpers(files: &mut [FileFacts]) {
    type Key = (Language, String, usize);
    let mut helpers: HashMap<Key, Traits> = HashMap::new();
    let mut waiting = Vec::new();
    for file in files.iter() {
        let Some(language) = language(file) else {
            continue;
        };
        for helper in &file.facts.helpers {
            let key = (language, helper.function.clone(), helper.argument);
            let traits = Traits {
                has_fallback: helper.has_fallback,
                need: Some(helper.need),
            };
            match &helper.through {
                None => helpers.entry(key).or_default().add(traits),
                Some((function, argument)) => {
                    let through = (language, function.clone(), *argument);
                    waiting.push((key, through, traits, helper.passes_more));
                }
            }
        }
    }
    // Each round finds functions one call further away.
    loop {
        let before = waiting.len();
        waiting.retain(|(key, through, traits, passes_more)| {
            let Some(inner) = helpers.get(through).copied() else {
                return true;
            };
            let mut traits = *traits;
            let has_fallback = inner.has_fallback && *passes_more;
            if has_fallback || inner.need == Some(Need::Optional) {
                traits.need = Some(Need::Optional);
            }
            helpers.entry(key.clone()).or_default().add(traits);
            false
        });
        if waiting.len() == before {
            break;
        }
    }
    for file in files {
        let Some(language) = language(file) else {
            continue;
        };
        for call in std::mem::take(&mut file.facts.calls) {
            let key = (language, call.function, call.argument);
            if let Some(helper) = helpers.get(&key) {
                let mut read = call.read;
                if helper.need == Some(Need::Optional) || call.has_more && helper.has_fallback {
                    read.need = Need::Optional;
                }
                file.facts.reads.push(read);
            }
        }
    }
}

/// What is known about a function that reads a variable.
#[derive(Debug, Default, Clone, Copy)]
struct Traits {
    has_fallback: bool,
    need: Option<Need>,
}

impl Traits {
    fn add(&mut self, other: Self) {
        self.has_fallback |= other.has_fallback;
        self.need = match (self.need, other.need) {
            (Some(one), Some(other)) => Some(together(one, other)),
            (one, other) => one.or(other),
        };
    }
}

/// What two places in the same code say together: when one of them tests the
/// variable, the other is inside that test or after it.
fn together(one: Need, other: Need) -> Need {
    match (one, other) {
        (Need::Required, _) | (_, Need::Required) => Need::Required,
        (Need::Optional, _) | (_, Need::Optional) => Need::Optional,
        _ => Need::Plain,
    }
}

/// Lets a schema decide for all of the JavaScript whether a variable is needed.
fn apply_schemas(files: &mut [FileFacts]) {
    let mut declared: HashMap<String, Need> = HashMap::new();
    for (name, need) in files.iter().flat_map(|file| &file.facts.declared) {
        let highest = declared.entry(name.clone()).or_insert(*need);
        *highest = (*highest).max(*need);
    }
    for file in files {
        if language(file) != Some(Language::JavaScript) {
            continue;
        }
        for read in &mut file.facts.reads {
            if declared.get(&read.name) == Some(&Need::Optional) {
                read.need = Need::Optional;
            }
        }
    }
}

/// The configuration that comes with Laravel lists every driver, and most of
/// what it reads for them is optional without saying so.
fn apply_laravel(files: &mut [FileFacts]) {
    for file in files {
        let directory = file.path.rsplit_once('/').map_or("", |(before, _)| before);
        let is_config = directory
            .split('/')
            .any(|part| part.eq_ignore_ascii_case("config"));
        if !is_config || language(file) != Some(Language::Php) {
            continue;
        }
        for read in &mut file.facts.reads {
            if is_laravel(&read.name) {
                read.need = Need::Optional;
            }
        }
    }
}

/// Finds the classes that descend from `BaseSettings` of pydantic and turns
/// their fields into names of variables.
fn resolve_classes(files: &mut [FileFacts], prefixes: &mut BTreeSet<String>) {
    const BASE: &str = "BaseSettings";
    let mut classes: HashMap<String, Vec<(usize, Class)>> = HashMap::new();
    for (index, file) in files.iter_mut().enumerate() {
        for class in std::mem::take(&mut file.facts.classes) {
            classes
                .entry(class.name.clone())
                .or_default()
                .push((index, class));
        }
    }
    let ancestors = |start: &Class| {
        let mut seen = HashSet::from([start.name.clone()]);
        let mut waiting = start.bases.clone();
        let mut found = Vec::new();
        let mut is_settings = false;
        while let Some(name) = waiting.pop() {
            is_settings |= name == BASE;
            if !seen.insert(name.clone()) {
                continue;
            }
            for (index, class) in classes.get(&name).into_iter().flatten() {
                waiting.extend(class.bases.iter().cloned());
                found.push((*index, class));
            }
        }
        (is_settings, found)
    };
    let mut reads: Vec<(usize, Read)> = Vec::new();
    for (index, class) in classes.values().flatten() {
        let (is_settings, inherited) = ancestors(class);
        if !is_settings {
            continue;
        }
        let prefix = std::iter::once(class)
            .chain(inherited.iter().map(|(_, class)| *class))
            .find_map(|class| class.prefix.clone())
            .unwrap_or_default();
        if !prefix.is_empty() {
            prefixes.insert(prefix.to_ascii_uppercase());
        }
        let own = std::iter::once((*index, class));
        for (index, class) in own.chain(inherited) {
            for Field { read, is_alias } in &class.fields {
                let name = if *is_alias {
                    read.name.clone()
                } else {
                    format!("{prefix}{}", read.name).to_ascii_uppercase()
                };
                reads.push((
                    index,
                    Read {
                        name,
                        ..read.clone()
                    },
                ));
            }
        }
    }
    for (index, read) in reads {
        files[index].facts.reads.push(read);
    }
}

/// The env files that Compose hands to images made elsewhere, which may read
/// names that nothing here mentions.
fn foreign_env_files(files: &[FileFacts]) -> HashSet<String> {
    let mut found = HashSet::new();
    for file in files {
        let directory = file.path.rsplit_once('/').map_or("", |(before, _)| before);
        for named in &file.foreign_env_files {
            let mut parts: Vec<&str> = directory
                .split('/')
                .filter(|part| !part.is_empty())
                .collect();
            for part in named.split('/') {
                match part {
                    "" | "." => {}
                    ".." => {
                        parts.pop();
                    }
                    part => parts.push(part),
                }
            }
            found.insert(parts.join("/"));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_nearest_example() {
        let example = |directory: &str| Example {
            path: format!("{directory}/.env.example"),
            directory: directory.to_owned(),
        };
        let project = Project {
            examples: vec![example("docker"), example("apps/web"), example("a")],
            packages: ["apps/web".to_owned(), "a".to_owned()].into(),
            ..Project::default()
        };
        for (path, expected) in [
            ("apps/web/src/a.ts", "apps/web"),
            ("apps/website/a.ts", "docker"),
            ("main.go", "docker"),
        ] {
            let nearest = project.nearest_example(path).unwrap();
            assert_eq!(nearest.directory, expected);
        }
        assert_eq!(Project::default().nearest_example("a"), None);
    }
}
