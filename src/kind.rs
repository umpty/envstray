//! What a file is, by its name and its first line.

use crate::lexer::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `NAME=value` lines that a program loads.
    Env,
    /// The same, made to be copied and filled in.
    Example,
    Code(Language),
    /// Text with code between marks: ERB and Blade.
    Template(Language),
    Html,
    Shell,
    Compose,
    Workflow,
    GitLab,
    /// Searched for names, but not understood.
    Other,
    /// Prose, lock files and the like, which say nothing about use.
    Ignored,
}

/// Directories with code of others, or made from code.
pub(crate) const SKIPPED_DIRECTORIES: [&str; 14] = [
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "bower_components",
    "vendor",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".nuxt",
    ".svelte-kit",
    "third_party",
    ".yarn",
];

const PROSE: [&str; 22] = [
    "md", "mdx", "markdown", "rst", "adoc", "txt", "po", "pot", "csv", "tsv", "svg", "lock", "sum",
    "map", "snap", "patch", "diff", "log", "sql", "ipynb", "css", "scss",
];

/// What comes after the last dot of a name.
pub(crate) fn extension(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, extension)| extension)
}

/// Tells what the file at `path` is. The path has `/` between its parts.
pub(crate) fn of(path: &str, first_line: &str) -> Kind {
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    if let Some(kind) = env_kind(&lower) {
        return kind;
    }
    let extension = extension(&lower);
    if PROSE.contains(&extension)
        || matches!(
            lower.as_str(),
            "package-lock.json" | "pnpm-lock.yaml" | "composer.lock" | "license" | "changelog"
        )
        || lower.contains(".min.")
        || lower == ".pnp.cjs"
    {
        return Kind::Ignored;
    }
    if matches!(extension, "yml" | "yaml") {
        return yaml_kind(path, &lower);
    }
    match extension {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "mts" | "cts" | "vue" | "svelte"
        | "astro" | "prisma" => Kind::Code(Language::JavaScript),
        "py" | "pyi" => Kind::Code(Language::Python),
        "go" => Kind::Code(Language::Go),
        "rs" => Kind::Code(Language::Rust),
        "php" if lower.ends_with(".blade.php") => Kind::Template(Language::Php),
        "php" | "phtml" | "inc" => Kind::Template(Language::Php),
        "rb" | "rake" | "gemspec" | "ru" | "jbuilder" => Kind::Code(Language::Ruby),
        "erb" => Kind::Template(Language::Ruby),
        "sh" | "bash" | "zsh" | "ksh" | "envrc" | "bats" => Kind::Shell,
        "html" | "htm" => Kind::Html,
        _ => match lower.as_str() {
            "rakefile" | "gemfile" | "capfile" | "vagrantfile" | "guardfile" | "fastfile" => {
                Kind::Code(Language::Ruby)
            }
            _ => by_first_line(first_line),
        },
    }
}

fn by_first_line(line: &str) -> Kind {
    let Some(program) = line.strip_prefix("#!") else {
        return Kind::Other;
    };
    let has = |name: &str| program.contains(name);
    if has("python") {
        Kind::Code(Language::Python)
    } else if has("ruby") {
        Kind::Code(Language::Ruby)
    } else if has("node") || has("bun") || has("deno") || has("tsx") {
        Kind::Code(Language::JavaScript)
    } else if has("php") {
        Kind::Template(Language::Php)
    } else if has("sh") {
        Kind::Shell
    } else {
        Kind::Other
    }
}

fn yaml_kind(path: &str, name: &str) -> Kind {
    let is_compose = name.starts_with("compose.")
        || name.starts_with("compose-")
        || name.contains("docker-compose");
    if is_compose {
        return Kind::Compose;
    }
    let is_workflow = [".github/", ".gitea/", ".forgejo/"].iter().any(|host| {
        path.split_once(host).is_some_and(|(before, rest)| {
            (before.is_empty() || before.ends_with('/')) && rest.starts_with("workflows/")
        })
    });
    if is_workflow || matches!(name, "action.yml" | "action.yaml") {
        return Kind::Workflow;
    }
    if name == ".gitlab-ci.yml" || path.contains(".gitlab/ci/") {
        return Kind::GitLab;
    }
    Kind::Other
}

/// Knows `.env`, `.env.local`, `production.env`, `env.example`, `.example.env`,
/// `.env_sample`, `.flaskenv` and `.dev.vars`.
fn env_kind(name: &str) -> Option<Kind> {
    let extension = extension(name);
    let is_env = name == ".env"
        || name.starts_with(".env.")
        || name.starts_with(".env-")
        || name.starts_with(".env_")
        || extension == "env"
        || name.starts_with("env.")
        || name.contains(".env.")
        || matches!(name, ".flaskenv" | "dotenv")
        || name.starts_with(".dev.vars");
    let is_example = is_example(name);
    let is_code = matches!(
        extension,
        "ts" | "js"
            | "mjs"
            | "cjs"
            | "mts"
            | "py"
            | "go"
            | "rb"
            | "php"
            | "rs"
            | "md"
            | "mdx"
            | "json"
            | "yml"
            | "yaml"
            | "sh"
            | "html"
            | "vue"
            | "tsx"
            | "toml"
            | "erb"
            | "j2"
            | "patch"
            | "vault"
            | "gpg"
            | "age"
            | "enc"
    );
    // `env.something` is an env file only when it says that it is an example.
    if !is_env || is_code || (name.starts_with("env.") && !is_example) {
        return None;
    }
    Some(if is_example { Kind::Example } else { Kind::Env })
}

/// Whether the name of a file says that it is an example.
pub(crate) fn is_example(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    [
        "example", "sample", "template", "dist", "tpl", "default", "schema",
    ]
    .iter()
    .any(|word| {
        name.split(['.', '-', '_'])
            // Programs load `.env.defaults` before `.env`.
            .any(|part| part.starts_with(word) && part != "defaults")
    })
}

/// Whether the file is not a part of the program itself: a test, or an example
/// of how to use it.
pub(crate) fn is_aside(path: &str) -> bool {
    let (directories, name) = path.rsplit_once('/').unwrap_or(("", path));
    let name = name.to_ascii_lowercase();
    let is_test_file = [
        ".test.", ".tests.", ".spec.", ".stories.", ".cy.", ".mock.", "_test.", "_tests.", "_spec.",
        "_bench.", "_benchmark.", ".bench.", ".fixture.", "test_util",
    ]
    .iter()
    .any(|part| name.contains(part))
        || name.starts_with("test_")
        || ["jest", "vitest", "playwright", "cypress", "nyc", "karma"]
            .iter()
            .any(|tool| {
                name.strip_prefix(tool)
                    .is_some_and(|rest| rest.starts_with(['.', '-']))
            })
        || matches!(
            name.as_str(),
            "conftest.py"
                | "phpunit.xml"
                | "phpunit.xml.dist"
                | "mock.ts"
                | "mock.js"
                | "tests.rs"
                | "bench.rs"
                | "tests.py"
        )
        // `database.yml.example` is copied and changed.
        || env_kind(&name).is_none()
            && matches!(extension(&name), "example" | "sample" | "dist" | "template");
    is_test_file
        || directories.split('/').any(|directory| {
            let directory = directory.to_ascii_lowercase();
            matches!(
                directory.as_str(),
                "test"
                    | "tests"
                    | "spec"
                    | "specs"
                    | "e2e"
                    | "testing"
                    | "testdata"
                    | "fixtures"
                    | "mocks"
                    | "cypress"
                    | "playwright"
                    | "samples"
                    | "benches"
                    | "benchmarks"
                    | "docs"
                    | "doc"
                    | "behat"
            ) || directory.starts_with("__")
                || directory.starts_with("example")
                || ["test-", "test_", "testutil"]
                    .iter()
                    .any(|word| directory.starts_with(word))
                || ["-test", "_test", "-testing"]
                    .iter()
                    .any(|word| directory.ends_with(word))
                || directory.ends_with("-tests")
                || directory.ends_with("_tests")
                || directory.ends_with("-e2e")
                || directory.starts_with("e2e-")
        })
}

/// Whether an env file in git shows people which variables there are. A `.env`
/// in git may be there by accident, and tests have values of their own.
pub(crate) fn is_for_everybody(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    of(path, "") == Kind::Env
        && name != ".env"
        && !name
            .split(['.', '-', '_'])
            .any(|part| matches!(part, "local" | "test" | "testing" | "ci" | "e2e"))
}

/// Whether the file provides variables to a deployed program.
pub(crate) fn is_deployment(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = extension(name);
    matches!(extension, "tf" | "tfvars" | "hcl" | "nomad" | "bicep")
        || name.starts_with("serverless.")
        || name.starts_with("wrangler.")
        || is_dockerfile(path)
}

pub(crate) fn is_dockerfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.to_ascii_lowercase().contains("dockerfile")
}

/// Whether a Compose file is one of a collection that the program offers, whose
/// variables somebody fills in later.
pub(crate) fn is_in_catalogue(path: &str) -> bool {
    path.split('/')
        .rev()
        .skip(1)
        .any(|directory| matches!(directory, "templates" | "template" | "blueprints"))
}

/// Whether the file has commands that set a variable for one program, such as
/// `"build": "NAME=1 vite build"`.
pub(crate) fn has_commands(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(name, "package.json" | "Makefile" | "justfile" | "Justfile")
}

/// Whether the file is a tool for working on the program. What it reads is given
/// on its command line or by a workflow.
pub(crate) fn is_script(path: &str) -> bool {
    let (directories, name) = path.rsplit_once('/').unwrap_or(("", path));
    extension(name) == "rake"
        || directories.split('/').any(|directory| {
            matches!(
                directory,
                "script" | "scripts" | "bin" | "tools" | "hack" | "ci" | "fastlane"
            ) || directory.starts_with('.')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_env_files_by_name() {
        for name in [
            ".env",
            ".env.local",
            "prod.env",
            ".flaskenv",
            ".dev.vars",
            "a/.env.test",
            ".env.defaults",
            "x/defaults.env",
        ] {
            assert_eq!(of(name, ""), Kind::Env, "{name}");
        }
        for name in [
            ".env.example",
            ".example.env",
            "env.sample",
            ".env_sample",
            ".env.local.example",
            "secrets.env.template",
            ".env.dist",
        ] {
            assert_eq!(of(name, ""), Kind::Example, "{name}");
        }
        for name in [
            "src/env.ts",
            "env.d.ts",
            "env.py",
            "env.go",
            ".env.vault",
            "environment",
        ] {
            assert!(!matches!(of(name, ""), Kind::Env | Kind::Example), "{name}");
        }
    }

    #[test]
    fn knows_the_other_files() {
        let sh = "#!/usr/bin/env bash";
        for (path, line, kind) in [
            ("a/docker-compose.dev.yml", "", Kind::Compose),
            ("compose.yaml", "", Kind::Compose),
            (".github/workflows/ci.yml", "", Kind::Workflow),
            ("actions/x/action.yml", "", Kind::Workflow),
            (".gitlab-ci.yml", "", Kind::GitLab),
            ("bin/start", sh, Kind::Shell),
            (
                "bin/rails",
                "#!/usr/bin/env ruby",
                Kind::Code(Language::Ruby),
            ),
            ("bin/x", "#!/usr/bin/python3", Kind::Code(Language::Python)),
            ("a.blade.php", "", Kind::Template(Language::Php)),
            ("README.md", "", Kind::Ignored),
            ("yarn.lock", "", Kind::Ignored),
            ("Dockerfile", "FROM x", Kind::Other),
        ] {
            assert_eq!(of(path, line), kind, "{path}");
        }
    }

    #[test]
    fn tells_tests_from_the_program() {
        for path in [
            "example_configs/a.env",
            "src/a.test.ts",
            "x/__tests__/a.js",
            "a_test.go",
            "tests/a.py",
            "test_a.py",
            "src/test-support/a.ts",
            "pkg/testutil/a.go",
        ] {
            assert!(is_aside(path), "{path}");
        }
        for path in ["src/a.ts", "contest/a.py", "latest.js"] {
            assert!(!is_aside(path), "{path}");
        }
    }
}
