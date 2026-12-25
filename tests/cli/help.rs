use std::io::Read as _;
use std::process::Stdio;

use crate::common::Tree;

#[test]
fn prints_the_version() {
    let run = Tree::new(&[]).run(&["--version"]);
    let expected = format!("envstray {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!((run.stdout, run.code), (expected, Some(0)));
}

#[test]
fn help_describes_every_option() {
    let tree = Tree::new(&[]);
    for (name, arguments) in [
        ("program", &["--help"][..]),
        ("check", &["check", "--help"]),
        ("list", &["list", "--help"]),
        ("example", &["example", "--help"]),
    ] {
        let run = tree.run(arguments);
        assert_eq!(run.code, Some(0));
        insta::assert_snapshot!(name, run.stdout.replace("envstray.exe", "envstray"));
    }
}

#[test]
fn prints_completions_and_manual_pages() {
    let tree = Tree::new(&[]);
    for (arguments, expected) in [
        (&["completions", "bash"][..], "--optional"),
        (&["completions", "zsh"], "--optional"),
        (&["completions", "fish"], "optional"),
        (&["man"], "envstray"),
        (&["man", "check"], "ignore"),
        (&["man", "list"], "exclude"),
        (&["man", "example"], "dry\\-run"),
    ] {
        let run = tree.run(arguments);
        assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""));
        assert!(
            run.stdout.contains(expected),
            "{arguments:?}: {}",
            run.stdout
        );
    }
}

#[test]
fn wrong_usage_shows_the_usage_line() {
    let tree = Tree::new(&[]);
    for (arguments, part) in [
        (&[][..], "Usage: "),
        (&["check", "--jsno"], "--json"),
        (&["checks"], "'check'"),
        (&["check", "--only", "nothing"], "undefined"),
        (&["check", "--ignore", "a/b"], "without a /"),
        (&["check", "--quiet", "--verbose"], "cannot be used with"),
        (&["check", "a", "b"], "unexpected argument"),
    ] {
        let run = tree.run(arguments);
        assert_eq!(
            (run.code, run.stdout.as_str()),
            (Some(2), ""),
            "{arguments:?}"
        );
        assert!(run.stderr.contains(part), "{arguments:?}: {}", run.stderr);
        assert!(
            run.stderr.contains("Usage: "),
            "{arguments:?}: {}",
            run.stderr
        );
    }
}

#[test]
fn a_closed_pipe_is_the_end_of_output() {
    let code: Vec<String> = (0..20_000)
        .map(|n| format!("f(process.env.A_{n})\n"))
        .collect();
    let code = code.concat();
    let strict = "import os\nos.environ['B_KEY']\n";
    let tree = Tree::new(&[("a.js", &code), ("b.py", strict), (".env.example", "")]);
    for (arguments, expected) in [(["check", "--json"], 1), (["list", "--json"], 0)] {
        let mut command = tree.command(&arguments);
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut start = [0; 10];
        child.stdout.take().unwrap().read_exact(&mut start).unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(expected));
        assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    }
}
