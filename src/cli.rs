//! The command line: arguments in, output and exit code out.

use std::fmt::Display;
use std::io::{self, BufWriter, IsTerminal, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, ColorChoice, CommandFactory, Parser, Subcommand, ValueEnum};

use crate::check::{Finding, Problem as Wrong, Reader, Rules, check};
use crate::example;
use crate::pattern::Pattern;
use crate::problem::{Note, escape};
use crate::project::Project;
use crate::report::{self, Format};

const FAILED: u8 = 1;
const WRONG_USAGE: u8 = 2;
const FOUND: u8 = 1;
const NOT_FINISHED: u8 = 3;

const HELP: &str = "\
Examples:
  envstray check
  envstray example --dry-run
  envstray list --name 'STRIPE_*'

Exit codes:
  0  nothing is certainly wrong, or done
  1  check found something certain, or another command failed
  2  wrong usage
  3  check could not read everything";

const CHECK_HELP: &str = "\
A variable is reported as:
  undefined     code uses it without a fallback, and nothing defines it
  undocumented  code uses it without a fallback, and the example file lacks it
  unused        an env file, a Compose file or a workflow defines it, and no use
                of it was found
  duplicate     one file defines it twice

A missing variable is certain when the code stops without it, and an env file
that everybody has, such as .env.example, is above that code and lacks it. It is
also certain when a Compose file stops without it. A duplicate is certain when
the two values differ. Everything else is only shown: the code may be able to do
without, or the project may not say what it needs. When the example file is
complete, --strict fails for a new variable of any kind. What only scripts and
workflows use is shown with --verbose and never fails.

What only a file that git ignores defines, such as .env, counts as undefined,
because nobody else has that file.

With --json every line is one object:
  problem      one of the four words above
  name         the variable
  certain      whether it is certain
  optional     whether the code has a fallback, which only --optional reports
  uses         path and line of every use that the problem is about
  definitions  path and line of every definition. Of an undefined variable,
               those that do not count
  example      the example file that lacks it, or null
  similar      a defined name that looks like it, or null

No value in an env file or a Compose file is printed. In a shell script every
$NAME is taken for a variable, also inside a password.

Exit codes:
  0  nothing certain found
  1  something certain found, or with --strict anything that is missing or
     defined twice
  2  wrong usage
  3  not everything could be read

Examples:
  envstray check
  envstray check --strict --ignore 'LEGACY_*' apps/web";

const LIST_HELP: &str = "\
With --json every line is one object:
  name         the variable
  optional     whether every use of it has a fallback
  uses         path and line of every use
  definitions  path and line of every definition

Exit codes:
  0  done
  1  not everything could be read
  2  wrong usage

Example:
  envstray list --name 'STRIPE_*'";

const EXAMPLE_HELP: &str = "\
Every name that the code needs is added without a value, below the path of a
file that uses it. What is in the example file stays as it is. A project with
several example files gets each name in the nearest one. Without any,
.env.example is made. --dry-run fails where the real run would.

Exit codes:
  0  done
  1  something could not be read or written
  2  wrong usage

Example:
  envstray example --dry-run";

/// Finds environment variables that code uses and nothing defines, that are
/// defined and never used, or that the example file leaves out
#[derive(Debug, Parser)]
#[command(name = "envstray", version, after_help = HELP)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// When to use colour
    #[arg(long, global = true, value_name = "WHEN", default_value = "auto")]
    color: ColorChoice,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Report variables that are undefined, undocumented, unused or duplicate
    #[command(after_help = CHECK_HELP)]
    Check(Check),
    /// List every variable with the places that use and define it
    #[command(after_help = LIST_HELP)]
    List(List),
    /// Add the missing names to the example file, without values
    #[command(after_help = EXAMPLE_HELP)]
    Example(Complete),
    /// Print the completion script for a shell
    Completions { shell: clap_complete::Shell },
    /// Print the manual page of the program or of one command
    Man { command: Option<Page> },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Page {
    Check,
    List,
    Example,
}

#[derive(Debug, Args)]
struct Check {
    #[command(flatten)]
    selection: Selection,
    /// Also report variables that the code has a fallback for
    #[arg(long)]
    optional: bool,
    /// Exit with 1 for everything reported, except what is only unused
    #[arg(long)]
    strict: bool,
    /// Leave out variables with this name. * and ? are wildcards
    #[arg(long, value_name = "NAME")]
    ignore: Vec<Pattern>,
    /// Report only this problem. Can be given more than once
    #[arg(long, value_name = "PROBLEM")]
    only: Vec<Wrong>,
    /// Write one JSON object per line
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct List {
    #[command(flatten)]
    selection: Selection,
    /// List only variables with this name. * and ? are wildcards
    #[arg(long, value_name = "NAME")]
    name: Vec<Pattern>,
    /// Write one JSON object per line
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct Complete {
    #[command(flatten)]
    selection: Selection,
    /// Also add variables that the code has a fallback for, commented out
    #[arg(long)]
    optional: bool,
    /// Leave out variables with this name. * and ? are wildcards
    #[arg(long, value_name = "NAME")]
    ignore: Vec<Pattern>,
    /// Show what would be added and change nothing
    #[arg(long)]
    dry_run: bool,
}

#[derive(Debug, Args)]
struct Selection {
    /// Directory of the project
    #[arg(value_name = "PATH", default_value = ".")]
    path: PathBuf,
    /// Leave out files and directories with this name. * and ? are wildcards
    #[arg(long, value_name = "NAME")]
    exclude: Vec<Pattern>,
    /// Write only errors to stderr
    #[arg(long, short, conflicts_with = "verbose")]
    quiet: bool,
    /// Also tell what was left out or could not be understood
    #[arg(long, short)]
    verbose: bool,
}

/// Runs the program with the arguments of the process.
pub fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return explain(&error),
    };
    let is_colored = is_colored(cli.color);
    let result = match &cli.command {
        Command::Check(check) => run_check(check, is_colored),
        Command::List(list) => run_list(list, is_colored),
        Command::Example(complete) => run_example(complete),
        Command::Completions { shell } => print(&completions(*shell)),
        Command::Man { command } => manual(*command).and_then(|page| print(&page)),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            complain(&format!("cannot write the output: {error}"));
            ExitCode::from(match cli.command {
                Command::Check(_) => NOT_FINISHED,
                _ => FAILED,
            })
        }
    }
}

fn is_colored(choice: ColorChoice) -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    match choice {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => {
            let is_dumb = std::env::var_os("TERM").is_some_and(|term| term == "dumb");
            io::stdout().is_terminal() && !is_dumb && !is_set("NO_COLOR")
        }
    }
}

/// Prints help and version to stdout, and wrong usage to stderr with the usage
/// line, which the parser leaves out for some errors.
fn explain(error: &clap::Error) -> ExitCode {
    let message = error.to_string();
    if !error.use_stderr() {
        return match io::stdout().write_all(message.as_bytes()) {
            Err(error) if error.kind() != io::ErrorKind::BrokenPipe => ExitCode::from(FAILED),
            _ => ExitCode::SUCCESS,
        };
    }
    let mut stderr = io::stderr();
    let _ = stderr.write_all(message.as_bytes());
    if !message.contains("Usage: ") {
        let _ = writeln!(stderr, "\n{}", usage());
    }
    ExitCode::from(WRONG_USAGE)
}

/// The usage line of the command that was given, or of the program.
fn usage() -> clap::builder::StyledStr {
    let mut program = Cli::command();
    program.build();
    let name = std::env::args_os().nth(1).unwrap_or_default();
    match program.find_subcommand_mut(name) {
        Some(command) => command.render_usage(),
        None => program.render_usage(),
    }
}

/// Writes a message to stderr. There is nowhere to report a failure to do so.
fn complain(message: &impl Display) {
    let _ = writeln!(io::stderr(), "envstray: {message}");
}

fn print(content: &[u8]) -> io::Result<u8> {
    io::stdout().write_all(content)?;
    Ok(0)
}

fn completions(shell: clap_complete::Shell) -> Vec<u8> {
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "envstray", &mut script);
    script
}

fn manual(page: Option<Page>) -> io::Result<Vec<u8>> {
    let mut program = Cli::command().disable_help_subcommand(true);
    program.build();
    let name = match page {
        None => None,
        Some(Page::Check) => Some("check"),
        Some(Page::List) => Some("list"),
        Some(Page::Example) => Some("example"),
    };
    let command = match name.and_then(|name| program.find_subcommand(name)) {
        Some(command) => command.clone(),
        None => program,
    };
    let mut page = Vec::new();
    clap_mangen::Man::new(command).render(&mut page)?;
    Ok(page)
}

impl Selection {
    /// Reads the project, and tells about everything that went wrong. Returns
    /// whether that was nothing.
    fn read(&self) -> (Option<Project>, bool) {
        const MOST: NonZeroUsize = NonZeroUsize::MIN.saturating_add(7);
        let processors = std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        let project = match Project::read(&self.path, &self.exclude, processors.min(MOST)) {
            Ok(project) => project,
            Err(problem) => {
                complain(&problem);
                return (None, false);
            }
        };
        project.problems.iter().for_each(complain);
        for note in &project.notes {
            let is_worth_it = !matches!(
                note,
                Note::Computed(..) | Note::Data(..) | Note::TooLarge(..)
            );
            if self.verbose || (is_worth_it && !self.quiet) {
                complain(note);
            }
        }
        let is_complete = project.problems.is_empty();
        (Some(project), is_complete)
    }
}

fn format(is_json: bool, is_colored: bool) -> Format {
    if is_json {
        Format::Json
    } else {
        Format::Text { is_colored }
    }
}

fn run_check(options: &Check, is_colored: bool) -> io::Result<u8> {
    let (project, is_complete) = options.selection.read();
    let Some(project) = project else {
        return Ok(NOT_FINISHED);
    };
    let rules = Rules {
        with_optional: options.optional,
        with_scripts: options.selection.verbose,
        ignore: options.ignore.clone(),
        only: options.only.clone(),
    };
    let result = check(&project, &rules);
    let fails = |finding: &Finding| {
        let is_for_all = finding.problem != Wrong::Unused && finding.reader != Reader::Scripts;
        finding.is_certain || options.strict && is_for_all
    };
    let code = if !is_complete {
        NOT_FINISHED
    } else if result.findings.iter().any(fails) {
        FOUND
    } else {
        0
    };
    let mut out = BufWriter::new(io::stdout().lock());
    let written = report::findings(&mut out, &result.findings, format(options.json, is_colored))
        .and_then(|()| out.flush());
    match written {
        // Nobody reads on, which changes nothing about what was found.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => return Ok(code),
        result => result?,
    }
    if !options.selection.quiet {
        complain(&format!(
            "{} with {} in {}",
            problems(&result.findings),
            count(project.variables.len(), "variable"),
            count(project.count(), "file"),
        ));
        if result.optional > 0 && !options.optional {
            complain(&format!(
                "{} with a fallback left out, --optional shows them",
                count(result.optional, "variable")
            ));
        }
        if result.for_scripts > 0 {
            complain(&format!(
                "{} that only scripts and workflows use left out, --verbose shows them",
                count(result.for_scripts, "variable")
            ));
        }
        if result.unlisted > 0 {
            complain(&format!(
                "{} would stop the program, but no .env.example lists what it needs. envstray example makes one",
                count(result.unlisted, "variable")
            ));
        }
        if options.selection.verbose {
            result.assumed.iter().for_each(complain);
        }
    }
    Ok(code)
}

fn run_list(options: &List, is_colored: bool) -> io::Result<u8> {
    let (project, is_complete) = options.selection.read();
    let Some(project) = project else {
        return Ok(FAILED);
    };
    let mut out = BufWriter::new(io::stdout().lock());
    let format = format(options.json, is_colored);
    let is_wanted = |name: &str| {
        options.name.is_empty() || options.name.iter().any(|pattern| pattern.matches(name))
    };
    for (name, variable) in &project.variables {
        let is_empty =
            variable.uses.is_empty() && variable.definitions.is_empty() && variable.sets.is_empty();
        if is_wanted(name) && !is_empty {
            report::variable(&mut out, name, variable, format)?;
        }
    }
    out.flush()?;
    Ok(if is_complete { 0 } else { FAILED })
}

fn run_example(options: &Complete) -> io::Result<u8> {
    let (project, is_complete) = options.selection.read();
    let Some(mut project) = project else {
        return Ok(FAILED);
    };
    let rules = Rules {
        with_optional: options.optional,
        with_scripts: false,
        ignore: options.ignore.clone(),
        only: Vec::new(),
    };
    let mut code = if is_complete { 0 } else { FAILED };
    let mut total = 0;
    let verb = if options.dry_run {
        "would add"
    } else {
        "added"
    };
    for addition in example::plan(&mut project, &rules) {
        match example::write(project.root(), &addition, options.dry_run) {
            Ok(names) => {
                total += names.len();
                let mut out = io::stdout().lock();
                for name in names {
                    writeln!(out, "{verb} {} to {}", name.name, escape(&addition.path))?;
                }
            }
            Err(problem) => {
                complain(&problem);
                code = FAILED;
            }
        }
    }
    if total == 0 && code == 0 && !options.selection.quiet {
        complain(&"nothing is missing");
    }
    Ok(code)
}

/// `2 certain and 1 possible problem`
fn problems(findings: &[Finding]) -> String {
    let certain = findings.iter().filter(|finding| finding.is_certain).count();
    match (certain, findings.len() - certain) {
        (0, 0) => count(0, "problem"),
        (0, possible) => count(possible, "possible problem"),
        (certain, 0) => count(certain, "certain problem"),
        (certain, possible) => {
            format!(
                "{certain} certain and {}",
                count(possible, "possible problem")
            )
        }
    }
}

/// `1 file` or `2 files`.
fn count(number: usize, what: &str) -> String {
    let end = if number == 1 { "" } else { "s" };
    format!("{number} {what}{end}")
}
