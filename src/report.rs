//! Turns results into text for people or JSON for programs.

use std::io::{self, Write};

use serde::Serialize;

use crate::check::{Finding, Problem, Reader};
use crate::problem::escape;
use crate::project::{Place, Variable};
use crate::read::Need;

/// How many places of one variable are shown to people.
const SHOWN: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Text { is_colored: bool },
    Json,
}

#[derive(Serialize)]
struct FindingJson<'a> {
    problem: Problem,
    name: &'a str,
    certain: bool,
    optional: bool,
    uses: Vec<PlaceJson<'a>>,
    definitions: Vec<PlaceJson<'a>>,
    example: Option<&'a str>,
    similar: Option<&'a str>,
}

#[derive(Serialize)]
struct VariableJson<'a> {
    name: &'a str,
    optional: bool,
    uses: Vec<PlaceJson<'a>>,
    definitions: Vec<PlaceJson<'a>>,
}

#[derive(Serialize)]
struct PlaceJson<'a> {
    path: &'a str,
    line: u32,
}

fn json(places: &[Place]) -> Vec<PlaceJson<'_>> {
    let places = places.iter();
    places
        .map(|place| PlaceJson {
            path: &place.path,
            line: place.line,
        })
        .collect()
}

fn write_json(out: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    out.write_all(b"\n")
}

/// Writes the findings, which are in order of their problem.
pub(crate) fn findings(
    out: &mut impl Write,
    findings: &[Finding],
    format: Format,
) -> io::Result<()> {
    let Format::Text { is_colored } = format else {
        for finding in findings {
            let line = FindingJson {
                problem: finding.problem,
                name: &finding.name,
                certain: finding.is_certain,
                optional: finding.is_optional,
                uses: json(&finding.uses),
                definitions: json(&finding.definitions),
                example: finding.example.as_deref(),
                similar: finding.similar.as_deref(),
            };
            write_json(out, &line)?;
        }
        return Ok(());
    };
    let mut last = String::new();
    let width = findings.iter().map(|finding| finding.name.len()).max();
    let width = width.unwrap_or_default().min(40);
    let mut findings: Vec<&Finding> = findings.iter().collect();
    findings.sort_by_cached_key(|finding| {
        let is_missing = matches!(finding.problem, Problem::Undefined | Problem::Undocumented);
        let problem = (!is_missing).then_some(finding.problem);
        let title = title(finding);
        (!finding.is_certain, problem, title, &finding.name)
    });
    for finding in findings {
        let title = title(finding);
        if title != last {
            if !last.is_empty() {
                writeln!(out)?;
            }
            if is_colored {
                writeln!(out, "\x1b[1m{title}\x1b[0m")?;
            } else {
                writeln!(out, "{title}")?;
            }
            last = title;
        }
        let places = if finding.uses.is_empty() {
            &finding.definitions
        } else {
            &finding.uses
        };
        write!(out, "  {:width$}  {}", finding.name, shown(places))?;
        if let Some(similar) = &finding.similar {
            write!(out, " (similar: {similar})")?;
        }
        // Definitions that do not count: git ignores the file, or it belongs to
        // another program.
        if finding.problem == Problem::Undefined && !finding.definitions.is_empty() {
            write!(out, " (only in {})", shown(&finding.definitions))?;
        }
        if finding.is_optional {
            write!(out, " (optional)")?;
        }
        writeln!(out)?;
    }
    Ok(())
}

fn title(finding: &Finding) -> String {
    match finding.problem {
        Problem::Unused => return "Defined, no use found".to_owned(),
        Problem::Duplicate if finding.is_certain => {
            return "Defined twice with different values".to_owned();
        }
        Problem::Duplicate => return "Defined twice".to_owned(),
        Problem::Undefined | Problem::Undocumented => {}
    }
    let example = finding.example.as_deref().map(escape);
    if finding.is_certain {
        return example.map_or("Required and missing".to_owned(), |example| {
            format!("Required and missing from {example}")
        });
    }
    let by = match finding.reader {
        Reader::Code => "the code",
        Reader::Compose => "Compose",
        Reader::Scripts => "scripts only",
    };
    example.map_or(
        format!("Read by {by}, not defined in the project"),
        |example| format!("Read by {by}, not in {example}"),
    )
}

fn shown(places: &[Place]) -> String {
    let some = places.iter().take(SHOWN);
    let some: Vec<String> = some
        .map(|place| format!("{}:{}", escape(&place.path), place.line))
        .collect();
    let rest = places.len().saturating_sub(SHOWN);
    let more = if rest > 0 {
        format!(" and {rest} more")
    } else {
        String::new()
    };
    format!("{}{more}", some.join(", "))
}

/// Writes one variable with every place that uses or defines it.
pub(crate) fn variable(
    out: &mut impl Write,
    name: &str,
    variable: &Variable,
    format: Format,
) -> io::Result<()> {
    let uses: Vec<Place> = variable
        .uses
        .iter()
        .map(|used| used.place.clone())
        .collect();
    let mut definitions: Vec<Place> = variable
        .definitions
        .iter()
        .map(|defined| defined.place.clone())
        .chain(variable.sets.iter().map(|set| set.place.clone()))
        .collect();
    definitions.sort();
    let is_optional = variable.uses.iter().all(|used| used.need == Need::Optional);
    let Format::Text { is_colored } = format else {
        let line = VariableJson {
            name,
            optional: is_optional,
            uses: json(&uses),
            definitions: json(&definitions),
        };
        return write_json(out, &line);
    };
    if is_colored {
        writeln!(out, "\x1b[1m{name}\x1b[0m")?;
    } else {
        writeln!(out, "{name}")?;
    }
    for (label, places) in [("used", &uses), ("defined", &definitions)] {
        for place in places {
            writeln!(out, "  {label:7}  {}:{}", escape(&place.path), place.line)?;
        }
    }
    Ok(())
}
