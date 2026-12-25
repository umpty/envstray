//! Python, with the libraries that read settings.

use std::collections::HashMap;

use super::tokens::Tokens;
use super::{Class, Facts, Field, Need, Read, is_loud_name, is_name};

pub(super) fn read(tokens: &Tokens<'_>, facts: &mut Facts) {
    let names = Names::find(tokens);
    for index in 0..tokens.len() {
        let Some(word) = tokens.word(index) else {
            continue;
        };
        match word {
            "class" => class(tokens, index, &names.imports, facts),
            "envvar" if tokens.text(index + 1) == "=" => flag(tokens, index + 2, facts),
            "env" | "config" => settings(tokens, index, names.has_library, facts),
            _ => {}
        }
        if word.starts_with(|first: char| first.is_ascii_uppercase()) {
            made(tokens, index, facts);
        }
        let is_member = index > 1 && tokens.text(index - 1) == ".";
        if is_member && !names.modules.contains(&tokens.text(index - 2)) {
            continue;
        }
        let start = if is_member { index - 2 } else { index };
        if (is_member && matches!(word, "getenv" | "getenvb"))
            || (!is_member && names.functions.contains(&word))
        {
            function(tokens, start, index + 1, facts);
        } else if (is_member && matches!(word, "environ" | "environb"))
            || (!is_member && names.environments.contains(&word))
        {
            environment(tokens, start, index + 1, facts);
        }
    }
}

/// What this file calls the `os` module and what is in it.
struct Names<'a> {
    modules: Vec<&'a str>,
    functions: Vec<&'a str>,
    environments: Vec<&'a str>,
    /// What an imported name stands for, with its module.
    imports: HashMap<&'a str, String>,
    /// Whether `env("NAME")` comes from a library that fails without the
    /// variable.
    has_library: bool,
}

impl<'a> Names<'a> {
    fn find(tokens: &Tokens<'a>) -> Self {
        let mut names = Self {
            modules: vec!["os"],
            functions: Vec::new(),
            environments: Vec::new(),
            imports: HashMap::new(),
            has_library: false,
        };
        for index in 0..tokens.len() {
            if tokens.is_line_start(index) {
                names.look_at_import(tokens, index);
            }
            names.has_library |=
                matches!(
                    tokens.text(index),
                    "environ" | "environs" | "decouple" | "starlette"
                ) && matches!(tokens.text(index.wrapping_sub(1)), "import" | "from");
            if tokens.are(index, &["import", "os", "as"]) {
                names.modules.extend(tokens.word(index + 3));
            } else if tokens.are(index, &["from", "os", "import"]) {
                names.import(tokens, index + 3);
            } else if tokens.are(index, &["=", "os", ".", "environ"])
                || tokens.are(index, &["=", "dict", "(", "os", ".", "environ"])
            {
                // `env = os.environ`, also with `.copy()`.
                let end = index + 4;
                let is_whole =
                    !matches!(tokens.text(end), "." | "[") || tokens.are(end, &[".", "copy"]);
                if is_whole && index > 0 && (index < 2 || tokens.text(index - 2) != ".") {
                    names.environments.extend(tokens.word(index - 1));
                }
            }
        }
        names
    }

    /// `import a.b as c` and `from .a import b as c, d`
    fn look_at_import(&mut self, tokens: &Tokens<'a>, index: usize) {
        let first = tokens.text(index);
        if !matches!(first, "import" | "from") {
            return;
        }
        let mut at = index + 1;
        let mut module = String::new();
        while tokens.text(at) == "."
            || tokens
                .word(at)
                .is_some_and(|word| !matches!(word, "import" | "as"))
        {
            module.push_str(tokens.text(at));
            at += 1;
        }
        let module = module.trim_start_matches('.');
        if first == "import" {
            if tokens.text(at) == "as" {
                self.imports
                    .extend(tokens.word(at + 1).map(|name| (name, module.to_owned())));
            }
            return;
        }
        at += 1;
        let end = tokens.partner(at);
        at += usize::from(end.is_some());
        while let Some(name) = tokens.word(at) {
            let is_renamed = tokens.text(at + 1) == "as";
            let given = if is_renamed {
                tokens.text(at + 2)
            } else {
                name
            };
            self.imports.insert(given, format!("{module}.{name}"));
            at += if is_renamed { 3 } else { 1 };
            if tokens.text(at) != "," {
                return;
            }
            at += 1;
        }
    }

    fn import(&mut self, tokens: &Tokens<'a>, from: usize) {
        let mut at = from;
        while tokens.word(at).is_some() || matches!(tokens.text(at), "(" | ",") {
            if at > from && tokens.is_line_start(at) && tokens.column(at) == 0 {
                return;
            }
            let list = match tokens.text(at) {
                "getenv" => Some(&mut self.functions),
                "environ" => Some(&mut self.environments),
                _ => None,
            };
            if let Some(list) = list {
                let is_renamed = tokens.text(at + 1) == "as";
                list.extend(tokens.word(if is_renamed { at + 2 } else { at }));
            }
            at += 1;
        }
    }
}

/// `getenv("NAME", default)`
fn function(tokens: &Tokens<'_>, start: usize, open: usize, facts: &mut Facts) {
    if tokens.text(open) != "(" {
        return;
    }
    let Some(close) = tokens.partner(open) else {
        return;
    };
    let key = if tokens.are(open + 1, &["key", "="]) {
        open + 3
    } else {
        open + 1
    };
    let need = (tokens.arguments(open).len() > 1).then_some(Need::Optional);
    tokens.add_key(facts, key, (start, close + 1), need);
}

fn environment(tokens: &Tokens<'_>, start: usize, end: usize, facts: &mut Facts) {
    if tokens.text(end) == "[" {
        let Some(close) = tokens.partner(end) else {
            return;
        };
        if start > 0 && tokens.text(start - 1) == "del" {
            return;
        }
        let is_equal = tokens.text(close + 1) == "=" && tokens.text(close + 2) != "=";
        if is_equal {
            tokens.add_set_at(facts, end + 1);
            return;
        }
        let need = Some(Need::Strict);
        tokens.add_key(facts, end + 1, (start, close + 1), need);
        return;
    }
    if tokens.text(end) != "." {
        let Some(key) = start.checked_sub(2) else {
            return;
        };
        if tokens.text(start - 1) == "in" {
            match tokens.literal(key) {
                Some(name) => tokens.add_read(facts, name, start, Need::Optional),
                None => tokens.add_tested_parameter(facts, key),
            }
        }
        return;
    }
    match tokens.text(end + 1) {
        "get" | "pop" => function(tokens, start, end + 2, facts),
        "setdefault" => {
            tokens.add_set_at(facts, end + 3);
            if let Some(name) = tokens.literal(end + 3) {
                tokens.add_read(facts, name, start, Need::Optional);
            }
        }
        "update" => {
            for (from, _) in tokens.arguments(end + 2) {
                if tokens.text(from) == "{" {
                    for (key, _) in tokens.arguments(from) {
                        if let Some(name) = tokens.literal(key) {
                            tokens.add_set(facts, name, key);
                        }
                    }
                } else if tokens.text(from + 1) == "=" {
                    tokens.add_set(facts, tokens.text(from), from);
                }
            }
        }
        _ => {}
    }
}

/// `envvar="NAME"` and `envvar=["A", "B"]` of click and typer.
fn flag(tokens: &Tokens<'_>, value: usize, facts: &mut Facts) {
    let names = if matches!(tokens.text(value), "[" | "(") {
        tokens.arguments(value)
    } else {
        vec![(value, value + 1)]
    };
    for (from, _) in names {
        if let Some(name) = tokens.literal(from) {
            tokens.add_read(facts, name, from, Need::Optional);
        }
    }
}

/// `env("NAME")`, `env.bool("NAME", default=False)` and `config("NAME")` of
/// django-environ, environs, python-decouple and Starlette, and the defaults in
/// `env = environ.Env(NAME=(bool, False))`.
fn settings(tokens: &Tokens<'_>, index: usize, has_library: bool, facts: &mut Facts) {
    if index > 1 && tokens.text(index - 1) == "." && tokens.text(index - 2) != "self" {
        return;
    }
    if tokens.text(index + 1) == "=" {
        let open = (index + 2..index + 6).find(|at| tokens.text(*at) == "(");
        if let Some(open) = open.filter(|open| tokens.text(open - 1).ends_with("Env")) {
            for (from, _) in tokens.arguments(open) {
                // `Env(**DEFAULTS)` has defaults from elsewhere.
                facts.has_other_defaults |= tokens.are(from, &["*", "*"]);
                let name = tokens.text(from);
                if tokens.text(from + 1) == "=" && is_loud_name(name) {
                    tokens.add_read(facts, name, from, Need::Optional);
                }
            }
        }
        return;
    }
    let open = if tokens.text(index) == "env" && tokens.text(index + 1) == "." {
        index + 3
    } else {
        index + 1
    };
    // `env.get("NAME")` is a method of a dictionary, and of no library.
    if tokens.text(open) != "(" || tokens.text(open - 1) == "get" {
        return;
    }
    let (Some(name), Some(close)) = (tokens.literal(open + 1), tokens.partner(open)) else {
        return;
    };
    if !is_loud_name(name) {
        return;
    }
    let arguments = tokens.arguments(open);
    let has_default = arguments.iter().skip(1).any(|(from, to)| {
        let is_named = tokens.text(from + 1) == "=" && to > from;
        !is_named || tokens.text(*from) == "default"
    });
    let need = if has_default {
        Need::Optional
    } else if has_library && !facts.has_other_defaults {
        facts.inferred.insert(name.to_owned());
        Need::Strict
    } else {
        tokens.need(index, close + 1)
    };
    tokens.add_read(facts, name, open, need);
}

/// `Settings(key=1)` and `Settings(**values)`, which may be a class for settings.
fn made(tokens: &Tokens<'_>, index: usize, facts: &mut Facts) {
    let is_defined_here = index > 0 && tokens.text(index - 1) == "class";
    if tokens.text(index + 1) != "(" || is_defined_here {
        return;
    }
    for (from, _) in tokens.arguments(index + 1) {
        let field = if tokens.are(from, &["*", "*"]) {
            "*"
        } else if tokens.text(from + 1) == "=" {
            tokens.text(from)
        } else {
            continue;
        };
        let class = tokens.text(index).to_owned();
        facts.given.push((class, field.to_owned()));
    }
}

/// The fields of a class, which pydantic reads from variables when the class
/// turns out to descend from `BaseSettings`.
fn class(tokens: &Tokens<'_>, index: usize, imports: &HashMap<&str, String>, facts: &mut Facts) {
    let Some(name) = tokens.word(index + 1) else {
        return;
    };
    let open = index + 2;
    let close = match tokens.text(open) {
        "(" => tokens.partner(open),
        ":" => Some(index + 1),
        _ => None,
    };
    let Some(close) = close else {
        return;
    };
    let bases = if close > open {
        tokens.arguments(open)
    } else {
        Vec::new()
    };
    let bases = bases
        .into_iter()
        .filter(|(from, _)| tokens.word(*from).is_some())
        .map(|(from, to)| {
            let first = tokens.text(from);
            let rest: String = (from + 1..to)
                .map(|at| tokens.text(at))
                .take_while(|text| *text != "[")
                .collect();
            let first = imports.get(first).map_or(first, String::as_str);
            format!("{first}{rest}")
        })
        .collect();
    let mut found = Class {
        name: name.to_owned(),
        bases,
        prefix: None,
        fields: Vec::new(),
    };
    let outer = tokens.column(index);
    let Some(inner) = (close + 1..tokens.len())
        .take(3)
        .find(|at| tokens.is_line_start(*at))
        .map(|at| tokens.column(at))
        .filter(|inner| *inner > outer)
    else {
        return;
    };
    let mut at = close + 2;
    while at < tokens.len() && !(tokens.is_line_start(at) && tokens.column(at) <= outer) {
        if tokens.text(at) == "env_prefix" && tokens.text(at + 1) == "=" {
            found.prefix = tokens.literal(at + 2).map(str::to_owned);
        }
        let is_field =
            tokens.is_line_start(at) && tokens.column(at) == inner && tokens.text(at + 1) == ":";
        if is_field && let Some(field) = tokens.word(at) {
            fields(tokens, at, field, &mut found);
        }
        at = tokens
            .partner(at)
            .filter(|end| *end > at && !is_field)
            .map_or(at + 1, |end| {
                // The prefix may be inside `SettingsConfigDict(...)`.
                if tokens.text(at) == "(" {
                    at + 1
                } else {
                    end + 1
                }
            });
    }
    facts.classes.push(found);
}

fn fields(tokens: &Tokens<'_>, at: usize, field: &str, class: &mut Class) {
    let mut end = at + 2;
    while end < tokens.len() && !(tokens.is_line_start(end)) {
        end = tokens
            .partner(end)
            .filter(|close| *close > end)
            .unwrap_or(end)
            + 1;
    }
    let equal = (at..end).find(|at| tokens.text(*at) == "=");
    let is_field_call = equal.is_some_and(|equal| tokens.are(equal + 1, &["Field", "("]));
    let mut has_default = equal.is_some() || (at..end).any(|at| tokens.text(at) == "Optional");
    let mut names = Vec::new();
    if let (true, Some(equal)) = (is_field_call, equal) {
        has_default = false;
        for (count, (from, to)) in tokens.arguments(equal + 2).into_iter().enumerate() {
            let key = tokens.text(from);
            let is_named = tokens.text(from + 1) == "=";
            has_default |= matches!(key, "default" | "default_factory") && is_named
                || count == 0 && !is_named && key != ".";
            if is_named && matches!(key, "alias" | "validation_alias" | "env") {
                names.extend((from..to).filter_map(|at| tokens.literal(at)));
            }
        }
    }
    let need = if has_default || names.len() > 1 {
        Need::Optional
    } else {
        Need::Strict
    };
    let line = tokens.line(at);
    let is_alias = !names.is_empty();
    let names = if is_alias { names } else { vec![field] };
    for name in names.into_iter().filter(|name| is_name(name)) {
        let read = Read {
            name: name.to_owned(),
            need,
            line,
        };
        class.fields.push(Field { read, is_alias });
    }
}
