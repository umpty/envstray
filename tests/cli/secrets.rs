//! No value may appear in any output, whatever the files look like.

use proptest::prelude::*;

use crate::common::Tree;

const SECRET: &str = "hunter2";

#[test]
fn no_command_shows_a_value() {
    let env = format!(
        "PLAIN={SECRET}\nPLAIN={SECRET}\nQUOTED=\"{SECRET}\nSECOND={SECRET}\"\nexport EXPORTED='{SECRET}'\n{SECRET} is no assignment\n{SECRET}\n: {SECRET}\nOPEN=\"{SECRET}\n"
    );
    let compose = format!(
        "services:\n  app:\n    build: .\n    environment:\n      - TOKEN={SECRET}\n      - OTHER={SECRET}\n      - OTHER={SECRET}\n    command: run ${{MISSING:-{SECRET}}} ${{REQUIRED:?{SECRET}}}\n"
    );
    let workflow = format!(
        "env:\n  CI_KEY: {SECRET}\njobs:\n  a:\n    steps:\n      - run: NAME={SECRET} f \"${{A_KEY:-{SECRET}}}\" $B_KEY\n"
    );
    let code = format!(
        "process.env.A = \"{SECRET}\"\nf(process.env.B || \"{SECRET}\")\nf(process.env[\"{SECRET} \"])\nf(process.env.C)\n"
    );
    let tree = Tree::new(&[
        (".env", &env),
        (".env.example", &env),
        ("compose.yaml", &compose),
        (".github/workflows/ci.yml", &workflow),
        ("a.js", &code),
        ("broken/compose.yaml", &format!("a: [{SECRET}\n b: }}\n")),
    ]);
    for arguments in [
        &["check", "--verbose", "--optional"][..],
        &["check", "--json", "--verbose", "--optional"],
        &["list", "--verbose"],
        &["list", "--json"],
        &["example", "--dry-run", "--verbose", "--optional"],
    ] {
        let run = tree.run(arguments);
        let output = format!("{}{}", run.stdout, run.stderr);
        assert!(!output.contains(SECRET), "{arguments:?}\n{output}");
        assert_ne!(output, "");
    }
    // An example with an open quote is not completed.
    let env = env.replace("OPEN=\"", "OPEN=");
    tree.write(".env.example", env.as_bytes());
    let run = tree.run(&["example", "--optional"]);
    assert!(!run.stdout.contains(SECRET) && !run.stdout.is_empty());
    let added = tree.read(".env.example").split_off(env.len());
    assert!(!added.is_empty() && !added.contains(SECRET), "{added}");
}

#[test]
fn a_key_over_several_lines_is_not_taken_for_names() {
    let body = "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nQmFzZTY0IGRhdGE=\nZW5kIG9mIGRhdGE==\n";
    for env in [
        format!("KEY=-----BEGIN X-----\n{body}-----END X-----\nNEXT=1\nLAST=1\n"),
        format!("KEY=\"-----BEGIN X-----\n{body}-----END X-----\"\nNEXT=1\nLAST=1\n"),
        format!("KEY=start\n{body}NEXT=1\nLAST=1\n"),
    ] {
        let tree = Tree::new(&[(".env", &env)]);
        for arguments in [&["list", "--verbose"][..], &["check", "--verbose"]] {
            let run = tree.run(arguments);
            let output = format!("{}{}", run.stdout, run.stderr);
            for part in ["MIIE", "QmFz", "ZW5k"] {
                assert!(!output.contains(part), "{output}");
            }
            assert!(output.contains("LAST"), "{output}");
        }
    }
}

/// Values with the marker `@` where a part of a secret would be.
const FORMS: [&str; 34] = [
    "tr$@",
    "tr$@x",
    "$@$@",
    "${@}",
    "a${@}b",
    "${@:-@}",
    "\\$@",
    "\"tr$@\"",
    "'tr$@'",
    "`$@`",
    "\"one\n@=two\nthree\"",
    "'one\n@=two\n@\n'",
    "`one\n@=\n`",
    "\"\"\"\n@=1\n\"\"\"",
    "\"never closed\n@=1\n@=\n",
    "'never closed\n@: 1\n",
    "\"x\ny\" z\"\n@=1",
    "\"C:\\\"\n@=1",
    "x\\\n@=1",
    "$(cat <<E\n@=1\nE\n)",
    "<<E\n@=1\nE\n@=\nE",
    "{\"@\": \"@\"}",
    "{\n  \"@\": \"@\",\n  \"b\": {\"@\": 1}\n}",
    "[\n\"@\",\n'@': 1\n]",
    "{\n\"@\": 1,\n@=2\n",
    "-----BEGIN X-----\n@=\n@==\n-----END X-----",
    "\n-----BEGIN X-----\n@=\n-----END X-----",
    "-----BEGIN X-----\n@=\n@: 1\n",
    "\"-----BEGIN X-----\n@=\n-----END X-----\"",
    "abc+/\n@+/@\n@=",
    "word word\n@ @\n@=x",
    "postgres://a:$@@host/@",
    "x # $@",
    "@=@&@=@",
];

/// The body of a service, with the marker where a password was written without
/// doubling its dollar sign.
const COMPOSE_FORMS: [&str; 18] = [
    "command: run --pw tr0ub4dor$@",
    "command: [\"run\", \"--pw=tr0ub4dor$@\"]",
    "command: run $@ now",
    "command: |\n  run\n  --pw a$@\n",
    "entrypoint: sh -c 'mysql -p$@x'",
    "labels:\n  - \"auth=admin:$apr1$@$@/x.\"",
    "labels:\n  auth: admin:$apr1$@$@",
    "build:\n  context: .\n  args:\n    - PW=x$@",
    "build:\n  context: .\n  args:\n    PW: x$@/y",
    "secrets:\n  - content: a$@",
    "environment:\n  A_KEY: a$@",
    "environment:\n  - A_KEY=a$@$@",
    "environment:\n  A_KEY: ${B_KEY:-a$@}",
    "environment:\n  A_KEY: a${@",
    "healthcheck:\n  test: curl -u me:x$@ http://a",
    "image: a:$@-x",
    "volumes:\n  - ./a$@:/b",
    "x-$@: 1",
];

/// What every command says in every format. The last one changes the example.
fn every_output(tree: &Tree) -> Vec<String> {
    let commands = [
        &["check"][..],
        &["check", "--verbose"],
        &["check", "--strict", "--optional", "--verbose"],
        &["check", "--json"],
        &["check", "--json", "--optional", "--verbose"],
        &["list"],
        &["list", "--verbose"],
        &["list", "--json", "--verbose"],
        &["example", "--dry-run", "--optional"],
        &["example", "--verbose", "--optional"],
    ];
    commands
        .into_iter()
        .map(|arguments| {
            let run = tree.run(arguments);
            format!("{arguments:?}\n{}{}", run.stdout, run.stderr)
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    /// Puts a marker into values in every way that could make a part of a value
    /// look like a name.
    #[test]
    fn no_part_of_a_value_is_shown(
        forms in prop::collection::vec(0..FORMS.len(), 1..4),
        marker in prop::sample::select(vec!["ZQJXW3PEHPK3PXPA", "zqjxwvkcorrect", "zQJxw9Vk", "ZQJXWVKCORRECT", "ZQJXW_VK"]),
        path in prop::sample::select(vec![".env", ".env.example", "a/.env.local", "b.env"]),
        line_break in prop::sample::select(vec!["\n", "\r\n"]),
        padding in prop::sample::select(vec!["", "=", "==", "===", "====", "======", "=,", "====,"]),
        in_compose in prop::collection::vec(0..COMPOSE_FORMS.len(), 0..4),
    ) {
        let mut env = String::new();
        for (number, form) in forms.iter().enumerate() {
            env.extend([format!("NAME_{number}="), FORMS[*form].replace('@', marker), "\n".to_owned()]);
        }
        // An encoded secret with a last line of its own.
        if !padding.is_empty() && !marker.contains('_') {
            env.extend([marker, padding, "\n"]);
        }
        let env = env.replace('\n', line_break);
        let tree = Tree::new(&[
            (path, &env),
            ("a.js", "f(process.env.NAME_0, process.env.NAME_9)\n"),
        ]);
        let mut services = String::from("services:\n");
        for (number, form) in in_compose.iter().enumerate() {
            let form = COMPOSE_FORMS[*form].replace('@', marker);
            let form = form.replace('\n', "\n    ");
            services.extend([format!("  s{number}:\n    "), form, "\n".to_owned()]);
        }
        tree.write("compose.yaml", services.as_bytes());
        let outputs = every_output(&tree);
        let example = std::fs::read_to_string(tree.path(".env.example")).unwrap_or_default();
        let added = example.strip_prefix(env.as_str()).unwrap_or(&example).to_owned();
        for output in outputs.into_iter().chain([added]) {
            let is_shown = output.to_lowercase().contains(&marker[..4].to_lowercase());
            prop_assert!(!is_shown, "{path}\n{env}\n{services}\n{output}");
        }
    }
}

#[test]
fn no_part_of_a_value_in_another_file_is_shown() {
    for (path, content) in [
        (
            ".envrc",
            "export A_KEY=one$MARKER\nexport B_KEY=MARKER=\nexport C_KEY=\"x$MARKER\"\n",
        ),
        (
            "compose.yaml",
            "services:\n  a:\n    environment:\n      A_KEY: one$MARKER\n  b:\n    environment:\n      - A_KEY=one$MARKER$marker\n",
        ),
        (
            ".github/workflows/a.yml",
            "env:\n  A_KEY: https://env.marker.com\njobs:\n  a:\n    steps:\n      - run: echo \"A_KEY=MARKER=\" >> \"$GITHUB_ENV\"\n",
        ),
    ] {
        let tree = Tree::new(&[(path, content)]);
        for arguments in [&["check", "--verbose"][..], &["list", "--json"]] {
            let run = tree.run(arguments);
            let output = format!("{}{}", run.stdout, run.stderr);
            assert!(
                !output.to_lowercase().contains("marker"),
                "{path}\n{output}"
            );
        }
    }
}

#[test]
fn a_name_in_a_value_counts_when_something_else_has_it() {
    let tree = Tree::new(&[
        (
            ".env.production",
            "HOST_NAME=a\nURL=http://$HOST_NAME/$OTHER\nAPIKEYVALUE=\n",
        ),
        ("a.js", "f(process.env.URL, process.env.APIKEYVALUE)\n"),
    ]);
    assert_eq!(tree.findings(&[]), [""; 0]);
    let names = tree.run(&["list"]).stdout;
    assert!(
        names.contains("HOST_NAME\n  used     .env.production:2") && !names.contains("OTHER"),
        "{names}"
    );
    assert!(
        names.contains("APIKEYVALUE\n  used     a.js:1\n  defined  .env.production:3"),
        "{names}"
    );
    let compose = "services:\n  a:\n    environment:\n      URL: http://$HOST_NAME\n      ONE: $WHOLE\n      TWO: a$ME\n";
    let tree = Tree::new(&[
        ("compose.yaml", compose),
        (".env.production", "HOST_NAME=a\n"),
    ]);
    let run = tree.run(&["check"]);
    assert!(
        run.stdout.contains("WHOLE") && !run.stdout.contains("HOST_NAME"),
        "{}",
        run.stdout
    );
    let note = "compose.yaml:6: a $ before a name that nothing defines, write $$ for a dollar sign";
    assert!(run.stderr.contains(note), "{}", run.stderr);
}

#[test]
fn padded_data_is_no_name() {
    for padding in ["=", "==", "===", "====", "======", "====,"] {
        let example = format!("TOTP_SECRET=\nJBSWY3DPEHPK3PXP{padding}\n");
        let tree = Tree::new(&[(".env.example", &example)]);
        for output in every_output(&tree) {
            assert!(!output.contains("JBSW"), "{padding}\n{output}");
        }
    }
}

#[test]
fn a_dollar_sign_in_a_password_of_compose_makes_no_name() {
    for service in COMPOSE_FORMS {
        let service = service.replace('@', "CORRECTHORSE").replace('\n', "\n    ");
        let compose = format!("services:\n  a:\n    {service}\n");
        let secrets = "secrets:\n  key:\n    content: a$CORRECTHORSE\n";
        // A script alone does not make it a name for the example.
        for script in ["", "deploy \"$CORRECTHORSE\"\n"] {
            let tree = Tree::new(&[
                ("compose.yaml", &format!("{compose}{secrets}")),
                (".env.example", "A_NAME=\n"),
                ("a.sh", script),
            ]);
            let outputs = every_output(&tree);
            let is_shown = outputs.iter().any(|output| output.contains("CORRECT"));
            assert!(!is_shown || !script.is_empty(), "{compose}\n{outputs:?}");
            let example = tree.read(".env.example");
            assert!(!example.contains("CORRECT"), "{compose}\n{example}");
        }
    }
}

#[test]
fn a_second_copy_of_a_password_is_no_witness() {
    let compose = "services:\n  a:\n    command: run --pw tr$CORRECTHORSE\n";
    let script = "run --pw \"tr$CORRECTHORSE\"\n";
    for (path, env) in [
        ("a.sh", "B_NAME=\n"),
        ("test/a.sh", "B_NAME=\n"),
        ("a.sh", "B_NAME=x\\\nCORRECTHORSE=\n"),
    ] {
        let tree = Tree::new(&[
            (".env.example", "A_NAME=\n"),
            ("compose.yaml", compose),
            ("deploy/.env.production", env),
            (path, script),
        ]);
        every_output(&tree);
        let example = tree.read(".env.example");
        assert!(!example.contains("CORRECT"), "{path} {env}\n{example}");
    }
}

#[test]
fn a_name_that_stands_alone_in_compose_is_shown() {
    for value in [
        "$IMAGE_TAG",
        "${IMAGE_TAG}",
        "a:${IMAGE_TAG}",
        "a:${IMAGE_TAG:?none}",
    ] {
        let compose = format!("services:\n  a:\n    image: {value}\n");
        let tree = Tree::new(&[("compose.yaml", &compose)]);
        assert_eq!(tree.findings(&[]), ["undefined IMAGE_TAG"], "{value}");
    }
}

#[test]
fn a_value_in_the_variables_of_gitlab_makes_no_name() {
    let pipeline = "variables:\n  A_KEY: tr0ub4dor$CORRECTHORSE\njob:\n  script: echo $B_KEY\n";
    let tree = Tree::new(&[(".gitlab-ci.yml", pipeline)]);
    let outputs = every_output(&tree).concat();
    assert!(
        !outputs.contains("CORRECT") && outputs.contains("B_KEY"),
        "{outputs}"
    );
}
