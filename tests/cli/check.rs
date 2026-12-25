use crate::common::Tree;

#[test]
fn reports_each_problem_with_its_places() {
    let tree = Tree::new(&[
        (
            "src/pay.ts",
            "connect(process.env.STRIPE_KEY);\nconnect(process.env.REDIS_URI);\nconnect(process.env.DATABASE_URI);\n",
        ),
        ("src/hook.ts", "\nconnect(process.env.STRIPE_KEY);\n"),
        (".env", "REDIS_URI=redis://localhost\n"),
        (
            ".env.example",
            "DATABASE_URL=\nOLD_FLAG=1\nPORT=1\n\nPORT=2\n",
        ),
        ("src/db.py", "import os\nos.environ['DATABASE_URL']\n"),
    ]);
    let run = tree.run(&["check"]);
    insta::assert_snapshot!(run.stdout);
    assert_eq!(
        run.stderr,
        "envstray: 1 certain and 4 possible problems with 6 variables in 5 files\n"
    );
    assert_eq!(run.code, Some(1));
}

#[test]
fn a_clean_project_exits_with_0() {
    let tree = Tree::new(&[
        ("a.go", "package a\nvar key = os.Getenv(\"API_TOKEN\")\n"),
        (".env.example", "API_TOKEN=\n"),
    ]);
    let run = tree.run(&["check"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(0), ""));
    assert_eq!(
        run.stderr,
        "envstray: 0 problems with 1 variable in 2 files\n"
    );
    let run = tree.run(&["check", "--quiet"]);
    assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""));
}

#[test]
fn json_has_every_field() {
    let tree = Tree::new(&[
        ("a.js", "f(process.env.API_TOKEN)\n"),
        (
            "compose.yaml",
            "services:\n  a:\n    environment:\n      API_TOKEN: 1\n",
        ),
        (".env.example", "OTHER=\n"),
        (
            "b.js",
            "f(process.env.OTHER)\nf(process.env.OTHERS_ID || 1)\n",
        ),
    ]);
    let run = tree.run(&["check", "--json", "--optional", "--quiet"]);
    let expected = [
        r#"{"problem":"undefined","name":"OTHERS_ID","certain":false,"optional":true,"uses":[{"path":"b.js","line":2}],"definitions":[],"example":".env.example","similar":null}"#,
        r#"{"problem":"undocumented","name":"API_TOKEN","certain":false,"optional":false,"uses":[{"path":"a.js","line":1}],"definitions":[{"path":"compose.yaml","line":4}],"example":".env.example","similar":null}"#,
        "",
    ];
    assert_eq!(run.stdout, expected.join("\n"));
    assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""));
}

#[test]
fn options_choose_what_is_reported() {
    let tree = Tree::new(&[
        (
            "a.js",
            "f(process.env.API_TOKEN)\nf(process.env.LIMIT ?? 1)\n",
        ),
        (".env.example", "OLD=\nOLD=\n"),
        ("legacy/b.js", "f(process.env.LEGACY_ID)\n"),
    ]);
    let everything = [
        "undefined API_TOKEN",
        "undefined LEGACY_ID",
        "unused OLD",
        "duplicate OLD",
    ];
    assert_eq!(tree.findings(&[]), everything);
    assert_eq!(tree.findings(&["--ignore", "*L*"]), everything[..1]);
    assert_eq!(tree.findings(&["--exclude", "legacy"])[1], "unused OLD");
    let some = tree.findings(&["--only", "unused", "--only", "duplicate"]);
    assert_eq!(some, everything[2..]);
    let all = tree.findings(&["--optional", "--only", "undefined"]);
    assert_eq!(
        all,
        [
            "undefined API_TOKEN",
            "undefined LEGACY_ID",
            "undefined LIMIT"
        ]
    );
    let run = tree.run(&["check", "--only", "undefined"]);
    assert_eq!(
        run.stderr,
        "envstray: 2 possible problems with 4 variables in 3 files\nenvstray: 1 variable with a fallback left out, --optional shows them\n"
    );
    assert_eq!(tree.findings(&["legacy"]), ["undefined LEGACY_ID"]);
}

#[test]
fn colour_is_for_terminals_and_on_request() {
    let tree = Tree::new(&[("a.js", "f(process.env.API_TOKEN)\n")]);
    assert!(!tree.run(&["check"]).stdout.contains('\x1b'));
    assert!(
        tree.run(&["check", "--color", "always"])
            .stdout
            .contains("\x1b[1m")
    );
    assert!(
        !tree
            .run(&["--color=never", "check"])
            .stdout
            .contains('\x1b')
    );
}

#[test]
fn each_part_of_a_monorepo_has_its_own_example() {
    let read = "f(process.env.API_TOKEN)\n";
    let tree = Tree::new(&[
        ("apps/web/a.js", read),
        ("apps/web/package.json", "{}"),
        ("apps/web/.env.example", "API_TOKEN=\n"),
        ("apps/api/a.js", read),
        ("apps/api/package.json", "{}"),
        ("apps/api/.env.example", "OTHER=\n"),
        ("apps/api/b.js", "f(process.env.OTHER)\n"),
        ("packages/mail/a.js", read),
    ]);
    let run = tree.run(&["check", "--json"]);
    let findings = run.json();
    assert_eq!(findings.len(), 1, "{findings:?}");
    // The one of another program is no help here.
    assert_eq!(findings[0]["problem"], "undefined");
    let definition = &findings[0]["definitions"][0]["path"];
    assert_eq!(definition, "apps/web/.env.example");
    assert_eq!(findings[0]["uses"][0]["path"], "apps/api/a.js");
}

#[test]
fn an_env_file_in_git_documents_but_a_private_one_does_not() {
    let files = [
        ("a.js", "f(process.env.API_TOKEN)\n"),
        (".env.example", "OTHER=\n"),
        ("b.js", "f(process.env.OTHER)\n"),
        (".gitignore", ".env*.local\n.env\n"),
    ];
    for (name, expected) in [
        (".env.production", vec![]),
        (".env", vec!["undefined API_TOKEN"]),
        (".env.production.local", vec!["undefined API_TOKEN"]),
        (".env.test", vec!["undocumented API_TOKEN"]),
    ] {
        let tree = Tree::new(&files);
        tree.write(name, b"API_TOKEN=1\n");
        assert_eq!(tree.findings(&[]), expected, "{name}");
    }
}

#[test]
fn a_name_that_is_mentioned_anywhere_is_used() {
    for (path, content, is_used) in [
        ("Main.java", "System.getenv(\"OLD_FLAG\")", true),
        ("main.tf", "name = \"OLD_FLAG\"", true),
        ("a.js", "const names = [\"OLD_FLAG\"]", true),
        ("a.js", "// OLD_FLAG was here", false),
        ("a.py", "# OLD_FLAG", false),
        ("a.js", "f(\"NOT_OLD_FLAG\")", false),
        ("a.js", "f(process.env[\"OLD_\" + name])", true),
        ("a.js", "f(process.env[`OLD_${name}`])", true),
        ("README.md", "Set OLD_FLAG", false),
        ("tests/a.js", "f(process.env.OLD_FLAG)", true),
        ("conf.yaml", "# OLD_FLAG: 1", false),
    ] {
        let tree = Tree::new(&[(path, content), (".env.example", "OLD_FLAG=\n")]);
        let expected: &[&str] = if is_used { &[] } else { &["unused OLD_FLAG"] };
        assert_eq!(
            tree.findings(&["--only", "unused"]),
            expected,
            "{path} {content}"
        );
    }
}

#[test]
fn tests_use_variables_but_do_not_need_them() {
    let tree = Tree::new(&[
        ("tests/a.js", "f(process.env.API_TOKEN)\n"),
        ("src/a.test.ts", "process.env.SECRET = 'a'\n"),
        ("src/a.ts", "f(process.env.SECRET)\n"),
    ]);
    assert_eq!(tree.findings(&[]), ["undefined SECRET"]);
}

#[test]
fn helpers_and_constants_work_across_files() {
    let tree = Tree::new(&[
        (
            "env.go",
            "package a\nfunc Setting(name string) string { return os.Getenv(name) }\nfunc Number(name string) int { return parse(getEnvText(name)) }\nfunc getEnvText(key string) string { return Setting(key) }\nconst KeyName = \"API_KEY\"\n",
        ),
        (
            "main.go",
            "package a\nvar a = Setting(\"API_HOST\")\nvar b = Number(\"API_PORT\")\nvar c = os.Getenv(env.KeyName)\n",
        ),
        (
            "read.py",
            "def one():\n    pass\n\n\ndef text(name):\n    x = 1\n    return os.environ[name]\n\ntext('PY_TEXT')\n",
        ),
        ("other.py", "Setting(\"NOT_A_VARIABLE\")\n"),
    ]);
    let expected = [
        "undefined API_HOST",
        "undefined API_KEY",
        "undefined API_PORT",
        "undefined PY_TEXT",
    ];
    assert_eq!(tree.findings(&[]), expected);
}

#[test]
fn settings_classes_inherit_across_files() {
    let tree = Tree::new(&[
        (
            "base.py",
            "class Base(BaseSettings):\n    model_config = SettingsConfigDict(\n        env_prefix=\"APP_\",\n    )\n    host: str\n",
        ),
        (
            "main.py",
            "class Settings(Base, Extra):\n    port: int\n    level: str = 'info'\n",
        ),
        (
            "extra.py",
            "class Extra:\n    key: str\n\nclass Unrelated(Other):\n    name: str\n",
        ),
    ]);
    let run = tree.run(&["list", "--json"]);
    let names: Vec<_> = run
        .json()
        .iter()
        .map(|v| v["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["APP_HOST", "APP_KEY", "APP_LEVEL", "APP_PORT"]);
}

#[test]
fn compose_values_for_other_programs_are_left_alone() {
    let compose = "services:\n  db:\n    image: mysterydb\n    env_file: [db.env]\n    environment:\n      MYSTERY_A: 1\n  app:\n    build: .\n    environment:\n      MYSTERY_B: 1\n      SHOP_OLD: 1\n";
    let code = ["1", "2", "3", "4", "5"].map(|n| format!("f(process.env.SHOP_{n} ?? 1)\n"));
    let code = code.concat();
    let tree = Tree::new(&[
        ("compose.yaml", compose),
        ("db.env", "MYSTERY_C=1\n"),
        ("a.js", &code),
    ]);
    assert_eq!(tree.findings(&[]), ["unused SHOP_OLD"]);
}

#[test]
fn duplicates_are_within_one_block() {
    let tree = Tree::new(&[
        (".env.example", "TZ=1\nTZ=2\n"),
        (".env.production", "TZ=3\n"),
        (
            "compose.yaml",
            "x-a: &a\n  LANG: 1\nservices:\n  a:\n    environment:\n      - PORT=1\n      - PORT=2\n  b:\n    environment:\n      <<: *a\n      LANG: 2\n      PORT: 3\n",
        ),
    ]);
    let run = tree.run(&["check", "--json", "--quiet"]);
    let lines: Vec<_> = run
        .json()
        .iter()
        .map(|finding| format!("{} {}", finding["name"], finding["definitions"]))
        .collect();
    assert_eq!(
        lines,
        [
            r#""PORT" [{"line":6,"path":"compose.yaml"},{"line":7,"path":"compose.yaml"}]"#,
            r#""TZ" [{"line":1,"path":".env.example"},{"line":2,"path":".env.example"}]"#,
        ]
    );
}

#[test]
fn a_project_that_is_not_there_cannot_be_checked() {
    let tree = Tree::new(&[("a.js", "")]);
    for path in ["nowhere", "a.js"] {
        let run = tree.run(&["check", path]);
        assert_eq!((run.code, run.stdout.as_str()), (Some(3), ""));
        assert_eq!(run.stderr, format!("envstray: {path}: not a directory\n"));
        assert_eq!(tree.run(&["list", path]).code, Some(1));
        assert_eq!(tree.run(&["example", path]).code, Some(1));
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_told() {
    use std::os::unix::fs::PermissionsExt;
    let tree = Tree::new(&[("a.js", "f(process.env.API_TOKEN)\n"), ("b.js", "")]);
    let path = tree.path("b.js");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        return;
    }
    let run = tree.run(&["check"]);
    assert_eq!(run.code, Some(3));
    assert!(run.stdout.contains("API_TOKEN"));
    assert!(run.stderr.contains("cannot read b.js"), "{}", run.stderr);
}

#[test]
fn verbose_tells_what_was_not_understood() {
    let tree = Tree::new(&[
        ("a.js", "f(process.env[name])\n"),
        ("compose.yaml", "a: [\n"),
        (".env", "what is this\n"),
    ]);
    let run = tree.run(&["check", "--verbose"]);
    for part in [
        "a.js:1: reads a variable with a computed name",
        "compose.yaml:2: not valid YAML, left out",
        ".env:1: neither NAME=value nor a comment",
    ] {
        assert!(run.stderr.contains(part), "{}", run.stderr);
    }
    let run = tree.run(&["check"]);
    assert!(run.stderr.contains("not valid YAML") && !run.stderr.contains("computed"));
    assert_eq!(tree.run(&["check", "--quiet"]).stderr, "");
}

#[test]
fn a_section_of_the_settings_of_the_project_is_no_variable() {
    let user = |module: &str| {
        format!(
            "import {{ Chat, ConfigService }} from '{module}'\nconst isOn = this.configService.get<Chat>('CHAT').ENABLED\n"
        )
    };
    let own = "export class ConfigService {\n  get(key) { return this.sections[key] }\n}\n";
    let around = "import { ConfigService as Nest } from '@nestjs/config'\nexport class ConfigService {\n  get(key) { return this.nest.get(key) }\n}\n";
    for (module, service, expected) in [
        ("./config", own, &[][..]),
        ("./config", around, &["undefined CHAT"]),
        ("@nestjs/config", "", &["undefined CHAT"]),
    ] {
        let tree = Tree::new(&[("a.ts", &user(module)), ("config.ts", service)]);
        assert_eq!(tree.findings(&[]), expected, "{module} {service}");
    }
}
