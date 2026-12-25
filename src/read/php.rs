//! PHP, with the `env` function of Laravel.

use super::tokens::Tokens;
use super::{Facts, Need, is_loud_name};

pub(super) fn read(tokens: &Tokens<'_>, facts: &mut Facts) {
    for index in 0..tokens.len() {
        let Some(word) = tokens.word(index) else {
            continue;
        };
        let is_member = index > 1 && tokens.is_operator(index - 2, "->")
            || index > 0 && tokens.text(index - 1) == "function";
        let is_call = tokens.text(index + 1) == "(";
        match word {
            "$_ENV" | "$_SERVER" if tokens.text(index + 1) == "[" => {
                superglobal(tokens, index, facts);
            }
            "getenv" if is_call && !is_member => call(tokens, index, facts),
            "env"
                if is_call && !is_member && !tokens.is_operator(index.saturating_sub(2), "::") =>
            {
                call(tokens, index, facts);
            }
            "get" | "getOrFail" | "getRequired"
                if is_call && index > 2 && tokens.are(index - 3, &["Env", ":", ":"]) =>
            {
                call(tokens, index, facts);
            }
            "putenv" if is_call => {
                let text = tokens
                    .literal(index + 2)
                    .or_else(|| tokens.mixed(index + 2));
                if let Some((name, _)) = text.and_then(|text| text.split_once('=')) {
                    tokens.add_set(facts, name, index);
                }
            }
            "env" if tokens.text(index + 1) == ":" && tokens.text(index - 1) == "(" => {
                // `#[Autowire(env: 'NAME')]` of Symfony.
                if let Some(name) = tokens.literal(index + 2) {
                    let name = name.rsplit(':').next().unwrap_or(name);
                    tokens.add_read(facts, name, index, Need::Plain);
                }
            }
            _ => {}
        }
    }
}

fn superglobal(tokens: &Tokens<'_>, index: usize, facts: &mut Facts) {
    let Some(close) = tokens.partner(index + 1) else {
        return;
    };
    let name = tokens.literal(index + 2);
    if tokens.text(index) == "$_SERVER" && name.is_none_or(|name| !is_loud_name(name)) {
        return;
    }
    let end = close + 1;
    if tokens.text(end) == "=" && !matches!(tokens.text(end + 1), "=" | ">") {
        if let Some(name) = name {
            tokens.add_set(facts, name, index);
        }
        return;
    }
    // The web server fills most of `$_SERVER`.
    let need = (tokens.text(index) == "$_SERVER").then_some(Need::Optional);
    tokens.add_key(facts, index + 2, (index, end), need);
}

fn call(tokens: &Tokens<'_>, index: usize, facts: &mut Facts) {
    let Some(close) = tokens.partner(index + 1) else {
        return;
    };
    if close == index + 2 {
        return;
    }
    let has_fallback = tokens.text(index) != "getenv" && tokens.arguments(index + 1).len() > 1;
    let need = if has_fallback {
        Some(Need::Optional)
    } else {
        matches!(tokens.text(index), "getOrFail" | "getRequired").then_some(Need::Strict)
    };
    let start = tokens.start_of_chain(index);
    tokens.add_key(facts, index + 2, (start, close + 1), need);
}
