use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

pub(crate) const BINARY: &str = env!("CARGO_BIN_EXE_envstray");

/// A project that the program runs in.
pub(crate) struct Tree(TempDir);

impl Tree {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let tree = Self(TempDir::new().unwrap());
        for (path, content) in files {
            tree.write(path, content.as_bytes());
        }
        tree
    }

    pub(crate) fn path(&self, path: impl AsRef<Path>) -> PathBuf {
        self.0.path().join(path)
    }

    pub(crate) fn write(&self, path: impl AsRef<Path>, content: &[u8]) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub(crate) fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    pub(crate) fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(BINARY);
        command
            .current_dir(self.0.path())
            .args(arguments)
            .env_remove("NO_COLOR")
            .env("COLUMNS", "80");
        command
    }

    pub(crate) fn run(&self, arguments: &[&str]) -> Run {
        Run::from(self.command(arguments).output().unwrap())
    }

    /// Runs `check --json` and returns `problem NAME` for each finding.
    pub(crate) fn findings(&self, arguments: &[&str]) -> Vec<String> {
        let run = self.run(&[&["check", "--json"], arguments].concat());
        assert!(matches!(run.code, Some(0 | 1)), "{run:?}");
        run.findings(|_| true)
    }

    /// The same for what is certain, after a look at the exit code. The project
    /// gets an example file when it has none, because nothing is certainly missing
    /// without one.
    pub(crate) fn certain(&self, arguments: &[&str]) -> Vec<String> {
        if !self.path(".env.example").exists() {
            self.write(".env.example", b"LISTED_NAME=\n");
        }
        let run = self.run(&[&["check", "--json"], arguments].concat());
        let found = run.findings(|finding| finding["certain"] == true);
        assert_eq!(run.code, Some(i32::from(!found.is_empty())), "{run:?}");
        found
    }
}

/// What a finished run left behind.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Run {
    /// `problem NAME` for each finding, in the order of the alphabet.
    fn findings(&self, is_wanted: impl Fn(&serde_json::Value) -> bool) -> Vec<String> {
        let findings = self.json();
        let mut found: Vec<(usize, String)> = findings
            .iter()
            .filter(|finding| is_wanted(finding))
            .map(|finding| {
                let text = |key: &str| finding[key].as_str().unwrap();
                let order = ["undefined", "undocumented", "unused", "duplicate"];
                let order = order.iter().position(|one| *one == text("problem"));
                (
                    order.unwrap(),
                    format!("{} {}", text("problem"), text("name")),
                )
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, text)| text).collect()
    }

    pub(crate) fn json(&self) -> Vec<serde_json::Value> {
        let lines = self.stdout.lines();
        lines
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

impl From<Output> for Run {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }
}
