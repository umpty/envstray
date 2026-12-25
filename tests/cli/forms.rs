//! Runs every example of `docs/forms.md`.

use crate::common::Tree;

const PAGE: &str = include_str!("../../docs/forms.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expected {
    Needed,
    Fallback,
    Defined,
}

/// The examples in the page: the language, what is expected, and the code.
fn examples() -> Vec<(&'static str, Expected, String)> {
    let mut found = Vec::new();
    let mut expected = None;
    let mut block: Option<(&str, Vec<&str>)> = None;
    for line in PAGE.lines() {
        match &mut block {
            None => match line {
                "Needed:" => expected = Some(Expected::Needed),
                "With a fallback:" => expected = Some(Expected::Fallback),
                "Set by the code:" | "Set by the script:" | "Defined:" => {
                    expected = Some(Expected::Defined);
                }
                _ => {
                    if let Some(language) = line.strip_prefix("```") {
                        block = Some((language, Vec::new()));
                    }
                }
            },
            Some((language, lines)) if line == "```" => {
                let expected = expected.take().unwrap();
                let code = lines.join("\n");
                found.extend(
                    code.split("\n\n")
                        .map(|example| (*language, expected, format!("{example}\n"))),
                );
                block = None;
            }
            Some((_, lines)) => lines.push(line),
        }
    }
    found
}

#[test]
fn every_documented_form_is_recognized() {
    let examples = examples();
    assert!(examples.len() > 150, "{}", examples.len());
    let mut wrong = Vec::new();
    for (language, expected, code) in &examples {
        let path = match *language {
            "yaml" => "compose.yaml".to_owned(),
            "yml" => ".github/workflows/ci.yml".to_owned(),
            other => format!("main.{other}"),
        };
        let name = if code.contains("APP_") {
            "APP_KEY"
        } else {
            "KEY"
        };
        let tree = Tree::new(&[(&path, code)]);
        let listed = tree.run(&["list", "--json", "--name", name]).json();
        let count = |key: &str| {
            let variable = listed.first();
            variable.map_or(0, |variable| variable[key].as_array().unwrap().len())
        };
        let undefined = format!("undefined {name}");
        let is_needed = tree.findings(&["--verbose"]).contains(&undefined);
        let is_right = match expected {
            Expected::Needed => is_needed && count("definitions") == 0,
            Expected::Fallback => count("uses") > 0 && count("definitions") == 0 && !is_needed,
            Expected::Defined => count("definitions") > 0 && !is_needed,
        };
        if !is_right {
            wrong.push(format!("{expected:?} {listed:?}\n{code}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
