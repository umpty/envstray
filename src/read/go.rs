//! Go, with struct tags and the usual libraries for flags and settings.

use super::tokens::Tokens;
use super::{Facts, Need, Set, is_loud_name, is_name};

pub(super) fn read(tokens: &Tokens<'_>, facts: &mut Facts) {
    for index in 0..tokens.len() {
        if let Some(text) = tokens.literal(index) {
            entry(tokens, index, text, facts);
            if text.contains("env") && text.contains(":\"") {
                tag(tokens, index, text, facts);
            }
            continue;
        }
        let Some(word) = tokens.word(index) else {
            continue;
        };
        let Some(close) = tokens.partner(index + 1) else {
            continue;
        };
        let key = index + 2;
        let start = tokens.start_of_chain(index);
        let package = tokens.text(start);
        match word {
            "Getenv" if start < index => tokens.add_key(facts, key, (start, close + 1), None),
            "LookupEnv" if start < index => {
                let need = lookup_need(tokens, close + 1);
                tokens.add_key(facts, key, (start, close + 1), Some(need));
            }
            "Setenv" => set(tokens, key, facts),
            // `fmt.Sprintf("%s=%s", name, value)`
            "Sprintf"
                if tokens
                    .literal(key)
                    .is_some_and(|text| text.starts_with("%s=")) =>
            {
                set(tokens, key + 2, facts);
            }
            "ExpandEnv" => {
                let text = tokens.literal(key).unwrap_or_default();
                for part in text.split('$').skip(1) {
                    let part = part.trim_start_matches('{');
                    let length = part.bytes().take_while(|b| crate::lexer::is_word(*b));
                    let name = &part[..length.count()];
                    tokens.add_read(facts, name, key, Need::Plain);
                }
            }
            "EnvVar" | "EnvVars" | "BindEnv" | "MustBindEnv" => {
                let skipped = usize::from(word.ends_with("BindEnv"));
                for (from, _) in tokens.arguments(index + 1).into_iter().skip(skipped) {
                    list(tokens, from, facts);
                }
            }
            "SetEnvPrefix" => {
                if let Some(prefix) = tokens.literal(key) {
                    facts
                        .prefixes
                        .push(format!("{}_", prefix.to_ascii_uppercase()));
                }
            }
            "Process" | "MustProcess" if package == "envconfig" => {
                if let Some(prefix) = tokens.literal(key).filter(|prefix| !prefix.is_empty()) {
                    facts
                        .prefixes
                        .push(format!("{}_", prefix.to_ascii_uppercase()));
                }
            }
            _ => {}
        }
    }
    for index in 0..tokens.len() {
        // `EnvVar: "A,B"` and `EnvVars: []string{"A", "B"}` of a flag.
        if matches!(tokens.text(index), "EnvVar" | "EnvVars") && tokens.text(index + 1) == ":" {
            if let Some(names) = tokens.literal(index + 2) {
                for name in names.split(',') {
                    tokens.add_read(facts, name.trim(), index, Need::Optional);
                }
            } else if let Some(open) = (index..index + 7).find(|at| tokens.text(*at) == "{") {
                for (from, _) in tokens.arguments(open) {
                    list(tokens, from, facts);
                }
            }
        }
    }
}

/// Notes that the variable named at `at` is given a value.
fn set(tokens: &Tokens<'_>, at: usize, facts: &mut Facts) {
    if let Some(name) = tokens.literal(at) {
        tokens.add_set(facts, name, at);
        return;
    }
    // The last word of `package.Name`.
    let last = (at..at + 6)
        .step_by(2)
        .take_while(|at| tokens.word(*at).is_some())
        .find(|at| tokens.text(at + 1) != ".");
    if let Some(name) = last.and_then(|at| tokens.word(at)) {
        facts.sets_by_constant.push(Set {
            name: name.to_owned(),
            line: tokens.line(at),
        });
    }
}

/// `"NAME=value"` and `Name + "=" + value` in the environment of a command.
fn entry(tokens: &Tokens<'_>, index: usize, text: &str, facts: &mut Facts) {
    let Some((name, _)) = text.split_once('=') else {
        return;
    };
    if is_loud_name(name) {
        tokens.add_set(facts, name, index);
    } else if name.is_empty() && index > 1 && tokens.text(index - 1) == "+" {
        set(tokens, index - 2, facts);
    }
}

fn list(tokens: &Tokens<'_>, at: usize, facts: &mut Facts) {
    if let Some(name) = tokens.literal(at) {
        tokens.add_read(facts, name, at, Need::Optional);
    }
}

/// `LookupEnv` tells whether the variable is there, and the program may stop
/// when it is not.
fn lookup_need(tokens: &Tokens<'_>, end: usize) -> Need {
    let at = if tokens.text(end) == ";" {
        end + 1
    } else {
        end
    };
    let at = if tokens.text(at) == "if" { at + 1 } else { at };
    if tokens.text(at) == "!" && tokens.stops_after(at) {
        Need::Required
    } else {
        Need::Optional
    }
}

/// Reads a struct tag such as `env:"NAME,required" envDefault:"1"`.
fn tag(tokens: &Tokens<'_>, index: usize, text: &str, facts: &mut Facts) {
    let value = |key: &str| {
        let mut from = 0;
        while let Some(found) = text[from..].find(key) {
            let start = from + found;
            let is_whole = start == 0 || text.as_bytes()[start - 1] == b' ';
            let rest = &text[start + key.len()..];
            if is_whole && let Some(rest) = rest.strip_prefix(":\"") {
                return rest.split('"').next();
            }
            from = start + key.len();
        }
        None
    };
    let Some(content) = value("env").or_else(|| value("envconfig")) else {
        return;
    };
    let mut parts = content.split(',').map(str::trim);
    let is_required = parts
        .clone()
        .skip(1)
        .any(|part| matches!(part, "required" | "notEmpty"))
        || value("required") == Some("true")
        || value("env-required") == Some("true");
    let need = if is_required {
        Need::Required
    } else {
        Need::Optional
    };
    let name = parts.next().unwrap_or_default();
    if is_name(name) {
        tokens.add_read(facts, name, index, need);
    }
}
