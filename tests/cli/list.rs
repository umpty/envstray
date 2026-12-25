use crate::common::Tree;

fn project() -> Tree {
    Tree::new(&[
        ("a.rb", "ENV['API_TOKEN'] || 1\nENV['API_HOST']\n"),
        ("setup.sh", "export API_HOST=1\n"),
        (".env.example", "API_TOKEN=\n# API_LEVEL=1\n"),
    ])
}

#[test]
fn shows_every_place() {
    let run = project().run(&["list"]);
    insta::assert_snapshot!(run.stdout);
    assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""));
}

#[test]
fn json_and_names() {
    let run = project().run(&["list", "--json", "--name", "*_TOKEN"]);
    let expected = r#"{"name":"API_TOKEN","optional":true,"uses":[{"path":"a.rb","line":1}],"definitions":[{"path":".env.example","line":1}]}"#;
    assert_eq!(run.stdout, format!("{expected}\n"));
    assert_eq!(project().run(&["list", "--name", "NOTHING"]).stdout, "");
}
