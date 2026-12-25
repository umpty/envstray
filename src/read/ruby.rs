//! Ruby.

use super::tokens::Tokens;
use super::{Facts, Need};

/// Methods that say something about whether a value is there.
const TESTS: [&str; 7] = [
    "present", "blank", "presence", "nil", "empty", "try", "to_s",
];

pub(super) fn read(tokens: &Tokens<'_>, facts: &mut Facts) {
    for index in 0..tokens.len() {
        let is_member = index > 0 && tokens.text(index - 1) == ".";
        if tokens.text(index) != "ENV" || is_member {
            continue;
        }
        if tokens.text(index + 1) == "[" {
            if let Some(close) = tokens.partner(index + 1) {
                element(tokens, index, close + 1, facts);
            }
        } else if tokens.text(index + 1) == "."
            && let Some(method) = tokens.word(index + 2)
        {
            call(tokens, index, method, facts);
        }
    }
}

fn element(tokens: &Tokens<'_>, index: usize, end: usize, facts: &mut Facts) {
    let key = index + 2;
    let is_equal = tokens.text(end) == "=" && !matches!(tokens.text(end + 1), "=" | "~" | ">");
    let is_default = tokens.is_operator(end, "||=");
    if let (true, Some(name)) = (is_equal || is_default, tokens.literal(key)) {
        tokens.add_set(facts, name, index);
        if is_default {
            tokens.add_read(facts, name, index, Need::Optional);
        }
        return;
    }
    let is_tested = tokens.text(end) == "." && TESTS.contains(&tokens.text(end + 1));
    let need = is_tested.then(|| tokens.need_of_asked(index, end));
    tokens.add_key(facts, key, (index, end), need);
}

fn call(tokens: &Tokens<'_>, index: usize, method: &str, facts: &mut Facts) {
    let mut open = index + 3;
    if tokens.text(open) == "?" {
        open += 1;
    }
    let (first, end) = if tokens.text(open) == "(" {
        let Some(close) = tokens.partner(open) else {
            return;
        };
        (open + 1, close + 1)
    } else {
        (open, open + 1)
    };
    match method {
        "fetch" => {
            let has_fallback =
                tokens.text(first + 1) == "," || matches!(tokens.text(end), "{" | "do");
            let need = if has_fallback {
                Need::Optional
            } else {
                Need::Strict
            };
            tokens.add_key(facts, first, (index, end), Some(need));
        }
        "key" | "has_key" | "include" | "member" => {
            tokens.add_key(facts, first, (index, end), Some(Need::Optional));
        }
        "values_at" | "slice" | "fetch_values" | "dig" => {
            for at in first..end {
                if let Some(name) = tokens.literal(at) {
                    tokens.add_read(facts, name, at, Need::Optional);
                }
            }
        }
        _ => {}
    }
}
