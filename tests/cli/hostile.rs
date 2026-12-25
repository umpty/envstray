use std::time::{Duration, Instant};

use crate::common::Tree;

/// Far more than any of these takes, also on a busy machine without
/// optimization, and far less than work that grows with the square.
const PATIENCE: Duration = Duration::from_secs(20);

#[test]
fn repeated_openings_take_linear_time() {
    const SIZE: usize = 300_000;
    let patterns: [(&str, &[&str]); 9] = [
        (
            "a.js",
            &[
                "'",
                "`${",
                "/*",
                "(",
                "\\'",
                "/",
                "{\"",
                "process.env[",
                "f(process.env.A)\n",
                "a=process.env\n",
                "function a(b)",
            ],
        ),
        (
            "a.py",
            &[
                "f\"{",
                "\"\"\"",
                "class A(B):\n x:",
                "def a(b):",
                "'\\",
                "os.environ[",
                "f(os.environ['A']),",
                "if a:\n",
            ],
        ),
        (
            "a.rb",
            &[
                "<<A ",
                "%w(",
                "\"#{",
                "<<A\n",
                "=begin",
                "ENV[",
                "/a",
                "ENV['A'] || ",
                "raise e if ENV['A']\n",
            ],
        ),
        (
            "a.php",
            &[
                "<?php \"$a ",
                "<?php <<<A ",
                "<?php ",
                "{{",
                "{{}}",
                "@if\n",
                "\"{$",
                "\"$a[",
                "<?php env(",
            ],
        ),
        ("a.go", &["`", "/*", "env:\"", "os.Getenv(", "if a := b;"]),
        (
            "a.rs",
            &[
                "r#\"",
                "'a",
                "/*",
                "#[arg(env",
                "env::var(",
                "env::var(\"AB\").unwrap_or_else(|_| ",
            ],
        ),
        (
            "a.sh",
            &["$(", "${A:-", "\"", "`", "<<A\n", "((", "A=", "[ -z $A "],
        ),
        (
            ".env",
            &[
                "A=\"",
                "A='",
                "A=`x\n",
                "A=\"\"\"\n",
                "A=-----BEGIN \n",
                "$",
                "#A=",
                "A={\n",
                "A={}\n",
                "A=$(\n",
                "what\nA=\n",
            ],
        ),
        (
            "compose.yaml",
            &["[", "- ", "a: {", "&a ", "*a ", "${", "\"", "? ", "- a:\n "],
        ),
    ];
    for (path, openings) in patterns {
        for opening in openings {
            let tree = Tree::new(&[(path, &opening.repeat(SIZE / opening.len()))]);
            let start = Instant::now();
            let run = tree.run(&["check", "--quiet"]);
            assert!(
                matches!(run.code, Some(0 | 1)),
                "{path} {opening:?} {:?} {}",
                run.code,
                run.stderr
            );
            let time = start.elapsed();
            assert!(time < PATIENCE, "{path} {opening:?} {time:?}");
        }
    }
}

#[test]
fn many_places_of_one_name_take_linear_time() {
    const COUNT: usize = 30_000;
    let start = Instant::now();
    let tree = Tree::new(&[
        ("a.js", &"f(process.env.API_KEY)\n".repeat(COUNT)),
        (".env", &"API_KEY=1\n".repeat(COUNT)),
        ("b/.env.example", &"# API_KEY=1\n".repeat(COUNT)),
        ("c.conf", &"API_KEY API_KEY ".repeat(COUNT)),
        ("d.conf", &"API_KEY=$API_KEY\n".repeat(COUNT)),
    ]);
    assert_eq!(tree.run(&["check", "--quiet"]).code, Some(0));
    assert!(start.elapsed() < PATIENCE, "{:?}", start.elapsed());
}

#[test]
fn many_functions_that_may_stop_take_linear_time() {
    const COUNT: usize = 30_000;
    let functions = (0..COUNT).map(|number| format!("function f{number}(a) {{ b(a) }}\n"));
    let functions = functions.collect::<Vec<String>>().concat();
    let calls = "a = process.env.API_KEY ?? f29999(1)\n".repeat(COUNT);
    let long = format!("function f29999(a) {{\n{}}}\n", "b(a)\n".repeat(COUNT));
    for before in [functions, long] {
        let tree = Tree::new(&[("a.js", &format!("{before}{calls}"))]);
        let start = Instant::now();
        assert_eq!(tree.run(&["check", "--quiet"]).code, Some(0));
        assert!(start.elapsed() < PATIENCE, "{:?}", start.elapsed());
    }
}

#[test]
fn control_characters_do_not_reach_the_terminal() {
    if cfg!(windows) {
        return;
    }
    let tree = Tree::new(&[("a\x1b[31m\u{202e}.js", "f(process.env.API_TOKEN)\n")]);
    let run = tree.run(&["check"]);
    assert!(
        run.stdout.contains("a\\u{1b}[31m\\u{202e}.js:1"),
        "{}",
        run.stdout
    );
}

#[test]
fn files_that_are_no_text_are_left_out() {
    let tree = Tree::new(&[]);
    tree.write("a.js", b"process.env.API_TOKEN\0");
    tree.write(".env", b"\xff\xfeA\0=\x001\0");
    tree.write("b.js", b"f(process.env.\xff); f(process.env.REAL_ONE)");
    let run = tree.run(&["check"]);
    assert_eq!(
        run.stderr.lines().next().unwrap(),
        "envstray: .env: not UTF-8 text, left out"
    );
    assert_eq!(tree.findings(&[]), ["undefined REAL_ONE"]);
}

#[test]
fn large_code_is_read_and_too_large_code_is_a_failure() {
    let mut code = "f(process.env.API_TOKEN)\n".to_owned();
    code.push_str(&"// data\n".repeat(600_000));
    let tree = Tree::new(&[("a.js", &code), ("data.json", &code)]);
    assert_eq!(tree.findings(&[]), ["undefined API_TOKEN"]);
    let run = tree.run(&["check", "--verbose"]);
    let expected = "envstray: data.json: too large, left out\n";
    assert!(run.stderr.contains(expected), "{}", run.stderr);
    let bundle = format!("f({});\n", "1, ".repeat(3000));
    for (path, line, code) in [
        ("a.py", "# data\n", Some(3)),
        ("a.js", bundle.as_str(), Some(0)),
    ] {
        let tree = Tree::new(&[(path, &line.repeat(34_000_000 / line.len()))]);
        let run = tree.run(&["check", "--quiet"]);
        assert_eq!(run.code, code, "{path}");
        assert_eq!(
            run.stderr.contains("larger than 32 MiB"),
            code == Some(3),
            "{path}"
        );
    }
}

#[cfg(unix)]
#[test]
fn links_and_devices_are_not_followed() {
    use std::os::unix::fs::symlink;
    let outside = Tree::new(&[
        ("a.js", "f(process.env.OUTSIDE)\n"),
        ("shared", "SHARED=1\n"),
    ]);
    let tree = Tree::new(&[
        ("a.js", "f(process.env.SHARED)\n"),
        (".env.b", "B=1\nB=1\n"),
    ]);
    symlink(outside.path("."), tree.path("linked")).unwrap();
    symlink(tree.path("."), tree.path("loop")).unwrap();
    symlink("/dev/zero", tree.path(".env.zero")).unwrap();
    symlink("nowhere", tree.path(".env.nowhere")).unwrap();
    symlink(".env.b", tree.path(".env.c")).unwrap();
    // An env file is often kept elsewhere and linked, so it is read.
    symlink(outside.path("shared"), tree.path(".env")).unwrap();
    let run = tree.run(&["check", "--json", "--only", "undefined"]);
    let shared = &run.json()[0];
    assert_eq!(
        (&shared["name"], &shared["definitions"][0]["path"]),
        (&"SHARED".into(), &".env".into())
    );
    assert!(!run.stdout.contains("OUTSIDE"), "{}", run.stdout);
    let run = tree.run(&["check", "--json", "--only", "duplicate"]);
    assert_eq!(run.json().len(), 1, "{}", run.stdout);
}
