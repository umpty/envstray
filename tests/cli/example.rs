use std::fs;

use crate::common::Tree;

const CODE: &str =
    "f(process.env.STRIPE_KEY)\nf(process.env.PORT_NUMBER ?? 3000)\nf(process.env.API_HOST)\n";

#[test]
fn makes_a_file_without_values() {
    let tree = Tree::new(&[
        ("src/a.js", CODE),
        (".env", "STRIPE_KEY=sk_live_1\nAPI_HOST=internal\n"),
        (
            "src/b.py",
            "import os\nos.environ['API_HOST']\nos.environ['TOKEN_ID']\n",
        ),
    ]);
    let run = tree.run(&["example"]);
    // `.env` defines two of them, so only an example file can lack them.
    assert_eq!(run.stdout, "added TOKEN_ID to .env.example\n");
    let run = tree.run(&["example"]);
    assert_eq!(
        run.stdout,
        "added API_HOST to .env.example\nadded STRIPE_KEY to .env.example\n"
    );
    assert_eq!(run.code, Some(0));
}

#[test]
fn completes_a_file_and_keeps_what_is_in_it() {
    let before = "# mine\r\nOLD='multi\r\nline'\r\nSTRIPE_KEY=placeholder";
    let tree = Tree::new(&[("src/a.js", CODE), (".env.example", before)]);
    let run = tree.run(&["example", "--dry-run", "--optional"]);
    let expected = "would add API_HOST to .env.example\nwould add PORT_NUMBER to .env.example\n";
    assert_eq!((run.stdout.as_str(), run.code), (expected, Some(0)));
    assert_eq!(tree.read(".env.example"), before);
    let run = tree.run(&["example", "--optional"]);
    assert_eq!(run.stdout, expected.replace("would add", "added"));
    let after = format!("{before}\r\n\r\n# src/a.js\r\nAPI_HOST=\r\n# PORT_NUMBER=\r\n");
    assert_eq!(tree.read(".env.example"), after);
    let run = tree.run(&["example", "--optional"]);
    assert_eq!((run.stdout.as_str(), run.code), ("", Some(0)));
    assert_eq!(run.stderr, "envstray: nothing is missing\n");
    assert_eq!(tree.read(".env.example"), after);
    assert_eq!(tree.findings(&["--optional", "--ignore", "OLD"]), [""; 0]);
}

#[test]
fn each_name_goes_into_the_nearest_file() {
    let tree = Tree::new(&[
        (
            "web/a.js",
            "f(process.env.WEB_ID)\nf(process.env.SHARED_ID)\n",
        ),
        ("web/.env.example", ""),
        (
            "api/a.js",
            "f(process.env.API_ID)\nf(process.env.SHARED_ID)\n",
        ),
        (".env.example", "OTHER=\n"),
    ]);
    assert_eq!(tree.run(&["example", "--quiet"]).code, Some(0));
    assert_eq!(
        tree.read("web/.env.example"),
        "# web/a.js\nSHARED_ID=\nWEB_ID=\n"
    );
    assert_eq!(
        tree.read(".env.example"),
        "OTHER=\n\n# api/a.js\nAPI_ID=\nSHARED_ID=\n"
    );
}

#[test]
fn leaves_out_what_only_scripts_use_and_what_is_ignored() {
    let tree = Tree::new(&[
        ("a.js", CODE),
        ("scripts/release.sh", "publish \"$RELEASE_TOKEN\"\n"),
    ]);
    let run = tree.run(&["example", "--ignore", "STRIPE_*"]);
    assert_eq!(run.stdout, "added API_HOST to .env.example\n");
    assert_eq!(tree.read(".env.example"), "# a.js\nAPI_HOST=\n");
}

#[test]
fn a_file_name_cannot_add_a_line() {
    if cfg!(windows) {
        return;
    }
    let tree = Tree::new(&[("a\nEVIL=1\n.js", "f(process.env.STRIPE_KEY)\n")]);
    tree.run(&["example"]);
    assert_eq!(
        tree.read(".env.example"),
        "# a\\u{a}EVIL=1\\u{a}.js\nSTRIPE_KEY=\n"
    );
}

#[test]
fn an_open_quote_is_not_written_into() {
    // The last quote is closed by the first one that is added.
    let tree = Tree::new(&[
        ("a'.js", "f(process.env.STRIPE_KEY)\n"),
        (".env.example", "TEXT='never closed\n"),
        ("b.js", "f(process.env.TEXT)\n"),
    ]);
    let run = tree.run(&["example"]);
    assert_eq!(run.code, Some(1));
    let expected = ".env.example:1: not changed, because the quote in this line is never closed";
    assert!(run.stderr.contains(expected), "{}", run.stderr);
    assert_eq!(tree.read(".env.example"), "TEXT='never closed\n");
}

#[test]
fn a_file_that_cannot_be_written_is_told() {
    let tree = Tree::new(&[("a.js", CODE)]);
    fs::create_dir(tree.path(".env.example")).unwrap();
    let run = tree.run(&["example"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(1), ""));
    assert!(
        run.stderr.contains("cannot write .env.example"),
        "{}",
        run.stderr
    );
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_not_followed_for_writing() {
    let outside = Tree::new(&[("shared", "OTHER=\n")]);
    let tree = Tree::new(&[("a.js", CODE)]);
    std::os::unix::fs::symlink(outside.path("shared"), tree.path(".env.example")).unwrap();
    let run = tree.run(&["example"]);
    assert_eq!(run.code, Some(1));
    assert!(
        run.stderr.contains("a link that leads out"),
        "{}",
        run.stderr
    );
    assert_eq!(outside.read("shared"), "OTHER=\n");
}

#[test]
fn many_runs_at_once_add_each_name_once() {
    let tree = Tree::new(&[("a.js", CODE), (".env.example", "OTHER=\n")]);
    let children: Vec<_> = (0..8)
        .map(|_| {
            tree.command(&["example", "--quiet"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let text = tree.read(".env.example");
    assert_eq!(text.matches("STRIPE_KEY=").count(), 1, "{text}");
}
