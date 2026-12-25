//! Measures the budgets of `docs/brief.md` and fails when one is exceeded.
//!
//! Uses a project of 20,000 files in `target/budgets`, which is made on the
//! first run.
#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const BINARY: &str = env!("CARGO_BIN_EXE_envstray");
const FILES: usize = 20_000;
const DIRECTORIES: usize = 500;
const VARIABLES: usize = 400;
const STARTS: usize = 200;
const ROUNDS: usize = 5;
const MAX_START: Duration = Duration::from_millis(50);
const MAX_CHECK: Duration = Duration::from_secs(2);
const MAX_RESIDENT_MIB: u64 = 200;

fn main() -> ExitCode {
    match measure() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) | Err(_) => ExitCode::FAILURE,
    }
}

/// Returns whether every budget is met.
fn measure() -> io::Result<bool> {
    let mut out = io::stdout().lock();
    let tree = tree()?;
    let starts = times(STARTS, &["--version"]);
    let start = starts[STARTS * 99 / 100];
    writeln!(
        out,
        "start, 99th percentile: {start:?}, maximum: {:?}",
        starts[STARTS - 1]
    )?;

    let tree = tree.to_str().unwrap_or_default();
    let checks = times(ROUNDS, &["check", "--quiet", tree]);
    let check = checks[ROUNDS / 2];
    writeln!(
        out,
        "check of {FILES} files, median of {ROUNDS}: {check:?}, from {:?} to {:?}",
        checks[0],
        checks[ROUNDS - 1]
    )?;
    let resident = resident_mib(&["check", "--quiet", tree]);
    writeln!(out, "resident memory of check: {resident:?} MiB")?;

    let is_within = start < MAX_START
        && check < MAX_CHECK
        && resident.is_some_and(|mib| mib < MAX_RESIDENT_MIB);
    writeln!(
        out,
        "{}",
        if is_within {
            "within budget"
        } else {
            "OVER BUDGET"
        }
    )?;
    Ok(is_within)
}

/// The sorted times of a number of runs.
fn times(count: usize, arguments: &[&str]) -> Vec<Duration> {
    let mut times: Vec<Duration> = (0..count).map(|_| time(arguments)).collect();
    times.sort();
    times
}

fn time(arguments: &[&str]) -> Duration {
    let start = Instant::now();
    let status = Command::new(BINARY)
        .args(arguments)
        .stdout(Stdio::null())
        .status()
        .expect("the program starts");
    assert!(status.success(), "{arguments:?}");
    start.elapsed()
}

/// Asks the `time` of the system, which reports bytes on macOS and KiB on Linux.
fn resident_mib(arguments: &[&str]) -> Option<u64> {
    let (option, label, unit) = if cfg!(target_os = "macos") {
        ("-l", "maximum resident set size", 1024 * 1024)
    } else {
        ("-v", "Maximum resident set size", 1024)
    };
    let output = Command::new("/usr/bin/time")
        .arg(option)
        .arg(BINARY)
        .args(arguments)
        .output()
        .ok()?;
    let report = String::from_utf8(output.stderr).ok()?;
    let line = report.lines().find(|line| line.contains(label))?;
    let number = line
        .split_whitespace()
        .find_map(|word| word.parse::<u64>().ok())?;
    Some(number / unit)
}

/// Files of 1 to 16 KiB in six languages, of which every fifth reads a
/// variable. The example file has them all, so nothing is reported.
fn tree() -> io::Result<PathBuf> {
    const LANGUAGES: [(&str, &str, &str); 6] = [
        (
            "ts",
            "const key = process.env.NAME;\n",
            "export function part(a: string) {\n  return a.split(\",\").map((one) => `${one}/${a}`); // a part\n}\n",
        ),
        (
            "py",
            "import os\nkey = os.environ[\"NAME\"]\n",
            "def part(a, b=None):\n    \"\"\"One part of it.\"\"\"\n    return [f\"{one}/{b}\" for one in a.split(\",\")]\n",
        ),
        (
            "go",
            "package a\nvar key = os.Getenv(\"NAME\")\n",
            "func part(a string) []string {\n\treturn strings.Split(a, \",\") // a part\n}\n",
        ),
        (
            "rs",
            "fn key() -> String { std::env::var(\"NAME\").unwrap() }\n",
            "fn part<'a>(a: &'a str) -> Vec<&'a str> {\n    a.split(',').collect()\n}\n",
        ),
        (
            "php",
            "<?php\n$key = getenv('NAME');\n",
            "function part(string $a): array {\n    return explode(',', $a); // a part\n}\n",
        ),
        (
            "rb",
            "KEY = ENV.fetch(\"NAME\")\n",
            "def part(a)\n  a.split(\",\").map { |one| \"#{one}/a\" }\nend\n",
        ),
    ];
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/budgets");
    if tree.join("complete").exists() {
        return Ok(tree);
    }
    for file in 0..FILES {
        let (extension, read, part) = LANGUAGES[file % LANGUAGES.len()];
        let directory = tree.join(format!("part{}", file % DIRECTORIES));
        fs::create_dir_all(&directory)?;
        let mut text = if file % 5 == 0 {
            read.replace("NAME", &name(file / 5 % VARIABLES))
        } else if extension == "php" {
            "<?php\n".to_owned()
        } else {
            String::new()
        };
        text.push_str(&part.repeat((1 + file % 16) * 1024 / part.len()));
        fs::write(directory.join(format!("file{file}.{extension}")), text)?;
    }
    let mut example = String::new();
    for number in 0..VARIABLES {
        writeln!(example, "{}=", name(number)).map_err(io::Error::other)?;
    }
    fs::write(tree.join(".env.example"), example)?;
    fs::write(tree.join("complete"), "")?;
    Ok(tree)
}

fn name(number: usize) -> String {
    format!("BUDGET_{number}_KEY")
}
