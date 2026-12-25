//! No value may appear in any output, whatever the files look like.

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
        format!("KEY=-----BEGIN X-----\n{body}-----END X-----\nLAST=1\n"),
        format!("KEY=\"-----BEGIN X-----\n{body}-----END X-----\"\nLAST=1\n"),
        format!("KEY=start\n{body}LAST=1\n"),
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
