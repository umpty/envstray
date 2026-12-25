//! What is found in files that are not plain code.

use crate::common::Tree;

/// The names that are used and the names that are defined in one file.
fn found(path: &str, content: &str) -> (Vec<String>, Vec<String>) {
    let run = Tree::new(&[(path, content)]).run(&["list", "--json", "--verbose"]);
    let names = |key: &str| {
        let variables = run.json().into_iter();
        variables
            .filter(|variable| !variable[key].as_array().unwrap().is_empty())
            .map(|variable| variable["name"].as_str().unwrap().to_owned())
            .collect()
    };
    (names("uses"), names("definitions"))
}

#[test]
fn code_between_marks_is_read() {
    for (path, content, expected) in [
        (
            "a.html.erb",
            "<p>don't</p><%= ENV['A_KEY'] %>\n<%# ENV['B_KEY'] %>",
            "A_KEY",
        ),
        (
            "config/a.yml",
            "it: <%= ENV.fetch('A_KEY') %>\n# <%= ENV['B_KEY'] %>\n",
            "A_KEY",
        ),
        (
            "a.blade.php",
            "it's {{ env('A_KEY') }} env('B_KEY')",
            "A_KEY",
        ),
        (
            "a.blade.php",
            "<p>it's</p>\n@if(env('A_KEY') !== '')\nenv('B_KEY')",
            "A_KEY",
        ),
        ("a.yml.erb", "a: <%%= ENV['A_KEY'] %>", ""),
        ("a.blade.php", "@php $a = env('A_KEY'); @endphp", "A_KEY"),
        (
            "services.php",
            "<?php $a->set('b', '%env(bool:A_KEY)%');",
            "A_KEY",
        ),
        (
            "a.php",
            "getenv('B_KEY') <?= getenv('A_KEY') ?> getenv('C_KEY')",
            "A_KEY",
        ),
        (
            "index.html",
            "<a href=\"%VITE_KEY%\">100% of %B_KEY%</a>",
            "VITE_KEY",
        ),
        (
            "services.yaml",
            "a: '%env(int:A_KEY)%'\nb: '%env(default::B_KEY)%'",
            "A_KEY,B_KEY",
        ),
        (
            "a.vue",
            "<p>don't</p>\n<script>f(import.meta.env.VITE_KEY)</script>",
            "VITE_KEY",
        ),
        (
            "bin/run",
            "#!/usr/bin/env node\nf(process.env.A_KEY)",
            "A_KEY",
        ),
        (
            "bin/run",
            "#!/usr/bin/env python3\nimport os\nos.environ['A_KEY']",
            "A_KEY",
        ),
        ("bin/run", "#!/usr/bin/env ruby\nENV['A_KEY']", "A_KEY"),
        ("bin/run", "#!/usr/bin/php\n<?php getenv('A_KEY');", "A_KEY"),
        ("bin/run", "#!/bin/sh\nf \"$A_KEY\"", "A_KEY"),
        ("bin/run", "#!/usr/bin/perl\n$A_KEY", ""),
        ("schema.prisma", "url = env(\"A_KEY\")", "A_KEY"),
    ] {
        let (uses, _) = found(path, content);
        assert_eq!(uses.join(","), expected, "{path} {content}");
    }
}

#[test]
fn a_workflow_is_read_in_every_place() {
    let workflow = "\
env:
  TOP: 1
jobs:
  one:
    env:
      JOB: 1
    container:
      image: a
      env:
        CONTAINER: 1
    services:
      db:
        image: b
        env:
          SERVICE: 1
    steps:
      - uses: c
        env:
          ACTION: 1
      - run: |
          echo \"${{ env.TOP }} it's $JOB\"
          NAME=1
          echo \"WRITTEN<<EOF\" >> \"$GITHUB_ENV\"
        env:
          STEP: 1
      - shell: pwsh
        run: echo $env:POWER $Other
";
    let (uses, definitions) = found(".github/workflows/a.yml", workflow);
    // `$GITHUB_ENV` is a use as well.
    assert_eq!(uses, ["GITHUB_ENV", "JOB", "POWER", "TOP"]);
    let expected = [
        "ACTION",
        "CONTAINER",
        "JOB",
        "NAME",
        "SERVICE",
        "STEP",
        "TOP",
        "WRITTEN",
    ];
    assert_eq!(definitions, expected);
    let action = "runs:\n  steps:\n    - run: f \"$A_KEY\"\n      env:\n        B_KEY: 1\n";
    let (uses, definitions) = found("some/action.yml", action);
    assert_eq!(
        (uses.join(","), definitions.join(",")),
        ("A_KEY".into(), "B_KEY".into())
    );
}

#[test]
fn gitlab_uses_have_a_fallback() {
    let pipeline = "variables:\n  TOP: 1\ntest:\n  variables:\n    JOB: 1\n  script:\n    - f \"$SECRET_KEY\"\n";
    let (uses, definitions) = found(".gitlab-ci.yml", pipeline);
    assert_eq!(
        (uses.join(","), definitions.join(",")),
        ("SECRET_KEY".into(), "JOB,TOP".into())
    );
    assert_eq!(
        Tree::new(&[(".gitlab-ci.yml", pipeline)]).findings(&[]),
        [""; 0]
    );
}

#[test]
fn compose_variables_know_their_line() {
    let compose = "services:\n  a:\n    image: a\n    command: |\n      one\n      two $$NOT ${A_KEY:-${B_KEY}}\n    env_file:\n      - path: ./sub/a.env\n";
    let tree = Tree::new(&[
        ("deploy/compose.yaml", compose),
        ("deploy/sub/a.env", "FOREIGN=1\n"),
    ]);
    let lines: Vec<_> = tree
        .run(&["list", "--json", "--name", "?_KEY"])
        .json()
        .iter()
        .map(|variable| variable["uses"][0]["line"].as_u64())
        .collect();
    assert_eq!(lines, [Some(6), Some(6)]);
    assert_eq!(tree.findings(&[]), ["undefined B_KEY"]);
}

#[test]
fn a_bundle_mentions_names_but_uses_none() {
    let bundle = format!("f(process.env.A_KEY);{}", "x();".repeat(2000));
    let tree = Tree::new(&[("a.js", &bundle), (".env.example", "A_KEY=\nB_KEY=\n")]);
    assert_eq!(tree.findings(&[]), ["unused B_KEY"]);
    assert_eq!(Tree::new(&[("a.js", &bundle)]).findings(&[]), [""; 0]);
}

#[test]
fn a_file_for_another_program_is_left_alone() {
    let env = "BIND_TO=1\nPOLICY_FILE=1\nTARGET=1\n";
    let tree = Tree::new(&[("proxy.env", env)]);
    assert_eq!(tree.findings(&[]), [""; 0]);
    tree.write("a.py", b"import os\nos.environ['BIND_TO']\n");
    assert_eq!(tree.findings(&[]), ["unused POLICY_FILE"]);
}

#[test]
fn what_deployment_files_provide_is_not_missing() {
    let code = "f(process.env.TABLE_NAME)\n";
    for (path, content, expected) in [
        ("main.tf", "TABLE_NAME = \"a\"", &[][..]),
        ("Dockerfile", "ENV TABLE_NAME=a", &[]),
        (
            "k8s/app.yaml",
            "- name: TABLE_NAME\n  value: a",
            &["undocumented TABLE_NAME"],
        ),
        (
            "package.json",
            "{\"scripts\": {\"build\": \"TABLE_NAME=1 vite build\"}}",
            &[],
        ),
        (
            "package.json",
            "{\"keywords\": [\"TABLE_NAME\"]}",
            &["undocumented TABLE_NAME"],
        ),
        (
            "turbo.json",
            "{\"globalEnv\": [\"TABLE_NAME\"]}",
            &["undefined TABLE_NAME"],
        ),
        ("README.md", "TABLE_NAME", &["undefined TABLE_NAME"]),
        (
            "app.conf.example",
            "# TABLE_NAME=1",
            &["undocumented TABLE_NAME"],
        ),
    ] {
        let tree = Tree::new(&[("a.js", code), (".env.example", ""), (path, content)]);
        assert_eq!(tree.findings(&[]), expected, "{path}");
    }
}

#[test]
fn laravel_reads_its_own_configuration() {
    let config = "<?php return ['a' => env('REDIS_URL'), 'b' => env('SHOP_KEY')];";
    let files = [
        ("config/services.php", config),
        (".env.example", "BROADCAST_CONNECTION=log\nSHOP_OLD=\n"),
    ];
    let tree = Tree::new(&files);
    tree.write("artisan", b"#!/usr/bin/env php\n");
    assert_eq!(
        tree.findings(&[]),
        ["undefined SHOP_KEY", "unused SHOP_OLD"]
    );
    let expected = [
        "undefined REDIS_URL",
        "undefined SHOP_KEY",
        "unused BROADCAST_CONNECTION",
        "unused SHOP_OLD",
    ];
    assert_eq!(Tree::new(&files).findings(&[]), expected);
}

#[test]
fn a_schema_decides_for_the_whole_project() {
    let schema = "export const schema = z.object({ A_KEY: z.string(), B_KEY: z.string().optional(), C_KEY: withDefault });\nconst withDefault = z.string().default('a');\n";
    let tree = Tree::new(&[
        ("schema.ts", schema),
        (
            "main.ts",
            "f(process.env.A_KEY, process.env.B_KEY, process.env.C_KEY)\n",
        ),
    ]);
    assert_eq!(tree.findings(&[]), ["undefined A_KEY"]);
    let union = "z.discriminatedUnion('ON', [z.object({ ON: z.literal('1'), A_KEY: z.string(), B_KEY: z.string() }), z.object({ ON: z.literal('0'), A_KEY: z.string(), B_KEY: z.string() })])";
    assert_eq!(Tree::new(&[("a.ts", union)]).findings(&[]), [""; 0]);
}

#[test]
fn a_class_is_a_schema_only_when_it_says_so() {
    let fields = "ONE_KEY: string; TWO_KEY: string; protected readonly SOME_KEY = SOME_KEY;";
    for (class, expected) in [
        (format!("class Settings {{ {fields} }}"), 2),
        (format!("class List {{ {fields} }}"), 0),
        (format!("class List {{ @IsString() {fields} }}"), 2),
    ] {
        let tree = Tree::new(&[("a.ts", &class)]);
        assert_eq!(tree.findings(&[]).len(), expected, "{class}");
    }
}

#[test]
fn a_test_inside_a_rust_file_does_not_need_a_variable() {
    let code = "\
fn a() { f(env::var(\"A_KEY\").unwrap()) }
#[cfg(not(test))]
fn b() { f(env::var(\"B_KEY\").unwrap()) }
#[cfg(test)]
mod tests {
    #[test]
    fn c() { f(env::var(\"C_KEY\").unwrap()) }
}
#[tokio::test]
#[ignore]
async fn d() { f(env::var(\"D_KEY\").unwrap()) }
fn e() { f(env::var(\"E_KEY\").unwrap()) }
";
    let expected = ["undefined A_KEY", "undefined B_KEY", "undefined E_KEY"];
    assert_eq!(Tree::new(&[("a.rs", code)]).findings(&[]), expected);
}

#[test]
fn compose_files_can_have_any_name() {
    let compose = "services:\n  a:\n    image: a:${A_KEY}\n    env_file: a/.env.example\n";
    let tree = Tree::new(&[("stack.yml", compose), ("a/.env.example", "B_KEY=\n")]);
    assert_eq!(tree.findings(&[]), ["undefined A_KEY"]);
    let other = "services:\n  a: ${A_KEY}\n";
    assert_eq!(Tree::new(&[("stack.yml", other)]).findings(&[]), [""; 0]);
}

#[test]
fn a_file_with_the_value_is_an_alternative() {
    let code = "package a\nvar a = os.Getenv(\"A_KEY_FILE\")\n";
    let tree = Tree::new(&[("a.go", code)]);
    assert_eq!(tree.findings(&[]), ["undefined A_KEY_FILE"]);
    tree.write("b.go", b"package a\nvar b = os.Getenv(\"A_KEY\")\n");
    assert_eq!(tree.findings(&[]), ["undefined A_KEY"]);
}

#[test]
fn a_pipeline_with_services_is_not_for_compose() {
    let pipeline = "steps:\n  a:\n    image: a\n    commands:\n      - 'A_KEY=1'\n      - 'b $A_KEY'\nservices:\n  b:\n    image: b\n    environment:\n      B_KEY: 1\n";
    let tree = Tree::new(&[("ci/test.yaml", pipeline), (".env.example", "")]);
    assert_eq!(tree.findings(&[]), [""; 0]);
}

#[test]
fn a_collection_of_compose_files_needs_nothing() {
    let compose = "services:\n  a:\n    image: a:${A_KEY}\n";
    let tree = Tree::new(&[("templates/shop.yaml", compose)]);
    assert_eq!(tree.findings(&["--optional"]), [""; 0]);
    let tree = Tree::new(&[("stacks/shop.yaml", compose)]);
    assert_eq!(tree.findings(&[]), ["undefined A_KEY"]);
}

#[test]
fn a_reading_of_a_part_of_the_file_does_not_hide_the_rest() {
    let code = "\
delete process.env.GONE;
f(process.env['ONE']); f(process['env'].TWO); f(globalThis.process.env.THREE);
f(other.process.env.NOT); f(process.env.hasOwnProperty('x')); f(import.meta.env.MODE);
f(import.meta?.env?.FOUR); process.env.FIVE ||= 1; Deno.env.set('SIX', 1); f(Deno.env.has('SEVEN'));
import type { env } from 'node:process'; f(env.EIGHT);
";
    let (uses, definitions) = found("a.ts", code);
    assert_eq!(
        uses,
        ["EIGHT", "FIVE", "FOUR", "ONE", "SEVEN", "THREE", "TWO"]
    );
    assert_eq!(definitions, ["FIVE", "SIX"]);
}

#[test]
fn settings_libraries_of_go_and_rust_give_prefixes() {
    for (path, code) in [
        (
            "a.go",
            "viper.SetEnvPrefix(\"shop\")\nviper.AutomaticEnv()\n",
        ),
        ("a.go", "envconfig.Process(\"shop\", &config)\n"),
        ("a.rs", "Env::prefixed(\"SHOP_\")"),
        ("a.rs", "config::Environment::with_prefix(\"shop\")"),
        (
            "a.py",
            "class S(BaseSettings):\n    model_config = SettingsConfigDict(env_prefix='shop_')\n    a: str = 'a'\n",
        ),
        (
            "a.js",
            "Object.keys(process.env).filter((name) => name.startsWith('SHOP_'))",
        ),
        ("a.js", "limit(process.env[`SHOP_${name}`])"),
        ("a.js", "f(process.env[`${prefix}_KEY`], \"SHOP\")"),
        (
            "a.py",
            "import os\nos.environ[prefix + '_KEY']\nread('SHOP')\n",
        ),
    ] {
        let tree = Tree::new(&[(path, code), (".env.example", "SHOP_KEY=\nOTHER=\n")]);
        assert_eq!(
            tree.findings(&["--only", "unused"]),
            ["unused OTHER"],
            "{code}"
        );
    }
    let tree = Tree::new(&[
        ("a.go", "viper.AutomaticEnv()\nviper.Get(\"shop_key\")\n"),
        (".env.example", "SHOP_KEY=\nOTHER=\n"),
    ]);
    assert_eq!(tree.findings(&[]), ["unused OTHER"]);
}
