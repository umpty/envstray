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
    assert_eq!(
        run.stdout,
        "added API_HOST to .env.example\nadded STRIPE_KEY to .env.example\nadded TOKEN_ID to .env.example\n"
    );
    assert_eq!(run.code, Some(0));
    assert!(!tree.read(".env.example").contains("sk_live"));
    let run = tree.run(&["example"]);
    assert_eq!(run.stderr, "envstray: nothing is missing\n");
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
fn a_link_is_not_followed_for_writing() {
    let outside = Tree::new(&[("shared", "OTHER=\n")]);
    let tree = Tree::new(&[("a.js", CODE)]);
    std::os::unix::fs::symlink(outside.path("shared"), tree.path(".env.example")).unwrap();
    let run = tree.run(&["example"]);
    assert_eq!(run.code, Some(1));
    assert!(
        run.stderr.contains("not changed, because it is a link"),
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

#[test]
fn everything_is_added_in_one_run() {
    let compose = "services:\n  a:\n    build: .\n    environment:\n      IN_COMPOSE: 1\n";
    for env in [".env", ".env.production"] {
        let tree = Tree::new(&[
            (
                "a.js",
                "f(process.env.API_HOST, process.env.API_KEY, process.env.IN_COMPOSE)\n",
            ),
            (env, "API_HOST=1\n"),
            (".gitignore", ".env\n"),
            ("compose.yaml", compose),
        ]);
        let run = tree.run(&["example"]);
        // `.env.production` is for everybody and shows the name already.
        let expected = if env == ".env" { 3 } else { 2 };
        assert_eq!(run.stdout.lines().count(), expected, "{}", run.stdout);
        assert_eq!(
            tree.run(&["example"]).stderr,
            "envstray: nothing is missing\n"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_dry_run_fails_where_the_real_one_does() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let is_root = {
        let tree = Tree::new(&[("a", "")]);
        fs::set_permissions(tree.path("a"), fs::Permissions::from_mode(0o000)).unwrap();
        fs::read(tree.path("a")).is_ok()
    };
    for (name, message) in [
        ("quote", ".env.example:1: not changed, because the quote"),
        ("read only", "cannot write .env.example: Permission denied"),
        ("link", ".env.example: not changed, because it is a link"),
        (
            "dangling",
            ".env.example: not changed, because it is a link",
        ),
        ("directory", "cannot write .env.example"),
        ("read only root", "cannot write .env.example"),
    ] {
        if is_root && name.starts_with("read only") {
            continue;
        }
        let tree = Tree::new(&[("a.js", CODE), ("settings", "OTHER=\n")]);
        let path = tree.path(".env.example");
        match name {
            "quote" => tree.write(".env.example", b"TEXT='open\n"),
            "read only" => {
                tree.write(".env.example", b"");
                fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
            }
            "link" => symlink("settings", &path).unwrap(),
            "dangling" => symlink("nowhere", &path).unwrap(),
            "directory" => fs::create_dir(&path).unwrap(),
            _ => {
                let mode = fs::Permissions::from_mode(0o555);
                fs::set_permissions(tree.path("."), mode).unwrap();
            }
        }
        for arguments in [&["example", "--dry-run"][..], &["example"]] {
            let run = tree.run(arguments);
            assert_eq!(
                (run.code, run.stdout.as_str()),
                (Some(1), ""),
                "{name} {arguments:?}"
            );
            assert!(
                run.stderr.contains(message),
                "{name} {arguments:?} {}",
                run.stderr
            );
        }
        fs::set_permissions(tree.path("."), fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn a_run_waits_for_another_program_with_the_lock() {
    use std::io::Write;
    use std::time::Duration;
    let tree = Tree::new(&[("a.js", CODE), (".env.example", "OTHER=\n")]);
    let mut file = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .open(tree.path(".env.example"))
        .unwrap();
    file.lock().unwrap();
    let mut child = tree.command(&["example", "--quiet"]).spawn().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(child.try_wait().unwrap().is_none(), "it did not wait");
    file.write_all(b"STRIPE_KEY=\n").unwrap();
    file.unlock().unwrap();
    assert!(child.wait().unwrap().success());
    let text = tree.read(".env.example");
    assert_eq!(text.matches("STRIPE_KEY=").count(), 1, "{text}");
    assert_eq!(text.matches("API_HOST=").count(), 1, "{text}");
}
