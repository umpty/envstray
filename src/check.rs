//! Decides what is wrong with the variables of a project.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Serialize;

use crate::known::{is_consumed, is_laravel, is_provided};
use crate::pattern::Pattern;
use crate::project::{By, Mentions, Origin, Place, Project, Use, Variable};
use crate::read::{Need, is_loud_name};

/// What can be wrong with a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Problem {
    /// Used, and defined nowhere
    Undefined,
    /// Used and defined, but missing from the example file
    Undocumented,
    /// Defined and never used
    Unused,
    /// Defined twice in one file
    Duplicate,
}

/// One thing that is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub problem: Problem,
    pub name: String,
    pub uses: Vec<Place>,
    pub definitions: Vec<Place>,
    /// The example file that should have it.
    pub example: Option<String>,
    /// A name that is defined and differs in a letter or two.
    pub similar: Option<String>,
    /// Whether the program can do without it.
    pub is_optional: bool,
    /// Whether only scripts and workflows use it.
    pub(crate) is_for_scripts: bool,
}

/// What to report.
#[derive(Debug, Default, Clone)]
pub struct Rules {
    /// Also report variables that the code can do without.
    pub with_optional: bool,
    pub ignore: Vec<Pattern>,
    /// Report only these, or everything when empty.
    pub only: Vec<Problem>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// Variables with a fallback that are neither defined nor in an example.
    pub optional: usize,
}

/// Compares what is used with what is defined.
pub fn check(project: &mut Project, rules: &Rules) -> Report {
    let mentions = mentions(project);
    let mut defined: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for (name, variable) in &project.variables {
        if !variable.definitions.is_empty() {
            defined.entry(name.len()).or_default().push(name);
        }
    }
    let mut checker = Checker {
        project,
        rules,
        mentions,
        defined,
        foreign_files: HashSet::new(),
    };
    checker.foreign_files = project.foreign_files(|name, variable| {
        !variable.uses.is_empty() || checker.mentions.contains_key(name)
    });
    let mut report = Report::default();
    for (name, variable) in &project.variables {
        if rules.ignore.iter().any(|pattern| pattern.matches(name)) {
            continue;
        }
        checker.use_of(name, variable, &mut report);
        checker.definitions_of(name, variable, &mut report);
    }
    let is_wanted =
        |finding: &Finding| rules.only.is_empty() || rules.only.contains(&finding.problem);
    report.findings.retain(is_wanted);
    let is_about_uses =
        |problem: &Problem| matches!(problem, Problem::Undefined | Problem::Undocumented);
    if !rules.only.is_empty() && !rules.only.iter().any(is_about_uses) {
        report.optional = 0;
    }
    report
        .findings
        .sort_by(|one, other| (one.problem, &one.name).cmp(&(other.problem, &other.name)));
    report
}

struct Checker<'a> {
    project: &'a Project,
    rules: &'a Rules,
    mentions: HashMap<String, Mentions>,
    /// The defined names by their length, to find similar ones.
    defined: BTreeMap<usize, Vec<&'a str>>,
    foreign_files: HashSet<String>,
}

/// Searches for the names whose fate depends on being mentioned somewhere.
fn mentions(project: &mut Project) -> HashMap<String, Mentions> {
    let names: Vec<String> = project
        .variables
        .iter()
        .filter(|(name, variable)| {
            let is_unused = variable.uses.is_empty() && !is_consumed(name);
            let is_undocumented = !is_shown(variable) && !is_provided(name);
            is_unused || is_undocumented
        })
        .flat_map(|(name, _)| project.stems(name).chain([name.as_str()]))
        .map(str::to_owned)
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    project.mentions(&names)
}

impl Checker<'_> {
    fn use_of(&self, name: &str, variable: &Variable, report: &mut Report) {
        let uses: Vec<&Use> = variable
            .uses
            .iter()
            .filter(|found| matches!(found.by, By::Program | By::Compose | By::Script))
            .collect();
        // Bundlers put names in small letters into `process.env` themselves.
        if uses.is_empty() || is_provided(name) || !is_loud_name(name) {
            return;
        }
        // `KEY_FILE` names a file with the value of `KEY`, for those who want one.
        let is_alternative = name.strip_suffix("_FILE").is_some_and(|name| {
            let other = self.project.variables.get(name);
            other.is_some_and(|other| !other.uses.is_empty())
        });
        let needed: Vec<&Use> = uses
            .iter()
            .copied()
            .filter(|found| found.need > Need::Optional && !is_alternative)
            .collect();
        let mentions = self.mentions.get(name).copied().unwrap_or_default();
        let is_program = uses.iter().any(|found| found.by == By::Program);
        let is_documented = is_shown(variable);
        let is_defined = is_documented
            || !variable.definitions.is_empty()
            || !variable.sets.is_empty()
            || mentions.is_in_config
            // Code that names what only a Compose file or a script uses, runs it.
            || !is_program && mentions.is_in_code;
        let by_program = |found: &&&Use| matches!(found.by, By::Program | By::Compose);
        let is_optional = needed.is_empty();
        if is_optional {
            let is_missing = !is_defined
                || !is_documented && !self.project.examples.is_empty() && variable.sets.is_empty();
            if !is_missing || !uses.iter().any(|found| by_program(&found)) {
                return;
            }
            report.optional += 1;
            if !self.rules.with_optional {
                return;
            }
        }
        let relevant = if is_optional { &uses } else { &needed };
        if !is_defined {
            report.findings.push(Finding {
                problem: Problem::Undefined,
                name: name.to_owned(),
                uses: relevant.iter().map(|found| found.place.clone()).collect(),
                definitions: Vec::new(),
                example: None,
                similar: self.similar(name),
                is_optional,
                is_for_scripts: relevant.iter().all(|found| found.by == By::Script),
            });
            return;
        }
        let is_set_up_here = variable
            .definitions
            .iter()
            .any(|defined| matches!(defined.origin, Origin::EnvFile | Origin::Compose));
        let is_provided = !variable.sets.is_empty()
            || mentions.is_deployed && !is_set_up_here
            || !is_program && mentions.is_in_code;
        if is_provided {
            return;
        }
        // For each example file, the uses that it should have covered.
        let mut missing: BTreeMap<&str, Vec<Place>> = BTreeMap::new();
        for found in relevant.iter().filter(by_program) {
            if let Some(example) = self.missing_from(variable, &found.place.path) {
                let uses = missing.entry(example).or_default();
                uses.push(found.place.clone());
            }
        }
        for (example, uses) in missing {
            report.findings.push(Finding {
                problem: Problem::Undocumented,
                name: name.to_owned(),
                uses,
                definitions: places(variable),
                example: Some(example.to_owned()),
                similar: None,
                is_optional,
                is_for_scripts: false,
            });
        }
    }

    /// The example file that should have the variable that `path` uses, when
    /// it is in none that belongs to it.
    fn missing_from(&self, variable: &Variable, path: &str) -> Option<&str> {
        let nearest = self.project.nearest_example(path)?;
        let documented = variable
            .definitions
            .iter()
            .filter(|defined| defined.is_shown)
            .map(|defined| &defined.place)
            .chain(&variable.commented);
        // A part of the project with an example of its own has everything in
        // there or in one above it. The rest can use any of them.
        let is_part = !nearest.directory.is_empty() && is_above(&nearest.directory, path);
        for place in documented {
            let directory = place.path.rsplit_once('/').map_or("", |(before, _)| before);
            if !is_part || is_above(directory, path) {
                return None;
            }
        }
        Some(&nearest.path)
    }

    fn is_used(&self, name: &str, variable: &Variable) -> bool {
        !variable.uses.is_empty()
            || is_consumed(name)
            || self.project.is_laravel && is_laravel(name)
            || self.mentions.contains_key(name)
            || self.project.has_prefix_of(name)
            || self.project.stems(name).any(|stem| {
                let found = self.mentions.get(stem);
                found.is_some_and(|found| found.is_in_code)
            })
            // Libraries for settings build `DATABASE__HOST` from two names.
            || name.contains("__")
    }

    fn definitions_of(&self, name: &str, variable: &Variable, report: &mut Report) {
        // An env file is there for the project. Compose files and workflows also
        // set what other programs read, so a name has to look like the others.
        let is_like_own = self.project.is_like_own(name);
        let own: Vec<Place> = variable
            .definitions
            .iter()
            .filter(|defined| {
                let is_env = matches!(defined.origin, Origin::EnvFile | Origin::Example);
                defined.is_own
                    && (is_env || is_like_own)
                    && !self.foreign_files.contains(&defined.place.path)
            })
            .map(|defined| defined.place.clone())
            .collect();
        if !own.is_empty() && !self.is_used(name, variable) {
            report.findings.push(Finding {
                problem: Problem::Unused,
                name: name.to_owned(),
                uses: Vec::new(),
                definitions: own,
                example: None,
                similar: None,
                is_optional: false,
                is_for_scripts: false,
            });
        }
        let mut blocks: BTreeMap<(&str, usize), Vec<Place>> = BTreeMap::new();
        for defined in &variable.definitions {
            if defined.block != usize::MAX {
                blocks
                    .entry((&defined.place.path, defined.block))
                    .or_default()
                    .push(defined.place.clone());
            }
        }
        for places in blocks.into_values().filter(|places| places.len() > 1) {
            report.findings.push(Finding {
                problem: Problem::Duplicate,
                name: name.to_owned(),
                uses: Vec::new(),
                definitions: places,
                example: None,
                similar: None,
                is_optional: false,
                is_for_scripts: false,
            });
        }
    }

    /// Finds a defined name that this one may be a misspelling of.
    fn similar(&self, name: &str) -> Option<String> {
        const SHORTEST: usize = 6;
        if name.len() < SHORTEST {
            return None;
        }
        let most = if name.len() < 2 * SHORTEST { 1 } else { 2 };
        self.defined
            .range(name.len() - most..=name.len() + most)
            .flat_map(|(_, names)| names)
            .map(|other| (distance(name, other, most), other))
            .filter(|(distance, _)| *distance <= most)
            .min()
            .map(|(_, other)| (*other).to_owned())
    }
}

/// Whether an example file, or an env file that everybody gets, has it.
fn is_shown(variable: &Variable) -> bool {
    !variable.commented.is_empty() || variable.definitions.iter().any(|defined| defined.is_shown)
}

fn places(variable: &Variable) -> Vec<Place> {
    let definitions = &variable.definitions;
    definitions
        .iter()
        .map(|defined| defined.place.clone())
        .collect()
}

/// Whether `path` is in `directory`, at any depth.
pub(crate) fn is_above(directory: &str, path: &str) -> bool {
    directory.is_empty()
        || path
            .strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// How many letters to change, add, drop or swap, counted up to `most + 1`.
fn distance(one: &str, other: &str, most: usize) -> usize {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    if one.len().abs_diff(other.len()) > most || !other.is_ascii() {
        return most + 1;
    }
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=other.len()).collect();
    for (row, letter) in one.iter().enumerate() {
        let mut line = vec![row + 1];
        for (column, expected) in other.iter().enumerate() {
            let changed = last[column] + usize::from(letter != expected);
            let mut best = changed.min(last[column + 1] + 1).min(line[column] + 1);
            let is_swap =
                row > 0 && column > 0 && one[row - 1] == *expected && other[column - 1] == *letter;
            if is_swap {
                best = best.min(before[column - 1] + 1);
            }
            line.push(best);
        }
        before = std::mem::replace(&mut last, line);
    }
    last.last().copied().unwrap_or(most + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_changed_letters() {
        for (one, other, expected) in [
            ("DATABASE_URL", "DATABASE_URL", 0),
            ("DATABASE_URI", "DATABASE_URL", 1),
            ("DATABASE_RUL", "DATABASE_URL", 1),
            ("API_KEY", "API_KEY_ID", 3),
            ("AB", "ABCDEF", 3),
        ] {
            assert_eq!(distance(one, other, 2), expected, "{one} {other}");
        }
    }
}
