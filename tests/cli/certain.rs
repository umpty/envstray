//! What is certain, and so may fail a build, and what is only possible.

use crate::common::Tree;

/// Code that reads `KEY`, and whether that is certain to stop without it.
const READS: &[(&str, &str, bool)] = &[
    ("a.rb", "ENV.fetch('KEY')", true),
    ("a.rb", "raise 'no key' unless ENV['KEY']", true),
    ("a.rb", "abort \"no key\" if ENV['KEY'].blank?", true),
    ("a.rb", "a = ENV['KEY'] || raise('no key')", true),
    ("a.rb", "a = ENV['KEY'] or abort('no key')", true),
    (
        "a.rb",
        "a = ENV['KEY'].presence || raise(KeyError, 'no key')",
        true,
    ),
    ("a.rb", "a = ENV['KEY'] || (raise 'no key')", true),
    (
        "a.rb",
        "a = ENV['KEY'] || ENV['OTHER_KEY'] || raise('no key')",
        false,
    ),
    (
        "a.rb",
        "a = ENV['OTHER_KEY'] || ENV['KEY'] || raise('no key')",
        false,
    ),
    ("a.rb", "a = ENV['KEY'] || raised", false),
    (
        "a.rb",
        "if on\n  a = ENV['KEY'] || raise('no key')\nend",
        false,
    ),
    (
        "a.php",
        "<?php $a = $_ENV['KEY'] ?? throw new Exception('no key');",
        true,
    ),
    (
        "a.php",
        "<?php $a = getenv('KEY') ?: throw new Exception('no key');",
        true,
    ),
    ("a.php", "<?php $a = getenv('KEY') or die('no key');", true),
    ("a.php", "<?php $a = getenv('KEY') ?: 'throw';", false),
    (
        "a.py",
        "import os, sys\na = os.getenv('KEY') or sys.exit('no key')",
        true,
    ),
    (
        "a.py",
        "import os\na = os.environ.get('KEY') or exit(1)",
        true,
    ),
    ("a.py", "import os\na = os.getenv('KEY') or existing", false),
    ("a.js", "const a = process.env.KEY || process.exit(1)", true),
    (
        "a.js",
        "function fail(name) { throw new Error(name) }\nconst a = process.env.KEY ?? fail('no key')",
        true,
    ),
    (
        "a.ts",
        "const fail = (name: string): never => { stop(name) }\nconst a = process.env.KEY ?? fail('no key')",
        true,
    ),
    (
        "a.ts",
        "const a = process.env.KEY ?? (() => { throw new Error('no key') })()",
        true,
    ),
    (
        "a.js",
        "function fail(name) { if (on) { throw new Error(name) }\nreturn 1 }\nconst a = process.env.KEY ?? fail('no key')",
        false,
    ),
    (
        "a.js",
        "function later(name) { return () => { throw new Error(name) } }\nconst a = process.env.KEY ?? later('no key')",
        false,
    ),
    (
        "a.js",
        "import { fail } from './b'\nconst a = process.env.KEY ?? fail('no key')",
        false,
    ),
    (
        "a.rs",
        "fn main() { let a = std::env::var(\"KEY\").unwrap_or_else(|_| panic!(\"no key\")); }",
        true,
    ),
    (
        "a.rs",
        "fn main() { let a = std::env::var(\"KEY\").unwrap_or_else(|_| { eprintln!(\"no key\"); std::process::exit(1) }); }",
        true,
    ),
    (
        "a.rs",
        "fn main() { let a = std::env::var(\"KEY\").unwrap_or_else(|e| if on { panic!(\"{e}\") } else { b() }); }",
        false,
    ),
    (
        "a.rs",
        "fn main() { let a = std::env::var(\"KEY\").unwrap_or_else(|_| \"panic\".into()); }",
        false,
    ),
    (
        "a.rs",
        "fn main() { let Ok(a) = std::env::var(\"KEY\") else { panic!(\"no key\") }; }",
        true,
    ),
    (
        "a.rs",
        "fn main() { let Ok(a) = std::env::var(\"KEY\") else { return }; }",
        false,
    ),
    ("a.rb", "f(ENV['KEY'])", false),
    ("a.rb", "ENV.fetch('KEY') if on", false),
    ("a.rb", "if on\n  ENV.fetch('KEY')\nend", false),
    (
        "a.rb",
        "x = case on\nwhen 1\n  ENV.fetch('KEY')\nend",
        false,
    ),
    ("a.rb", "ENV['OTHER_KEY'] || ENV.fetch('KEY')", false),
    ("a.rb", "ENV.fetch('OTHER_KEY') { ENV.fetch('KEY') }", false),
    ("a.rb", "f(ENV.fetch('KEY')) if ENV['KEY']", false),
    ("a.rake", "ENV.fetch('KEY')", false),
    ("scripts/a.rb", "ENV.fetch('KEY')", false),
    ("spec/a.rb", "ENV.fetch('KEY')", false),
    ("a.py", "import os\nos.environ['KEY']", true),
    (
        "a.py",
        "import os\nif not os.getenv('KEY'):\n    raise ValueError('no key')",
        true,
    ),
    (
        "a.py",
        "import os\nif __name__ == '__main__':\n    f(os.environ['KEY'])",
        true,
    ),
    ("a.py", "import os\nf(os.getenv('KEY'))", false),
    ("a.py", "import os\nif on:\n    f(os.environ['KEY'])", false),
    (
        "a.py",
        "import os\nwith suppress(KeyError):\n    f(os.environ['KEY'])",
        false,
    ),
    (
        "a.py",
        "import os\ntry:\n    f(os.environ['KEY'])\nexcept KeyError:\n    pass",
        false,
    ),
    (
        "a.py",
        "import os\nf(os.environ['KEY'] if on else 1)",
        false,
    ),
    (
        "a.py",
        "import os\nif not os.getenv('KEY'):\n    raise",
        false,
    ),
    ("a.py", "from decouple import config\nconfig('KEY')", true),
    ("a.py", "class S(BaseSettings):\n    key: str", true),
    (
        "a.js",
        "if (!process.env.KEY) throw new Error('no key')",
        true,
    ),
    (
        "a.js",
        "if (on) {\n  if (!process.env.KEY) { throw new Error('no key') }\n}",
        false,
    ),
    ("a.js", "f(process.env.KEY)", false),
    ("a.js", "f(process.env.KEY!)", false),
    (
        "a.ts",
        "function need(name) { const value = process.env[name]; if (!value) { throw new Error(name) } return value }\nneed('KEY')",
        true,
    ),
    (
        "a.ts",
        "function need(name) { const value = process.env[name]; if (!value) { throw new Error(name) } return value }\nif (on) { need('KEY') }",
        false,
    ),
    (
        "a.ts",
        "function need(name) { const value = process.env[name]; if (!value) { throw new Error(name) } return value }\nconst a = on ? need('KEY') : 1",
        false,
    ),
    (
        "a.go",
        "package a\nfunc a() { v := os.Getenv(\"KEY\")\nif v == \"\" { log.Fatal(\"no key\") } }",
        true,
    ),
    (
        "a.go",
        "package a\nfunc a() { if on { v := os.Getenv(\"KEY\")\nif v == \"\" { log.Fatal(\"no key\") } } }",
        false,
    ),
    (
        "a.ts",
        "function need(name) { const value = process.env[name]; if (!value) { throw new Error(name) } return value }\nconst a = { b: on || 1, c: need('KEY') }",
        true,
    ),
    (
        "a.ts",
        "function need(name) { const value = process.env[name]; if (!value) { throw new Error(name) } return value }\nconst a = on || b(1, need('KEY'))",
        false,
    ),
    (
        "a.ts",
        "const isOn = Boolean(process.env.KEY)\nconst key = process.env.KEY\nif (!key) { throw new Error('no key') }",
        false,
    ),
    ("a.rb", "raise forbidden_error if ENV['KEY'].blank?", false),
    (
        "a.py",
        "import os\nKEY = os.getenv('KEY')\nif not KEY:\n    if on:\n        KEY = 1\n    else:\n        raise ValueError('no key')",
        false,
    ),
    (
        "a.py",
        "class S(BaseSettings):\n    key: str\ns = S(key=1)",
        false,
    ),
    (
        "a.py",
        "class S(BaseSettings):\n    key: str\ns = S(**values)",
        false,
    ),
    (
        "a.py",
        "class S(BaseSettings):\n    key: str\ns = S(other=1)",
        true,
    ),
    (
        "a.ts",
        "function a() {\n  if (process.env.EXPORT_MODE !== 'on') {\n    return undefined\n  }\n  const key = process.env.KEY\n  if (!key) { throw new Error('no key') }\n}",
        false,
    ),
    (
        "a.ts",
        "function a() {\n  if (mode === 'local') return 1\n  const key = process.env.KEY\n  if (!key) { throw new Error('no key') }\n}",
        false,
    ),
    (
        "a.ts",
        "function a() {\n  if (process.env.OTHER_KEY) {\n    f()\n    return\n  }\n  const key = process.env.KEY\n  if (!key) { throw new Error('no key') }\n}",
        false,
    ),
    (
        "a.ts",
        "function a() {\n  if (!process.env.OTHER_KEY) { throw new Error('no key') }\n  if (!process.env.KEY) { throw new Error('no key') }\n}",
        true,
    ),
    (
        "a.ts",
        "function a() {\n  if (cached) return cached\n  const key = process.env.KEY\n  if (!key) throw new Error('no key')\n}",
        true,
    ),
    (
        "a.ts",
        "function a() {\n  if (cached) { return cached }\n  const key = process.env.KEY\n  if (!key) { throw new Error('no key') }\n}",
        true,
    ),
    (
        "a.py",
        "import os\ndef a(mode):\n    if mode == 'local':\n        return 1\n    return os.environ['KEY']",
        false,
    ),
    (
        "a.py",
        "import os\ndef a(old):\n    if old:\n        return old\n    return os.environ['KEY']",
        true,
    ),
    (
        "a.rb",
        "def a\n  return unless mode == 'on'\n  ENV.fetch('KEY')\nend",
        false,
    ),
    (
        "a.rb",
        "def a\n  return unless ENV['OTHER_KEY'] == '1'\n  each do |b|\n    b == ENV.fetch('KEY')\n  end\nend",
        false,
    ),
    (
        "a.rb",
        "def b\n  return unless mode == 'on'\nend\ndef a\n  ENV.fetch('KEY')\nend",
        true,
    ),
    ("a.ts", "createEnv({ server: { KEY: z.string() } })", true),
    ("a.ts", "createEnv({ server: { KEY: ownSchema } })", false),
    (
        "a.go",
        "package a\nfunc a() error { if os.Getenv(\"KEY\") == \"\" { return errors.New(\"no key\") }; return nil }",
        false,
    ),
    (
        "a.go",
        "package a\ntype a struct { Key string `env:\"KEY,required\"` }",
        true,
    ),
    (
        "a.ts",
        "createEnv({ server: { KEY: z.preprocess((a) => !a, z.boolean()) } })",
        false,
    ),
    (
        "a.ts",
        "f({ validationSchema: z.object({ KEY: z.string(), B_KEY: z.string(), C_KEY: z.string() }) })",
        false,
    ),
    (
        "a.ts",
        "const key = process.env.KEY\nif (!isNil(key)) { throw new Error('old') }",
        false,
    ),
    (
        "a.ts",
        "const key = process.env.KEY\nif (isNil(key)) { throw new Error('no key') }",
        true,
    ),
    (
        "a.ts",
        "function a(key) {\n  if (!key) key = process.env.KEY;\n  if (!key) { throw new Error('no key') }\n}",
        false,
    ),
    (
        "a.py",
        "import os\na = (\n    Path(os.environ['KEY'])\n    if on\n    else 1\n)",
        false,
    ),
    (
        "a.py",
        "import os\na = f(\n    os.environ['KEY'],\n    1,\n)\nif on:\n    pass",
        true,
    ),
    ("a.go", "package a\nvar a = os.Getenv(\"KEY\")", false),
    ("a.rs", "fn a() { env::var(\"KEY\").unwrap(); }", true),
    (
        "a.rs",
        "fn a() { if on { env::var(\"KEY\").unwrap(); } }",
        false,
    ),
    (
        "a.rs",
        "fn a() { env::var(\"OTHER_KEY\").unwrap_or_else(|_| env::var(\"KEY\").unwrap()); }",
        false,
    ),
    (
        "a.rs",
        "fn a() { match on { 1 => env::var(\"KEY\").unwrap(), _ => b } }",
        false,
    ),
    ("a.php", "<?php f(getenv('KEY'));", false),
    (
        "a.php",
        "<?php if (!getenv('KEY')) { throw new Exception('no key'); }",
        true,
    ),
    (
        "compose.yaml",
        "services:\n  a:\n    image: a:${KEY:?no key}",
        true,
    ),
    (
        "compose.yaml",
        "services:\n  a:\n    image: a:${KEY}",
        false,
    ),
    ("a.sh", ": \"${KEY:?no key}\"", false),
];

#[test]
fn only_what_stops_the_program_is_certain() {
    let wrong: Vec<_> = READS
        .iter()
        .filter(|(path, code, is_certain)| {
            let found = Tree::new(&[(path, code)]).certain(&[]);
            found.contains(&"undefined KEY".to_owned()) != *is_certain
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_class_is_for_settings_only_through_its_own_base() {
    let settings =
        "from pydantic_settings import BaseSettings\nclass Config(BaseSettings):\n    key: str\n";
    let other = "class Config:\n    pass\n";
    for (import, base, expected) in [
        ("from app.settings import Config", "Config", true),
        ("from app import settings", "settings.Config", true),
        ("import app.settings as s", "s.Config", true),
        ("from .settings import Config as C", "C", true),
        ("from app.other import Config", "Config", false),
        ("from app import other", "other.Config", false),
        ("from elsewhere import Config", "Config", false),
        ("", "Config", false),
    ] {
        let code = format!("{import}\nclass Source(\n    {base}\n):\n    site_id: str\n");
        let tree = Tree::new(&[
            ("app/settings.py", settings),
            ("app/other.py", other),
            ("app/main.py", &code),
        ]);
        let expected: &[&str] = if expected {
            &["undefined KEY", "undefined SITE_ID"]
        } else {
            &["undefined KEY"]
        };
        assert_eq!(tree.certain(&[]), expected, "{code}");
    }
}

#[test]
fn a_fallback_in_another_file_makes_it_possible() {
    let tree = Tree::new(&[
        ("a.rb", "ENV.fetch('API_KEY')\n"),
        ("b.rb", "f if ENV['API_KEY'].present?\n"),
    ]);
    assert_eq!(tree.certain(&[]), [""; 0]);
    assert_eq!(
        tree.findings(&["--only", "undefined"]),
        ["undefined API_KEY"]
    );
    // A name that says that it is a choice is one, whatever stops without it.
    let tree = Tree::new(&[("a.rb", "abort 'say yes' unless ENV['CONFIRM']\n")]);
    assert_eq!(tree.certain(&[]), [""; 0]);
}

#[test]
fn only_certain_findings_fail_without_strict() {
    let tree = Tree::new(&[
        ("a.js", "f(process.env.API_KEY)\n"),
        (".env.example", "OLD=\nSAME=1\nSAME=1\n"),
    ]);
    let run = tree.run(&["check"]);
    insta::assert_snapshot!(run.stdout);
    assert_eq!(run.code, Some(0));
    assert_eq!(tree.run(&["check", "--strict"]).code, Some(1));
    for problem in ["undefined", "duplicate"] {
        let run = tree.run(&["check", "--strict", "--only", problem]);
        assert_eq!(run.code, Some(1), "{problem}");
    }
    // Nobody can be certain that nothing uses a variable.
    assert_eq!(
        tree.run(&["check", "--strict", "--only", "unused"]).code,
        Some(0)
    );
    tree.write("a.py", b"import os\nos.environ['MUST_KEY']\n");
    let run = tree.run(&["check"]);
    assert_eq!(run.code, Some(1));
    assert!(
        run.stdout
            .starts_with("Required and missing from .env.example\n  MUST_KEY  a.py:2\n\nRead by the code, not in .env.example\n"),
        "{}",
        run.stdout
    );
}

#[test]
fn a_duplicate_is_certain_when_it_contradicts() {
    let compose = |second: &str| {
        format!("services:\n  a:\n    environment:\n      - PORT=1\n      - PORT={second}\n")
    };
    for (path, content, is_certain) in [
        (".env.example", "PORT=1\nPORT=2\n".to_owned(), true),
        (
            ".env.example",
            "PORT=1\nPORT=1 # the same\n".to_owned(),
            false,
        ),
        (
            ".env.example",
            "PORT=$HOST\nPORT=${PORT/a/b}\n".to_owned(),
            false,
        ),
        (".env.example", "PORT=\nPORT=\n".to_owned(), false),
        (".env", "PORT=1\nPORT=2\n".to_owned(), false),
        (
            "examples/.env.example",
            "PORT=1\nPORT=2\n".to_owned(),
            false,
        ),
        ("compose.yaml", compose("2"), true),
        ("compose.yaml", compose("1"), false),
        ("examples/compose.yaml", compose("2"), false),
        (
            "templates/shop.yaml",
            compose("2").replace("    environment", "    image: a\n    environment"),
            false,
        ),
    ] {
        let tree = Tree::new(&[(path, &content)]);
        let expected: &[&str] = if is_certain { &["duplicate PORT"] } else { &[] };
        assert_eq!(tree.certain(&[]), expected, "{path}\n{content}");
    }
}

#[test]
fn the_result_does_not_depend_on_a_private_file() {
    let files = [
        (
            "a.py",
            "import os\nos.environ['API_KEY']\nf(os.getenv('API_HOST'))\n",
        ),
        (".gitignore", ".env\n"),
        (".env.example", "OTHER=\n"),
        ("b.py", "import os\nos.getenv('OTHER')\n"),
    ];
    let elsewhere = Tree::new(&files);
    let here = Tree::new(&files);
    here.write(".env", b"API_KEY=1\nAPI_HOST=1\n");
    assert_eq!(here.certain(&[]), ["undefined API_KEY"]);
    assert_eq!(here.certain(&[]), elsewhere.certain(&[]));
    assert_eq!(here.findings(&[]), elsewhere.findings(&[]));
    let text = here.run(&["check"]).stdout;
    assert!(text.contains("a.py:2 (only in .env:1)"), "{text}");
    // One that git has is there for everybody.
    here.write(".gitignore", b"");
    assert_eq!(here.certain(&[]), [""; 0]);
}

#[test]
fn a_program_gets_nothing_of_another_one() {
    let read = "if (!process.env.API_KEY) throw new Error('no key')\n";
    let tree = Tree::new(&[
        ("apps/web/package.json", "{}"),
        ("apps/web/.env.example", "API_KEY=\n"),
        ("apps/web/a.js", read),
        ("apps/api/package.json", "{}"),
        ("apps/api/a.js", read),
        ("packages/shared/package.json", "{}"),
        ("packages/shared/a.js", read),
    ]);
    let run = tree.run(&["check"]);
    assert_eq!(run.code, Some(1));
    let expected =
        "Required and missing\n  API_KEY  apps/api/a.js:1 (only in apps/web/.env.example:1)\n";
    assert_eq!(run.stdout, expected);
    tree.write(".env.example", b"API_KEY=\n");
    assert_eq!(tree.findings(&[]), [""; 0]);
}

#[test]
fn only_an_assignment_in_a_configuration_defines() {
    for (path, content, is_defined) in [
        ("Makefile", "run:\n\tTABLE_NAME=1 ./a\n", true),
        ("Makefile", "TABLE_NAME ?= 1\n", true),
        ("Makefile", "run:\n\techo $(TABLE_NAME)\n", false),
        ("Dockerfile", "ENV TABLE_NAME 1\n", true),
        ("Dockerfile", "ARG TABLE_NAME\n", true),
        (
            "Dockerfile",
            "ENV A=1 \\\n  TABLE_NAME=/data/a \\\n  B=\n",
            true,
        ),
        ("Dockerfile", "ENV A=1 \\\n  TABLE_NAME= \\\n  B=1\n", true),
        ("a.ini", "TABLE_NAME=\n", false),
        ("a.ini", "a=TABLE_NAME://b\n", false),
        ("Dockerfile", "RUN echo $TABLE_NAME\n", false),
        ("k8s/app.yaml", "- name: TABLE_NAME\n  value: a\n", true),
        ("k8s/app.yaml", "data:\n  TABLE_NAME: a\n", true),
        (
            "k8s/app.yaml",
            "data:\n  TABLE_NAME: ${TABLE_NAME}\n",
            false,
        ),
        ("k8s/app.yaml", "data:\n  TABLE_NAME:\n", false),
        ("k8s/app.yaml", "# TABLE_NAME: a\n", false),
        (
            "app.json",
            "{\"env\": {\"TABLE_NAME\": {\"value\": \"a\"}}}",
            true,
        ),
        ("app.json", "{\"passThroughEnv\": [\"TABLE_NAME\"]}", false),
        ("main.tf", "name  = \"TABLE_NAME\"\n", true),
        ("nginx.conf", "env TABLE_NAME;\n", false),
        ("web.xml", "<env name=\"TABLE_NAME\" value=\"a\"/>", true),
        ("a.toml", "TABLE_NAME = \"a\"\n", true),
        ("a.toml", "names = [\"TABLE_NAME\"]\n", false),
        ("a.toml", "test = \"TABLE_NAME == 1\"\n", false),
    ] {
        let tree = Tree::new(&[("a.rb", "ENV.fetch('TABLE_NAME')\n"), (path, content)]);
        let expected: &[&str] = if is_defined {
            &[]
        } else {
            &["undefined TABLE_NAME"]
        };
        assert_eq!(tree.certain(&[]), expected, "{path}\n{content}");
        let note = format!("{path}:");
        let errors = tree.run(&["check", "--verbose"]).stderr;
        let is_told =
            errors.contains(&note) && errors.contains("TABLE_NAME is taken as defined here");
        assert_eq!(is_told, is_defined, "{path}\n{content}\n{errors}");
    }
}

#[test]
fn a_step_gets_nothing_of_another_step() {
    let workflow = |top: &str, job: &str, own: &str, first: &str| {
        format!(
            "{top}jobs:\n  a:\n{job}    steps:\n      - run: {first}\n        env:\n          TABLE_NAME: 1\n      - run: b $TABLE_NAME\n{own}"
        )
    };
    let env = |indent: usize| format!("{0}env:\n{0}  TABLE_NAME: 1\n", " ".repeat(indent));
    for (content, is_missing) in [
        (workflow("", "", "", "b"), true),
        (workflow(&env(0), "", "", "b"), false),
        (workflow("", &env(4), "", "b"), false),
        (workflow("", "", &env(8), "b"), false),
        (
            workflow("", "", "", "echo TABLE_NAME=1 >> $GITHUB_ENV"),
            false,
        ),
        (
            workflow("", "", "", "b").replace("b $TABLE_NAME", "b ${{ env.TABLE_NAME }}"),
            true,
        ),
    ] {
        let tree = Tree::new(&[(".github/workflows/a.yml", &content)]);
        let expected: &[&str] = if is_missing {
            &["undefined TABLE_NAME"]
        } else {
            &[]
        };
        assert_eq!(tree.findings(&["--verbose"]), expected, "{content}");
        assert_eq!(tree.certain(&[]), [""; 0]);
    }
}

#[test]
fn what_only_scripts_use_is_shown_on_request_and_never_fails() {
    let step = "jobs:\n  a:\n    steps:\n      - run: b \"$STEP_NAME\"\n";
    let tree = Tree::new(&[
        ("a.sh", "b \"$SCRIPT_NAME\"\n"),
        (".github/workflows/a.yml", step),
        (".env.example", "A_NAME=\n"),
        ("a.js", "f(process.env.A_NAME)\n"),
    ]);
    let run = tree.run(&["check", "--strict"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(0), ""));
    let left_out = "envstray: 2 variables that only scripts and workflows use left out, --verbose shows them\n";
    assert!(run.stderr.ends_with(left_out), "{}", run.stderr);
    let run = tree.run(&["check", "--strict", "--verbose"]);
    assert_eq!(run.code, Some(0));
    let shown = "Read by scripts only, not in .env.example\n  SCRIPT_NAME  a.sh:1\n  STEP_NAME    .github/workflows/a.yml:4\n";
    assert_eq!(run.stdout, shown);
    // Used by the program too, it is one of its variables.
    tree.write("b.js", b"f(process.env.SCRIPT_NAME)\n");
    assert_eq!(tree.run(&["check", "--strict"]).code, Some(1));
}

#[test]
fn a_heading_says_what_can_be_checked() {
    let code = ("a.js", "f(process.env.A_NAME)\n");
    let compose = ("compose.yaml", "services:\n  a:\n    image: a:${A_NAME}\n");
    let example = (".env.example", "OTHER=\n");
    let stops = ("a.rb", "ENV.fetch('A_NAME')\n");
    for (files, heading) in [
        (
            &[code, example][..],
            "Read by the code, not in .env.example\n",
        ),
        (&[code], "Read by the code, not defined in the project\n"),
        (
            &[compose, example],
            "Read by Compose, not in .env.example\n",
        ),
        (
            &[stops, example],
            "Required and missing from .env.example\n",
        ),
    ] {
        let run = Tree::new(files).run(&["check", "--only", "undefined"]);
        assert!(run.stdout.starts_with(heading), "{heading}{}", run.stdout);
    }
}

#[test]
fn a_compose_file_that_sets_the_variable_leaves_doubt() {
    let compose = "services:\n  a:\n    image: a\n    environment:\n      STOP_KEY: x\n";
    let tree = Tree::new(&[
        ("a.js", STOPS),
        ("compose.yaml", compose),
        (".env.example", "A_NAME=\n"),
    ]);
    let only = ["--only", "undocumented"];
    assert_eq!(tree.findings(&only), ["undocumented STOP_KEY"]);
    assert_eq!(tree.certain(&only), [""; 0]);
}

#[test]
fn the_name_of_a_platform_is_not_enough() {
    for name in [
        "AGENT_TOKEN",
        "RENDER_TOKEN",
        "KUBERNETES_TOKEN",
        "FLY_TOKEN",
        "CI_PASSWORD",
        "ANDROID_KEYSTORE_PASSWORD",
        "CIRCLE_TOKEN",
        "GITHUB_WEBHOOK_SECRET",
        "GIT_COMMIT",
    ] {
        let tree = Tree::new(&[("a.rb", &format!("ENV.fetch('{name}')\n"))]);
        assert_eq!(tree.certain(&[]), [format!("undefined {name}")]);
    }
    for name in [
        "GITHUB_SHA",
        "GITHUB_TOKEN",
        "CI_JOB_TOKEN",
        "CI_REGISTRY_PASSWORD",
        "KUBERNETES_SERVICE_HOST",
        "RENDER_EXTERNAL_URL",
        "ANDROID_HOME",
        "GIT_AUTHOR_NAME",
        "GIT_CONFIG_GLOBAL",
        "LC_ALL",
    ] {
        let tree = Tree::new(&[("a.rb", &format!("ENV.fetch('{name}')\n"))]);
        assert_eq!(tree.findings(&[]), [""; 0], "{name}");
        let errors = tree.run(&["check", "--verbose"]).stderr;
        let expected =
            format!("a.rb:1: {name} is needed, taken as set by the system or the platform\n");
        assert!(errors.contains(&expected), "{errors}");
        assert!(!tree.run(&["check"]).stderr.contains(name));
    }
}

#[test]
fn a_ruby_guard_belongs_to_its_own_line() {
    let code = "\
raise 'no base' unless ENV['BASE_KEY']
@cdn = ENV['CDN_KEY'] if ENV['CDN_KEY']
raise error unless ENV['FAILED_KEY']
limit = Integer((if small then 1 else ENV['LIMIT_KEY'] end) || 5)
";
    let tree = Tree::new(&[("a.rb", code)]);
    assert_eq!(tree.findings(&[]), ["undefined BASE_KEY"]);
    assert_eq!(tree.certain(&[]), ["undefined BASE_KEY"]);
}

#[test]
fn go_gives_variables_to_a_command_in_many_ways() {
    let code = "\
package a
const OneKey = \"ONE_KEY\"
func a(v string) {
	cmd.Env = append(os.Environ(), OneKey+\"=\"+v, \"TWO_KEY=\"+v, \"THREE_KEY=1\", fmt.Sprintf(\"FOUR_KEY=%s\", v), fmt.Sprintf(\"%s=%s\", names.FiveKey, v))
	os.Setenv(SixKey, v)
}
";
    let names = "package names\nconst FiveKey = \"FIVE_KEY\"\nconst SixKey = \"SIX_KEY\"\n";
    let hook = ["ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN"]
        .map(|name| format!("var {name} = os.Getenv(\"{name}_KEY\")\n"));
    let hook = format!("package b\n{}", hook.concat());
    let tree = Tree::new(&[("a.go", code), ("names/a.go", names), ("b.go", &hook)]);
    assert_eq!(tree.findings(&[]), ["undefined SEVEN_KEY"]);
}

#[test]
fn a_use_in_another_spelling_is_a_use() {
    for (path, content, is_used) in [
        (
            "src/config.rs",
            "make_config! { max_file_size: i64, false; }",
            true,
        ),
        ("a.ts", "f(config.maxFileSize)", true),
        ("a.kt", "val maxFileSize = 1", true),
        ("application.yml", "max-file-size: 1", true),
        ("application.properties", "max.file.size=1", true),
        ("a.ts", "f(config.maxFileSizes)", false),
        ("a.ts", "// maxFileSize", false),
    ] {
        let tree = Tree::new(&[(".env.example", "MAX_FILE_SIZE=1\n"), (path, content)]);
        let expected: &[&str] = if is_used {
            &[]
        } else {
            &["unused MAX_FILE_SIZE"]
        };
        assert_eq!(tree.findings(&[]), expected, "{path} {content}");
    }
}

#[test]
fn defaults_that_a_program_loads_are_no_example() {
    let tree = Tree::new(&[
        ("a.js", "f(process.env.API_KEY, process.env.API_HOST)\n"),
        (".env.defaults", "API_HOST=localhost\n"),
    ]);
    assert_eq!(tree.findings(&[]), ["undefined API_KEY"]);
    assert_eq!(
        tree.run(&["example"]).stdout,
        "added API_KEY to .env.example\n"
    );
    assert_eq!(tree.read(".env.defaults"), "API_HOST=localhost\n");
}

#[test]
fn many_through_one_class_are_not_certain() {
    let class = |count: usize| {
        let fields: Vec<_> = (0..count).map(|n| format!("    key_{n}: str\n")).collect();
        format!("class S(BaseSettings):\n{}", fields.concat())
    };
    let direct: Vec<_> = (0..20)
        .map(|n| format!("os.environ['MUST_{n}']\n"))
        .collect();
    let direct = direct.concat();
    for (code, expected) in [
        (class(10), 10),
        (class(11), 0),
        (format!("import os\n{direct}"), 20),
        (format!("import os\n{direct}{}", class(11)), 20),
    ] {
        let tree = Tree::new(&[("a.py", &code)]);
        assert_eq!(tree.certain(&[]).len(), expected, "{code}");
    }
}

#[test]
fn a_name_in_a_constant_is_set_as_well() {
    let read = "import os\nfrom names import NAME\nos.environ[NAME]\n";
    for (path, code) in [
        ("b.py", "import os\nos.environ.setdefault(NAME, '1')\n"),
        ("b.py", "import os\nos.environ[names.NAME] = '1'\n"),
    ] {
        let tree = Tree::new(&[
            ("names.py", "NAME = 'API_KEY'\n"),
            ("a.py", read),
            (path, code),
        ]);
        assert_eq!(tree.findings(&[]), [""; 0], "{code}");
    }
    for (path, code) in [
        (
            "a.ts",
            "const NAME = 'API_KEY'\nprocess.env[NAME] = '1'\nf(process.env.API_KEY)\n",
        ),
        (
            "a.rb",
            "NAME = 'API_KEY'\nENV[NAME] = '1'\nENV.fetch(NAME)\n",
        ),
        (
            "a.rs",
            "const NAME: &str = \"API_KEY\";\nfn a() { env::set_var(NAME, \"1\"); env::var(NAME).unwrap(); }\n",
        ),
    ] {
        assert_eq!(Tree::new(&[(path, code)]).findings(&[]), [""; 0], "{code}");
    }
}

#[test]
fn a_function_with_the_name_of_a_known_one_changes_nothing() {
    let own = "package a\nfunc Getenv(name string) string { v := os.Getenv(name); if v == \"\" { log.Fatal(name) }; return v }\n";
    let code = "package b\nfunc b() error { if on { if os.Getenv(\"API_KEY\") == \"\" { return fmt.Errorf(\"no key\") } }; return nil }\n";
    let tree = Tree::new(&[("a.go", own), ("b.go", code)]);
    assert_eq!(tree.certain(&[]), [""; 0]);
}

#[test]
fn what_only_looks_like_a_variable_is_left_alone() {
    let helper = "import os\ndef maybe(name, default=None):\n    if name in os.environ:\n        return os.environ[name]\n    return default\nmaybe('API_KEY')\n";
    let library = "import environ\nenv = environ.FileAwareEnv(API_KEY=(str, ''))\nenv('API_KEY')\n";
    let dictionary =
        "def a(env):\n    if not env.get('API_KEY'):\n        raise ValueError('no key')\n";
    let nested =
        "const types = z.object({ DATE: z.object({}), URL: z.object({}), USER: z.object({}) })\n";
    let list = "mapfile -d '' FILES < <(find .)\nrun \"${FILES[@]}\"\n";
    let power = "jobs:\n  a:\n    steps:\n      - run: |\n          $env:A\n          if ($LASTEXITCODE -ne 0) { exit }\n";
    for (path, content) in [
        ("a.py", helper),
        ("a.py", library),
        ("a.py", dictionary),
        ("a.ts", nested),
        ("a.sh", list),
        (".github/workflows/a.yml", power),
        (".github/workflows/a.yml", &power.replace("$env:A", "b")),
    ] {
        assert_eq!(
            Tree::new(&[(path, content)]).findings(&[]),
            [""; 0],
            "{content}"
        );
    }
}

#[test]
fn nothing_is_certainly_missing_without_a_list() {
    let code = "import os\nos.environ['API_KEY']\n";
    let note = "envstray: 1 variable would stop the program, but no .env.example lists what it needs. envstray example makes one\n";
    for (list, is_certain) in [
        ("other/.env.example", false),
        (".env", false),
        (".env.example", true),
        (".env.production", true),
    ] {
        let tree = Tree::new(&[("app/a.py", code), (list, "OTHER=1\n")]);
        let run = tree.run(&["check", "--only", "undefined"]);
        assert_eq!(run.code, Some(i32::from(is_certain)), "{list}");
        assert_eq!(
            run.stderr.ends_with(note),
            !is_certain,
            "{list} {}",
            run.stderr
        );
        assert_eq!(tree.run(&["check", "--strict"]).code, Some(1));
    }
    // Compose needs no list to stop.
    let compose = "services:\n  a:\n    image: a:${KEY:?no key}\n";
    let tree = Tree::new(&[("compose.yaml", compose)]);
    assert_eq!(tree.run(&["check"]).code, Some(1));
    // The file that is made is a list, so whatever is new in the code is certain.
    let tree = Tree::new(&[("a.py", code)]);
    tree.run(&["example"]);
    assert_eq!(tree.run(&["check"]).code, Some(0));
    tree.write("b.py", b"import os\nos.environ['NEW_KEY']\n");
    assert_eq!(tree.run(&["check"]).code, Some(1));
}

#[test]
fn an_example_counts_although_a_rule_of_git_covers_it() {
    let code = "import os\nos.environ['API_KEY']\n";
    for (list, expected) in [
        (".env.example", None),
        (".env", Some("undefined API_KEY")),
        (".env.production", Some("undefined API_KEY")),
    ] {
        let tree = Tree::new(&[
            (".gitignore", ".env*\n"),
            ("a.py", code),
            (list, "API_KEY=1\n"),
        ]);
        let found = tree.findings(&["--only", "undefined"]);
        assert_eq!(found, Vec::from_iter(expected), "{list}");
    }
}

const STOPS: &str = "if (!process.env.STOP_KEY) throw new Error('no key')\n";

#[test]
fn a_script_gives_nothing_to_a_program_that_needs_it() {
    for (script, is_certain) in [
        ("STOP_KEY=x node a.js\n", true),
        ("STOP_KEY=x\necho $STOP_KEY\n", true),
        // What it hands on may be there when it starts the program.
        ("export STOP_KEY=x\nnode a.js\n", false),
        ("STOP_KEY=x\nexport STOP_KEY\nnode a.js\n", false),
    ] {
        let tree = Tree::new(&[
            ("a.js", STOPS),
            ("start.sh", script),
            (".env.example", "A_NAME=\n"),
        ]);
        let found = ["undefined STOP_KEY"];
        let only = ["--only", "undefined"];
        assert_eq!(tree.findings(&only), found, "{script}");
        let certain: &[&str] = if is_certain { &found } else { &[] };
        assert_eq!(tree.certain(&only), certain, "{script}");
    }
    // The script itself has it, and what the program sets is there for all of it.
    let tree = Tree::new(&[("a.sh", "STOP_KEY=x\nb \"$STOP_KEY\"\n")]);
    assert_eq!(tree.findings(&["--verbose"]), [""; 0]);
    let tree = Tree::new(&[("a.js", STOPS), ("b.js", "process.env.STOP_KEY = 1\n")]);
    assert_eq!(tree.findings(&[]), [""; 0]);
}

#[test]
fn a_step_of_a_workflow_gives_nothing_to_a_program_that_needs_it() {
    let step =
        "jobs:\n  a:\n    steps:\n      - run: node a.js\n        env:\n          STOP_KEY: x\n";
    let written = "jobs:\n  a:\n    steps:\n      - run: echo \"STOP_KEY=x\" >> \"$GITHUB_ENV\"\n";
    let whole = "env:\n  STOP_KEY: x\njobs:\n  a:\n    steps:\n      - run: node a.js\n";
    for (workflow, expected) in [(step, 1), (written, 1), (whole, 0)] {
        let tree = Tree::new(&[("a.js", STOPS), (".github/workflows/a.yml", workflow)]);
        let found = tree.findings(&["--only", "undefined"]);
        assert_eq!(found, vec!["undefined STOP_KEY"; expected], "{workflow}");
    }
}

#[test]
fn compose_stops_whatever_else_mentions_the_name() {
    let compose =
        "services:\n  a:\n    image: a\n    environment:\n      STOP_KEY: ${STOP_KEY:?none}\n";
    let step = "jobs:\n  a:\n    steps:\n      - run: STOP_KEY=x docker compose config\n      - run: up\n        env:\n          STOP_KEY: x\n";
    let other = "services:\n  a:\n    image: a\n    environment:\n      STOP_KEY: x\n";
    let mut files = vec![
        ("compose.yaml", compose),
        (".env.example", "A_NAME=\n"),
        ("a.rb", "raise 'STOP_KEY is required' if missing\n"),
        (".github/workflows/a.yml", step),
        ("compose.test.yaml", other),
        ("chart/values.yaml", "STOP_KEY: x\n"),
    ];
    let certain = Tree::new(&files).certain(&[]);
    assert_eq!(certain, ["undefined STOP_KEY"]);
    let script = ("up.sh", "STOP_KEY=x docker compose up\n");
    files.push(script);
    assert_eq!(Tree::new(&files).certain(&[]), [""; 0]);
    files.pop();
    files[1].1 = "STOP_KEY=\n";
    assert_eq!(Tree::new(&files).findings(&[]), [""; 0]);
}
