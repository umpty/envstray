//! Rust, with the `env` attribute of clap.

use super::tokens::Tokens;
use super::{Facts, Need};

pub(super) fn read(tokens: &Tokens<'_>, facts: &mut Facts) {
    let imports_var = (0..tokens.len()).any(|at| {
        let words = || {
            (at + 1..at + 20)
                .map(|at| tokens.text(at))
                .take_while(|text| *text != ";")
        };
        tokens.text(at) == "use"
            && words().any(|word| matches!(word, "env" | "dotenvy" | "dotenv"))
            && words().any(|word| matches!(word, "var" | "var_os"))
    });
    for index in 0..tokens.len() {
        // A build script prints `cargo:rustc-env=NAME=value`.
        let text = tokens.literal(index).or_else(|| tokens.mixed(index));
        let set = text.and_then(|text| text.split_once("rustc-env="));
        if let Some((name, _)) = set.and_then(|(_, rest)| rest.split_once('=')) {
            tokens.add_set(facts, name, index);
        }
        if tokens.are(index, &["#", "["]) {
            test(tokens, index, facts);
        }
        let Some(word) = tokens.word(index) else {
            continue;
        };
        if matches!(word, "env" | "option_env") && tokens.are(index + 1, &["!", "("]) {
            let need = if word == "env" {
                Need::Strict
            } else {
                Need::Optional
            };
            tokens.add_key(facts, index + 3, (index, index + 5), Some(need));
            continue;
        }
        if word == "env" {
            attribute(tokens, index, facts);
        }
        let Some(close) = tokens.partner(index + 1) else {
            continue;
        };
        if tokens.text(index + 1) != "(" {
            continue;
        }
        let key = index + 2;
        let start = tokens.start_of_chain(index);
        let module = start + 3 <= index;
        let module = if module { tokens.text(index - 3) } else { "" };
        match word {
            "var" | "var_os"
                if matches!(module, "env" | "dotenvy" | "dotenv")
                    || module.is_empty() && start == index && imports_var =>
            {
                let need = need(tokens, start, close + 1);
                tokens.add_key(facts, key, (start, close + 1), Some(need));
            }
            "set_var" => tokens.add_set_at(facts, key),
            // `Command::env` has a second argument, the `env` of clap has not.
            "env" if index > 0 && tokens.text(index - 1) == "." && close == key + 1 => {
                if let Some(name) = tokens.literal(key) {
                    tokens.add_read(facts, name, index, Need::Optional);
                }
            }
            "prefixed" if module == "Env" => prefix(tokens, key, "", facts),
            "with_prefix" if module == "Environment" => prefix(tokens, key, "_", facts),
            _ => {}
        }
    }
}

/// Notes the lines of `#[cfg(test)] mod tests { ... }` and `#[test] fn ...`.
fn test(tokens: &Tokens<'_>, hash: usize, facts: &mut Facts) {
    const FAR: usize = 60;
    let Some(close) = tokens.partner(hash + 1) else {
        return;
    };
    let is_test = (hash..close).any(|at| matches!(tokens.text(at), "test" | "bench"))
        && !(hash..close).any(|at| tokens.text(at) == "not");
    let open = (close..close + FAR).find(|at| matches!(tokens.text(*at), "{" | ";"));
    let end = open.and_then(|open| tokens.partner(open));
    if let Some(end) = end.filter(|_| is_test) {
        facts.tests.push((tokens.line(hash), tokens.line(end)));
    }
}

fn prefix(tokens: &Tokens<'_>, key: usize, end: &str, facts: &mut Facts) {
    if let Some(name) = tokens.literal(key) {
        facts
            .prefixes
            .push(format!("{}{end}", name.to_ascii_uppercase()));
    }
}

/// Follows the methods called on the result up to what a missing variable means.
fn need(tokens: &Tokens<'_>, start: usize, end: usize) -> Need {
    let mut at = end;
    loop {
        if tokens.text(at) == "?" {
            return if tokens.is_in_optional_function(start) {
                Need::Optional
            } else {
                Need::Strict
            };
        }
        if tokens.text(at) != "." {
            break;
        }
        let method = tokens.text(at + 1);
        match method {
            "unwrap" | "expect" => return Need::Strict,
            "map" | "map_err" | "context" | "with_context" | "wrap_err" | "and_then" => {}
            "unwrap_or_else" => {
                let is_stop = tokens
                    .partner(at + 2)
                    .is_some_and(|close| stops(tokens, at + 3, close));
                return if is_stop {
                    Need::Strict
                } else {
                    Need::Optional
                };
            }
            _ => return Need::Optional,
        }
        let Some(close) = tokens.partner(at + 2) else {
            break;
        };
        at = close + 1;
    }
    // `let Ok(key) = env::var("KEY") else { panic!() };`
    let close = tokens.partner(at + 1);
    if tokens.are(at, &["else", "{"]) && close.is_some_and(|close| stops(tokens, at + 2, close)) {
        return Need::Strict;
    }
    match tokens.need(start, at) {
        Need::Required => Need::Required,
        _ => Need::Optional,
    }
}

/// Whether the code between two places stops the program, whatever happens.
fn stops(tokens: &Tokens<'_>, from: usize, to: usize) -> bool {
    /// More than an error message needs.
    const FAR: usize = 80;
    let mut decides = (from..to).filter(|at| matches!(tokens.text(*at), "if" | "match" | "return"));
    let is_stop = |at: usize| {
        matches!(tokens.text(at), "panic" | "unreachable") && tokens.text(at + 1) == "!"
            || tokens.text(at) == "exit"
                && tokens.text(at + 1) == "("
                && at > 2
                && tokens.text(at - 3) == "process"
    };
    to - from < FAR && decides.next().is_none() && (from..to).any(is_stop)
}

/// What the caller of a function that reads a variable does with the result. The
/// function may return the value itself, which then counts as needed.
pub(super) fn need_of_call(tokens: &Tokens<'_>, start: usize, end: usize) -> Need {
    let is_result = matches!(tokens.text(end), "." | "?")
        || (start.saturating_sub(12)..start)
            .rev()
            .take_while(|at| !matches!(tokens.text(*at), ";" | "{" | "}"))
            .any(|at| matches!(tokens.text(at), "Ok" | "Some" | "Err" | "match"));
    if is_result {
        need(tokens, start, end)
    } else {
        tokens.need(start, end)
    }
}

/// `#[arg(env = "NAME")]` and `#[arg(env)]` before a field.
fn attribute(tokens: &Tokens<'_>, index: usize, facts: &mut Facts) {
    const FAR: usize = 80;
    let begin = index.saturating_sub(FAR);
    let Some(hash) = (begin..index)
        .rev()
        .find(|at| tokens.are(*at, &["#", "["]))
        .filter(|hash| {
            matches!(tokens.text(hash + 2), "arg" | "clap" | "structopt")
                && tokens.partner(hash + 1).is_some_and(|close| close > index)
        })
    else {
        return;
    };
    let Some(close) = tokens.partner(hash + 1) else {
        return;
    };
    // Over further attributes to `pub name: Type`.
    let mut field = close + 1;
    while tokens.are(field, &["#", "["]) {
        let Some(close) = tokens.partner(field + 1) else {
            return;
        };
        field = close + 1;
    }
    if tokens.text(field) == "pub" {
        field += 1;
        if tokens.text(field) == "("
            && let Some(close) = tokens.partner(field)
        {
            field = close + 1;
        }
    }
    let has_default = (hash..close).any(|at| {
        matches!(
            tokens.text(at),
            "default_value" | "default_value_t" | "default_missing_value"
        )
    });
    let is_optional = matches!(tokens.text(field + 2), "Option" | "bool" | "Vec");
    let need = if has_default || is_optional {
        Need::Optional
    } else {
        Need::Plain
    };
    if tokens.text(index + 1) == "=" {
        if tokens.literal(index + 2).is_some() {
            tokens.add_key(facts, index + 2, (index, index + 3), Some(need));
        }
    } else if matches!(tokens.text(index + 1), "," | ")") {
        let name = tokens.text(field).to_ascii_uppercase();
        tokens.add_read(facts, &name, index, need);
    }
}
