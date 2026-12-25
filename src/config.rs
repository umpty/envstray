//! Docker Compose files and CI workflows: where they define variables and
//! where they use them.

use std::collections::{HashMap, HashSet};

use crate::read::{Facts, Need, Read, Set, is_loud_name, is_name};
use crate::shell;
use crate::yaml::{Invalid, Scalar, Yaml};

/// A variable that is given a value in a Compose file or a workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) name: String,
    pub(crate) line: u32,
    /// Definitions with the same number are in the same block. Those merged from
    /// elsewhere have the highest number.
    pub(crate) block: usize,
    /// Whether it is meant for the code of this project, and not for a program
    /// that nobody here can look into.
    pub(crate) is_own: bool,
    /// Whether it may be a part of a value instead of a name.
    pub(crate) is_doubtful: bool,
    /// Whether the same block gives it another value before.
    pub(crate) is_changed: bool,
    pub(crate) scope: Scope,
}

/// Who gets a variable that a file defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Program,
    /// One step of a workflow.
    Step,
}

#[derive(Debug, Default)]
pub(crate) struct Config {
    pub(crate) definitions: Vec<Definition>,
    pub(crate) facts: Facts,
    /// Env files that are handed to a program from elsewhere.
    pub(crate) foreign_env_files: Vec<String>,
}

pub(crate) fn compose(text: &str) -> Result<Config, Invalid> {
    let yaml = Yaml::parse(text)?;
    let mut config = Config::default();
    for root in &yaml.roots {
        let Some(services) = yaml.get(*root, "services") else {
            continue;
        };
        for service in yaml.entries(services) {
            let is_own = yaml.get(service.value, "build").is_some();
            if let Some(environment) = yaml.get(service.value, "environment") {
                config.environment(&yaml, environment, is_own);
            }
            if let Some(files) = yaml.get(service.value, "env_file").filter(|_| !is_own) {
                let paths = yaml.items(files).iter().copied().chain([files]);
                let paths = paths.filter_map(|file| {
                    let path = yaml.get(file, "path").unwrap_or(file);
                    yaml.scalar(path)
                });
                let paths: Vec<String> = paths.map(|path| path.text.to_owned()).collect();
                config.foreign_env_files.extend(paths);
            }
        }
    }
    for scalar in yaml.scalars() {
        interpolated(scalar, &mut config.facts);
    }
    Ok(config)
}

/// A workflow or an action of GitHub, Gitea or Forgejo.
pub(crate) fn workflow(text: &str) -> Result<Config, Invalid> {
    let yaml = Yaml::parse(text)?;
    let mut config = Config::default();
    for scalar in yaml.scalars() {
        expressions(scalar, &mut config.facts);
    }
    for root in &yaml.roots {
        config.env(&yaml, *root, true);
        if let Some(steps) = yaml
            .get(*root, "runs")
            .and_then(|runs| yaml.get(runs, "steps"))
        {
            // Whoever uses the action may set more.
            config.steps(&yaml, steps, None);
        }
        let everywhere = names(&yaml, *root);
        let jobs = yaml.get(*root, "jobs");
        for job in jobs.map_or_default(|jobs| yaml.entries(jobs)) {
            config.env(&yaml, job.value, true);
            for foreign in ["container", "services"] {
                let Some(node) = yaml.get(job.value, foreign) else {
                    continue;
                };
                config.env(&yaml, node, false);
                for service in yaml.entries(node) {
                    config.env(&yaml, service.value, false);
                }
            }
            if let Some(steps) = yaml.get(job.value, "steps") {
                let mut shared = names(&yaml, job.value);
                shared.extend(&everywhere);
                config.steps(&yaml, steps, Some(&shared));
            }
        }
    }
    Ok(config)
}

/// The pipeline of `GitLab`. Its variables may also be set on the server, so a use
/// says nothing about what is missing.
pub(crate) fn gitlab(text: &str) -> Result<Config, Invalid> {
    let yaml = Yaml::parse(text)?;
    let mut config = Config::default();
    let mut values = HashSet::new();
    for root in &yaml.roots {
        let jobs = yaml.entries(*root).into_iter().map(|entry| entry.value);
        for node in jobs.chain([*root]) {
            if let Some(variables) = yaml.get(node, "variables") {
                config.environment(&yaml, variables, true);
                let scalars = yaml.scalars_in(variables).into_iter();
                values.extend(scalars.map(|scalar| scalar.text.as_ptr()));
            }
        }
    }
    let mut in_values = Facts::default();
    for scalar in yaml.scalars() {
        let is_value = values.contains(&scalar.text.as_ptr());
        let facts = if is_value {
            &mut in_values
        } else {
            &mut config.facts
        };
        script(scalar, facts);
    }
    config.facts.in_values = in_values.reads;
    let reads = config.facts.reads.iter_mut();
    for read in reads.chain(&mut config.facts.in_values) {
        read.need = Need::Optional;
    }
    Ok(config)
}

impl Config {
    fn env(&mut self, yaml: &Yaml, node: usize, is_own: bool) {
        if let Some(environment) = yaml.get(node, "env") {
            self.environment(yaml, environment, is_own);
        }
    }

    /// `shared` has the variables that every step gets from the job.
    fn steps(&mut self, yaml: &Yaml, steps: usize, shared: Option<&HashSet<&str>>) {
        let steps = yaml.items(steps);
        let of_steps: HashSet<&str> = steps.iter().flat_map(|step| names(yaml, *step)).collect();
        for step in steps {
            let run = yaml.get(*step, "run").and_then(|run| yaml.scalar(run));
            let first = self.definitions.len();
            self.env(yaml, *step, run.is_some());
            for definition in &mut self.definitions[first..] {
                definition.scope = Scope::Step;
            }
            let mut own = Facts::default();
            if let Some(run) = run {
                script(run, &mut own);
            }
            if let Some(shared) = shared {
                let mut used = own.reads.clone();
                let mut in_expressions = Facts::default();
                for scalar in yaml.scalars_in(*step) {
                    expressions(scalar, &mut in_expressions);
                }
                used.extend(in_expressions.reads);
                let has = names(yaml, *step);
                self.facts
                    .out_of_reach
                    .extend(used.into_iter().filter(|read| {
                        let name = read.name.as_str();
                        of_steps.contains(name) && !has.contains(name) && !shared.contains(name)
                    }));
            }
            self.facts.reads.append(&mut own.reads);
            self.facts.sets.append(&mut own.sets);
        }
    }

    /// Reads `NAME: value` and `- NAME=value`.
    fn environment(&mut self, yaml: &Yaml, node: usize, is_own: bool) {
        let block = self.definitions.len();
        let mut values: HashMap<&str, &str> = HashMap::new();
        let mut is_changed =
            |name, value| values.insert(name, value).is_some_and(|old| old != value);
        for entry in yaml.entries(node) {
            let value = yaml.scalar(entry.value);
            let is_missing = value.is_some_and(|value| matches!(value.text, "" | "~" | "null"));
            if is_missing {
                self.passed_on(entry.key, entry.line);
            }
            let is_passed_on =
                is_missing || value.is_some_and(|value| is_itself(entry.key, value.text));
            // A key may replace a merged one.
            let block = if entry.is_merged { usize::MAX } else { block };
            if !is_passed_on {
                let text = value.map_or("", |value| value.text);
                let is_changed = !entry.is_merged && is_changed(entry.key, text);
                self.define(entry.key, entry.line, block, is_own, is_changed);
            }
        }
        for item in yaml.items(node) {
            if let Some(Scalar { text, line }) = yaml.scalar(*item) {
                match text.split_once('=') {
                    Some((name, value)) if !is_itself(name, value) => {
                        let is_changed = is_changed(name.trim(), value.trim());
                        self.define(name.trim(), line, block, is_own, is_changed);
                    }
                    Some(_) => {}
                    None => self.passed_on(text.trim(), line),
                }
            }
        }
    }

    fn define(&mut self, name: &str, line: u32, block: usize, is_own: bool, is_changed: bool) {
        if is_name(name) {
            self.definitions.push(Definition {
                name: name.to_owned(),
                line,
                block,
                is_own,
                is_doubtful: false,
                is_changed,
                scope: Scope::Program,
            });
        }
    }

    /// `- NAME` without a value hands on what the shell or `.env` has.
    fn passed_on(&mut self, name: &str, line: u32) {
        if is_name(name) {
            self.facts.reads.push(Read {
                name: name.to_owned(),
                need: Need::Optional,
                line,
            });
        }
    }
}

/// The names in the `env` of a workflow, a job or a step.
fn names(yaml: &Yaml, node: usize) -> HashSet<&str> {
    let environment = yaml.get(node, "env");
    let entries = environment.map_or_default(|environment| yaml.entries(environment));
    entries.into_iter().map(|entry| entry.key).collect()
}

/// Whether `value` is `$NAME`, `${NAME}` or `${NAME:?message}`.
fn is_itself(name: &str, value: &str) -> bool {
    let Some(rest) = value.trim().strip_prefix('$') else {
        return false;
    };
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    let end = rest
        .strip_prefix(name)
        .map(|end| end.trim_start_matches(':'));
    end.is_some_and(|end| matches!(end, "" | "}") || end.starts_with('?'))
}

/// Finds `${NAME}`, `${NAME:-default}` and `$NAME`. `$$` is a dollar sign. With
/// other text around it, `$NAME` can also be a part of a password in which the
/// dollar sign should have been doubled.
fn interpolated(scalar: Scalar<'_>, facts: &mut Facts) {
    let text = scalar.text;
    let lines = Lines::new(scalar);
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(found) = memchr::memchr(b'$', &bytes[at.min(bytes.len())..]) {
        at += found + 1;
        if bytes.get(at) == Some(&b'$') {
            at += 1;
            continue;
        }
        let has_brace = bytes.get(at) == Some(&b'{');
        let start = at + usize::from(has_brace);
        let length = bytes[start.min(bytes.len())..]
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
            .count();
        let end = start + length;
        let Some(name) = text.get(start..end).filter(|name| is_name(name)) else {
            continue;
        };
        let operator = match bytes.get(end) {
            Some(b':') => bytes.get(end + 1),
            other => other,
        };
        let need = match operator {
            Some(b'-' | b'+') if has_brace => Need::Optional,
            Some(b'?') if has_brace => Need::Required,
            _ => Need::Plain,
        };
        let is_whole = end - start + 1 == text.trim().len();
        // Compose refuses a brace that anything else follows.
        let is_closed = matches!(bytes.get(end), Some(b'}' | b':' | b'-' | b'+' | b'?'));
        let is_name = if has_brace { is_closed } else { is_whole };
        let reads = if is_name {
            &mut facts.reads
        } else {
            &mut facts.in_values
        };
        reads.push(Read {
            name: name.to_owned(),
            need,
            line: lines.of(start),
        });
        at = end;
    }
}

/// Finds `env.NAME` inside `${{ }}`, and in a condition, which needs none.
fn expressions(scalar: Scalar<'_>, facts: &mut Facts) {
    let lines = Lines::new(scalar);
    let is_condition = !scalar.text.contains("${{")
        && ["==", "!=", "&&", "||", "!env."]
            .iter()
            .any(|sign| scalar.text.contains(sign));
    for (at, _) in scalar.text.match_indices("env.") {
        let before = &scalar.text[..at];
        let is_inside = before.rfind("${{") > before.rfind("}}");
        if !is_inside && !is_condition {
            continue;
        }
        let rest = &scalar.text[at + 4..];
        let length = rest
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
            .count();
        let is_word = at > 0 && crate::lexer::is_word(scalar.text.as_bytes()[at - 1]);
        if !is_word && is_name(&rest[..length]) {
            facts.reads.push(Read {
                name: rest[..length].to_owned(),
                need: Need::Optional,
                line: lines.of(at),
            });
        }
    }
}

/// Reads a step that runs in a shell.
fn script(scalar: Scalar<'_>, facts: &mut Facts) {
    let text = scalar.text;
    let lines = Lines::new(scalar);
    if text.contains("$env:") {
        for (at, _) in text.match_indices("$env:") {
            let rest = &text[at + 5..];
            let length = rest.bytes().take_while(|byte| crate::lexer::is_word(*byte));
            let name = &rest[..length.count()];
            if is_name(name) {
                facts.reads.push(Read {
                    name: name.to_owned(),
                    need: Need::Optional,
                    line: lines.of(at),
                });
            }
        }
        return;
    }
    // `${{ }}` is replaced before the shell sees the script.
    let shell_text = blank_expressions(text);
    shell::read(&shell_text, |offset| lines.of(offset), facts);
    if text.contains("GITHUB_ENV") {
        // What is written to that file is there in the steps that follow.
        for (at, _) in text.match_indices(['=', '<']) {
            let before = &text[..at];
            let length = before
                .bytes()
                .rev()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                .count();
            let name = &before[at - length..];
            // `NAME=JBSWY=` is one assignment.
            let is_first = !before[..at - length].ends_with(['=', '+', '/']);
            if is_loud_name(name) && is_first {
                facts.sets.push(Set {
                    name: name.to_owned(),
                    line: lines.of(at),
                    is_exported: false,
                });
            }
        }
    }
}

fn blank_expressions(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${{") {
        let Some(length) = rest[start..].find("}}") else {
            break;
        };
        let end = start + length + 2;
        result.push_str(&rest[..start]);
        for character in rest[start..end].chars() {
            let blank = if character == '\n' { '\n' } else { 'x' };
            result.extend(std::iter::repeat_n(blank, character.len_utf8()));
        }
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}

/// Finds the line in the file for a place in a text of the document.
struct Lines {
    first: u32,
    starts: Vec<usize>,
}

impl Lines {
    fn new(scalar: Scalar<'_>) -> Self {
        let breaks = memchr::memchr_iter(b'\n', scalar.text.as_bytes());
        Self {
            first: scalar.line,
            starts: breaks.collect(),
        }
    }

    fn of(&self, offset: usize) -> u32 {
        let before = self.starts.partition_point(|start| *start < offset);
        self.first + u32::try_from(before).unwrap_or_default()
    }
}
