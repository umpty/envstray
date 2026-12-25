//! Decides what is wrong with the variables of a project.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Serialize;

use std::fmt::{self, Display, Formatter};

use crate::kind::{self, Kind};
use crate::known::{is_choice, is_consumed, is_laravel, is_provided};
use crate::pattern::Pattern;
use crate::problem::escape;
use crate::project::{
    Audience, By, Defined, Mentions, Origin, Place, Project, Setting, Use, Variable,
};
use crate::read::{Need, is_loud_name};

/// What can be wrong with a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Problem {
    /// Used, and defined nowhere
    Undefined,
    /// Used and defined, but missing from the example file
    Undocumented,
    /// Defined, and no use of it was found
    Unused,
    /// Defined twice in one file
    Duplicate,
}

/// One thing that is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub problem: Problem,
    pub name: String,
    /// Whether the program stops without the variable, or the file says two
    /// different things. The rest may be as it was meant.
    pub is_certain: bool,
    pub uses: Vec<Place>,
    /// Every definition. Of an undefined variable, those that do not count.
    pub definitions: Vec<Place>,
    /// The example file that lacks it.
    pub example: Option<String>,
    /// A name that is defined and differs in a letter or two.
    pub similar: Option<String>,
    /// Whether the program can do without it.
    pub is_optional: bool,
    pub(crate) reader: Reader,
    /// The file that needs it only through something of a library or of the
    /// project.
    inferred_in: Option<String>,
}

/// Who reads the variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reader {
    Code,
    /// Only Compose files.
    Compose,
    /// Only scripts and workflows.
    Scripts,
}

impl Reader {
    fn of(uses: &[&Use]) -> Self {
        let are_by = |by: By| uses.iter().all(|found| found.by == by);
        if are_by(By::Script) {
            Self::Scripts
        } else if are_by(By::Compose) {
            Self::Compose
        } else {
            Self::Code
        }
    }
}

impl Display for Assumption {
    fn fmt(&self, out: &mut Formatter<'_>) -> fmt::Result {
        let (name, place, why) = match self {
            Self::Provided(name, place) => (
                name,
                place,
                "needed, taken as set by the system or the platform",
            ),
            Self::Assigned(name, place) => (name, place, "taken as defined here"),
        };
        write!(
            out,
            "{}:{}: {name} is {why}",
            escape(&place.path),
            place.line
        )
    }
}

/// What to report.
#[derive(Debug, Default, Clone)]
pub struct Rules {
    /// Also report variables that the code can do without.
    pub with_optional: bool,
    /// Also report variables that only scripts and workflows use.
    pub with_scripts: bool,
    pub ignore: Vec<Pattern>,
    /// Report only these, or everything when empty.
    pub only: Vec<Problem>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// Variables with a fallback that are neither defined nor in an example.
    pub optional: usize,
    /// Variables that only scripts and workflows use, when they are left out.
    pub for_scripts: usize,
    /// How many variables would be certainly missing if the project had a list of
    /// what it needs.
    pub unlisted: usize,
    pub assumed: Vec<Assumption>,
}

/// Why a variable that the code needs was not reported, when only a guess says
/// that it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assumption {
    /// Its name is one that the system or a platform sets.
    Provided(String, Place),
    /// A configuration that this program does not understand gives it a value.
    Assigned(String, Place),
}

/// Compares what is used with what is defined.
pub fn check(project: &Project, rules: &Rules) -> Report {
    let mentions = mentions(project, rules);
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
    checker.foreign_files = project
        .foreign_files(|name, variable| !variable.uses.is_empty() || checker.is_mentioned(name));
    let mut report = Report::default();
    for (name, variable) in &project.variables {
        if rules.ignore.iter().any(|pattern| pattern.matches(name)) {
            continue;
        }
        checker.use_of(name, variable, &mut report);
        checker.definitions_of(name, variable, &mut report);
    }
    doubt_many(&mut report.findings);
    let is_wanted =
        |finding: &Finding| rules.only.is_empty() || rules.only.contains(&finding.problem);
    report.findings.retain(is_wanted);
    if !rules.with_scripts {
        let before = report.findings.len();
        report
            .findings
            .retain(|finding| finding.reader != Reader::Scripts);
        report.for_scripts = before - report.findings.len();
    }
    let is_about_uses =
        |problem: &Problem| matches!(problem, Problem::Undefined | Problem::Undocumented);
    if !rules.only.is_empty() && !rules.only.iter().any(is_about_uses) {
        report.optional = 0;
    }
    report.findings.sort_by(|one, other| {
        let order = |finding: &Finding| (!finding.is_certain, finding.problem);
        (order(one), &one.name).cmp(&(order(other), &other.name))
    });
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
fn mentions(project: &Project, rules: &Rules) -> HashMap<String, Mentions> {
    let mut exact: BTreeSet<&str> = BTreeSet::new();
    let mut loose: BTreeSet<&str> = BTreeSet::new();
    for (name, variable) in &project.variables {
        if rules.ignore.iter().any(|pattern| pattern.matches(name)) {
            continue;
        }
        if !variable.uses.is_empty() {
            if !is_provided(name) && !is_settled(variable) {
                exact.insert(name);
            }
        } else if !is_consumed(name) {
            loose.insert(name);
            exact.extend(project.stems(name));
        }
    }
    project.mentions(&exact, &loose)
}

/// Whether every place that uses the variable has an example file above it, so
/// that no other file can change what is said about it.
fn is_settled(variable: &Variable) -> bool {
    let shown: BTreeSet<&str> = variable
        .definitions
        .iter()
        .filter(|defined| defined.audience == Audience::Readers)
        .map(|defined| &defined.place)
        .chain(&variable.commented)
        .map(|place| place.path.rsplit_once('/').map_or("", |(before, _)| before))
        .collect();
    let users: BTreeSet<&str> = variable
        .uses
        .iter()
        .map(|found| found.place.path.as_str())
        .collect();
    users
        .into_iter()
        .all(|user| shown.iter().any(|directory| is_above(directory, user)))
}

impl Checker<'_> {
    fn is_mentioned(&self, name: &str) -> bool {
        self.mentions
            .get(name)
            .is_some_and(|found| found.is_in_text)
    }

    fn use_of(&self, name: &str, variable: &Variable, report: &mut Report) {
        let uses: Vec<&Use> = variable
            .uses
            .iter()
            .filter(|found| matches!(found.by, By::Program | By::Compose | By::Script))
            .collect();
        // Bundlers put names in small letters into `process.env` themselves.
        if uses.is_empty() || !is_loud_name(name) {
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
        let is_optional = needed.is_empty();
        let relevant = if is_optional { &uses } else { &needed };
        let mut findings = self.missing(name, variable, relevant, is_optional);
        for finding in findings.iter_mut().filter(|finding| finding.is_certain) {
            // Compose itself stops at `${NAME:?message}`.
            finding.is_certain = relevant.iter().any(|found| {
                found.need >= Need::Strict
                    && (found.by == By::Compose || self.project.has_list_for(&found.place.path))
            });
            report.unlisted += usize::from(!finding.is_certain && !is_provided(name));
        }
        let assigned = self
            .mentions
            .get(name)
            .and_then(|found| found.assigned.clone());
        if let Some(place) = &assigned
            && !is_optional
            && variable.definitions.is_empty()
            && variable.sets.is_empty()
        {
            let assumption = Assumption::Assigned(name.to_owned(), place.clone());
            report.assumed.push(assumption);
        }
        if findings.is_empty() {
            return;
        }
        if is_provided(name) {
            if !is_optional {
                let place = relevant[0].place.clone();
                report
                    .assumed
                    .push(Assumption::Provided(name.to_owned(), place));
            }
            return;
        }
        if is_optional {
            let by_program = |found: &&Use| matches!(found.by, By::Program | By::Compose);
            if !uses.iter().any(by_program) || assigned.is_some() && !self.has_example() {
                return;
            }
            report.optional += 1;
            if !self.rules.with_optional {
                return;
            }
        }
        report.findings.extend(findings);
    }

    fn has_example(&self) -> bool {
        !self.project.examples.is_empty()
    }

    /// What is wrong with the places in `uses`, which all need the variable or all
    /// can do without it.
    fn missing(
        &self,
        name: &str,
        variable: &Variable,
        uses: &[&Use],
        is_optional: bool,
    ) -> Vec<Finding> {
        let nothing = Mentions::default();
        let mentions = self.mentions.get(name).unwrap_or(&nothing);
        let given = Given::new(variable, mentions);
        // Files, and not every place in them: there can be many.
        let files: BTreeSet<&str> = variable
            .definitions
            .iter()
            .filter(|defined| {
                let is_env = matches!(defined.origin, Origin::EnvFile | Origin::Example);
                is_env && defined.audience != Audience::Private
            })
            .map(|defined| defined.place.path.as_str())
            .chain(variable.commented.iter().map(|place| place.path.as_str()))
            .collect();
        // One use for each file and need: there can be many places.
        let mut reached: HashMap<(&str, bool), bool> = HashMap::new();
        for found in uses {
            let path = found.place.path.as_str();
            reached
                .entry((path, asks_for_itself(found)))
                .or_insert_with(|| {
                    let mut files = files.iter();
                    self.is_everywhere(&given, found)
                        || files.any(|file| self.project.reaches(file, path))
                });
        }
        let is_there = |found: &Use| {
            if found.is_apart {
                given.is_set
            } else {
                reached[&(found.place.path.as_str(), asks_for_itself(found))]
            }
        };
        let places = |uses: &[&Use]| uses.iter().map(|found| found.place.clone()).collect();
        let (there, away): (Vec<&Use>, Vec<&Use>) =
            uses.iter().copied().partition(|found| is_there(found));
        let mut findings = Vec::new();
        if !away.is_empty() {
            findings.push(Finding {
                problem: Problem::Undefined,
                name: name.to_owned(),
                is_certain: !given.is_exported && is_certain(name, variable, &away),
                uses: places(&away),
                definitions: self::places(variable),
                example: self
                    .project
                    .nearest_example(&away[0].place.path)
                    .map(|example| example.path.clone()),
                similar: if variable.definitions.is_empty() {
                    self.similar(name)
                } else {
                    None
                },
                is_optional,
                reader: Reader::of(&away),
                inferred_in: inferred_in(&away),
            });
        }
        // For each example file, the uses that it should have covered.
        let mut missing: BTreeMap<&str, Vec<&Use>> = BTreeMap::new();
        let mut examples: HashMap<&str, Option<&str>> = HashMap::new();
        for found in &there {
            if !matches!(found.by, By::Program | By::Compose) || given.is_enough_for(found) {
                continue;
            }
            let path = found.place.path.as_str();
            let example = examples
                .entry(path)
                .or_insert_with(|| self.missing_from(variable, path));
            if let Some(example) = example {
                missing.entry(example).or_default().push(found);
            }
        }
        for (example, uses) in missing {
            findings.push(Finding {
                problem: Problem::Undocumented,
                name: name.to_owned(),
                is_certain: given.is_only_in_workflows
                    && !given.is_exported
                    && is_certain(name, variable, &uses),
                uses: places(&uses),
                definitions: self::places(variable),
                example: Some(example.to_owned()),
                similar: None,
                is_optional,
                reader: Reader::of(&uses),
                inferred_in: inferred_in(&uses),
            });
        }
        findings
    }

    /// Whether something gives the variable to the place, wherever that is.
    fn is_everywhere(&self, given: &Given, found: &Use) -> bool {
        // An example file is where what only a step has should be. Without one,
        // nothing else would tell that the program lacks it.
        let is_told = || {
            let example = self.project.nearest_example(&found.place.path);
            found.by != By::Program || example.is_some()
        };
        given.is_set_for(found)
            || !asks_for_itself(found) && (given.is_shared || given.is_in_step && is_told())
    }

    /// The example file that should have the variable that `path` uses, when
    /// it is in none that belongs to it.
    fn missing_from(&self, variable: &Variable, path: &str) -> Option<&str> {
        let nearest = self.project.nearest_example(path)?;
        let documented = variable
            .definitions
            .iter()
            .filter(|defined| defined.audience == Audience::Readers)
            .map(|defined| &defined.place)
            .chain(&variable.commented);
        // A part of the project with an example of its own has everything in
        // there or in one above it. The rest can use any of them.
        let is_part = !nearest.directory.is_empty() && is_above(&nearest.directory, path);
        for place in documented {
            let directory = place.path.rsplit_once('/').map_or("", |(before, _)| before);
            let is_shared = !is_part && self.project.reaches(&place.path, path);
            if is_shared || is_above(directory, path) {
                return None;
            }
        }
        Some(&nearest.path)
    }

    fn is_used(&self, name: &str, variable: &Variable) -> bool {
        !variable.uses.is_empty()
            || is_consumed(name)
            || self.project.is_laravel && is_laravel(name)
            || self.is_mentioned(name)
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
                is_certain: false,
                uses: Vec::new(),
                definitions: own,
                example: None,
                similar: None,
                is_optional: false,
                reader: Reader::Code,
                inferred_in: None,
            });
        }
        let mut blocks: BTreeMap<(&str, usize), Vec<&Defined>> = BTreeMap::new();
        for defined in &variable.definitions {
            if defined.block != usize::MAX {
                blocks
                    .entry((&defined.place.path, defined.block))
                    .or_default()
                    .push(defined);
            }
        }
        for places in blocks.into_values().filter(|places| places.len() > 1) {
            report.findings.push(Finding {
                problem: Problem::Duplicate,
                name: name.to_owned(),
                is_certain: places
                    .iter()
                    .any(|defined| defined.is_changed && defined.audience != Audience::Private),
                uses: Vec::new(),
                definitions: places.iter().map(|defined| defined.place.clone()).collect(),
                example: None,
                similar: None,
                is_optional: false,
                reader: Reader::Code,
                inferred_in: None,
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

/// What gives a variable a value, apart from env files.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one answers a question of its own"
)]
struct Given {
    is_set: bool,
    is_set_by_code: bool,
    /// By something that is no pipeline.
    is_set_here: bool,
    is_exported: bool,
    /// The code starts what uses the variable.
    is_run_by_code: bool,
    /// A Compose file, a whole job or another configuration has it.
    is_shared: bool,
    is_in_step: bool,
    /// A deployed program gets it, and nothing here sets one up.
    is_only_deployed: bool,
    /// A workflow alone gives nothing to who starts the program elsewhere.
    is_only_in_workflows: bool,
}

impl Given {
    fn new(variable: &Variable, mentions: &Mentions) -> Self {
        let has = |origins: &[Origin]| {
            let mut definitions = variable.definitions.iter();
            definitions.any(|defined| origins.contains(&defined.origin))
        };
        let sets = |is_wanted: fn(&Setting) -> bool| variable.sets.iter().any(is_wanted);
        let is_program = variable.uses.iter().any(|found| found.by == By::Program);
        // Code that names what only a Compose file or a script uses, runs it.
        let is_run_by_code = !is_program && mentions.is_in_code;
        let is_assigned = mentions.assigned.is_some();
        let is_in_jobs = variable
            .definitions
            .iter()
            .any(|defined| defined.origin == Origin::Workflow && !defined.is_in_step);
        Self {
            is_set: !variable.sets.is_empty(),
            is_set_by_code: sets(|set| set.by != By::Script),
            is_set_here: sets(|set| {
                let kind = kind::of(&set.place.path, "");
                !matches!(kind, Kind::Workflow | Kind::GitLab)
            }),
            is_exported: sets(|set| set.is_exported),
            is_run_by_code,
            is_shared: is_assigned || is_run_by_code || is_in_jobs || has(&[Origin::Compose]),
            is_in_step: variable
                .definitions
                .iter()
                .any(|defined| defined.is_in_step),
            is_only_deployed: mentions.is_deployed && !has(&[Origin::EnvFile, Origin::Compose]),
            is_only_in_workflows: !is_assigned
                && !has(&[Origin::EnvFile, Origin::Compose, Origin::Example]),
        }
    }

    /// A script gives its variables to its own commands. The program has them only
    /// when the script starts it, and somebody may start it without.
    fn is_set_for(&self, found: &Use) -> bool {
        match found.by {
            By::Program => self.is_set_by_code,
            By::Compose if asks_for_itself(found) => self.is_set_here,
            _ => self.is_set,
        }
    }

    /// Whether the example file has no need to list the variable for this use.
    fn is_enough_for(&self, found: &Use) -> bool {
        let is_given = self.is_only_deployed || self.is_run_by_code;
        self.is_set_for(found) || is_given && !asks_for_itself(found)
    }
}

/// The file of the first use, when every use that fails is inferred.
fn inferred_in(uses: &[&Use]) -> Option<String> {
    let mut failing = uses.iter().filter(|found| found.need >= Need::Strict);
    let first = uses.first()?;
    failing
        .all(|found| found.is_inferred)
        .then(|| first.place.path.clone())
}

/// A program that runs does not miss this many variables in one file. Rather, a
/// class or a function in it was not understood, so none of them is certain.
fn doubt_many(findings: &mut [Finding]) {
    const MANY: usize = 10;
    let mut counts: HashMap<String, usize> = HashMap::new();
    let certain = findings.iter().filter(|finding| finding.is_certain);
    for path in certain.filter_map(|finding| finding.inferred_in.clone()) {
        *counts.entry(path).or_default() += 1;
    }
    for finding in findings {
        let path = finding.inferred_in.as_ref();
        finding.is_certain &=
            path.is_none_or(|path| counts.get(path).is_none_or(|count| *count <= MANY));
    }
}

/// Whether one of these uses stops the program when the variable is missing, and
/// no code anywhere says that it can do without.
fn is_certain(name: &str, variable: &Variable, uses: &[&Use]) -> bool {
    let is_program = |found: &&Use| matches!(found.by, By::Program | By::Compose);
    let has_fallback = variable
        .uses
        .iter()
        .any(|found| found.by == By::Program && found.need == Need::Optional);
    !has_fallback
        && !is_choice(name)
        && uses
            .iter()
            .copied()
            .any(|found| is_program(&found) && found.need >= Need::Strict)
}

/// Whether Compose stops at the place and says what is missing, as in
/// `${NAME:?no name}`. It takes the variable from an env file or the shell. What
/// a container, a workflow or a chart gets does not help it.
fn asks_for_itself(found: &Use) -> bool {
    found.by == By::Compose && found.need == Need::Required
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
