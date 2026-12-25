//! What the languages have in common: brackets, functions, constants, and what
//! happens to a value that was read.

use std::collections::HashSet;

use super::{Call, Facts, Helper, Need, Read, Set, is_loud_name, is_name};
use crate::lexer::{Kind, Language, Token, is_word};
use crate::source::Source;

/// The tokens of a file, with the partner of each bracket.
pub(super) struct Tokens<'a> {
    pub(super) language: Language,
    source: &'a Source,
    list: &'a [Token<'a>],
    partners: Vec<usize>,
    /// The innermost bracket that is open at each token.
    around: Vec<usize>,
    /// The lines of a language in which the indentation has a meaning.
    lines: Vec<Line>,
    functions: Vec<Function<'a>>,
    /// The names of functions that never return, in JavaScript.
    stopping: HashSet<&'a str>,
}

/// A line that begins a statement.
struct Line {
    start: usize,
    column: usize,
    /// The line of the block that it is in.
    parent: usize,
}

struct Function<'a> {
    name: &'a str,
    /// Whether it says in its type that there may be no result.
    is_optional: bool,
    parameters: Vec<Parameter<'a>>,
    body: usize,
    end: usize,
}

#[derive(Default)]
struct Parameter<'a> {
    name: &'a str,
    /// Whether it has a default other than nothing.
    has_default: bool,
}

/// What stands where the name of a variable is expected.
enum Key<'a> {
    Name(&'a str),
    /// A constant or a parameter that holds the name.
    Word(&'a str),
    /// A name that begins like this, which may be nothing.
    Computed(&'a str),
    /// Something that no variable is called.
    Other,
}

const NONE: usize = usize::MAX;
/// How far to look for the `if` around a value, and into its body.
const NEAR: usize = 40;
const CLOSE_BY: usize = 14;
/// Methods that say whether there is a value.
const ASKS: [&str; 7] = [
    "present", "blank", "nil", "presence", "is_empty", "is_none", "is_some",
];
/// How many blocks around a read are looked at.
const DEPTH: usize = 40;
/// How far a local name is followed.
const FUNCTION: usize = 250;

impl<'a> Tokens<'a> {
    pub(super) fn new(language: Language, source: &'a Source, list: &'a [Token<'a>]) -> Self {
        let mut tokens = Self {
            language,
            source,
            list,
            partners: partners(list),
            around: Vec::new(),
            lines: Vec::new(),
            functions: Vec::new(),
            stopping: HashSet::new(),
        };
        tokens.around = tokens.find_brackets_around();
        if tokens.has_word_operators() {
            tokens.lines = tokens.find_lines();
        }
        tokens.functions = tokens.find_functions();
        if language == Language::JavaScript {
            tokens.stopping = tokens.find_stopping();
        }
        tokens
    }

    pub(super) fn len(&self) -> usize {
        self.list.len()
    }

    pub(super) fn line(&self, index: usize) -> u32 {
        self.list
            .get(index)
            .map_or(0, |token| self.source.line(token.start))
    }

    /// The word or sign at `index`, or nothing for a string.
    pub(super) fn text(&self, index: usize) -> &'a str {
        match self.list.get(index) {
            Some(token) if matches!(token.kind, Kind::Word | Kind::Sign) => token.text,
            _ => "",
        }
    }

    pub(super) fn word(&self, index: usize) -> Option<&'a str> {
        let token = self.list.get(index)?;
        (token.kind == Kind::Word).then_some(token.text)
    }

    /// The content of the string at `index`, when it is the same on every run.
    pub(super) fn literal(&self, index: usize) -> Option<&'a str> {
        let token = self.list.get(index)?;
        (token.kind == Kind::Text).then_some(token.text)
    }

    /// The part of the string at `index` before the code in it.
    pub(super) fn mixed(&self, index: usize) -> Option<&'a str> {
        let token = self.list.get(index)?;
        (token.kind == Kind::Mixed).then_some(token.text)
    }

    /// Whether these words and signs follow each other from `index` on.
    pub(super) fn are(&self, index: usize, texts: &[&str]) -> bool {
        let mut at = index;
        texts.iter().all(|text| {
            let is_same = self.text(at) == *text;
            at += 1;
            is_same
        })
    }

    /// Whether the signs from `index` on form this operator.
    pub(super) fn is_operator(&self, index: usize, operator: &str) -> bool {
        let first = self.list.get(index).map_or(0, |token| token.start);
        operator.char_indices().enumerate().all(|(count, (at, _))| {
            self.list.get(index + count).is_some_and(|token| {
                token.kind == Kind::Sign
                    && token.start == first + at
                    && token.text == &operator[at..=at]
            })
        })
    }

    fn ends_operator(&self, end: usize, operator: &str) -> bool {
        end >= operator.len() && self.is_operator(end - operator.len(), operator)
    }

    /// The other end of the bracket at `index`.
    pub(super) fn partner(&self, index: usize) -> Option<usize> {
        self.partners
            .get(index)
            .copied()
            .filter(|partner| *partner != NONE)
    }

    pub(super) fn is_line_start(&self, index: usize) -> bool {
        index == 0 || self.line(index - 1) < self.line(index)
    }

    pub(super) fn column(&self, index: usize) -> usize {
        self.list
            .get(index)
            .map_or(0, |token| self.source.column(token.start))
    }

    /// Where each argument between the brackets at `open` begins and ends.
    pub(super) fn arguments(&self, open: usize) -> Vec<(usize, usize)> {
        let Some(close) = self.partner(open) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let (mut start, mut at) = (open + 1, open + 1);
        while at < close {
            if self.text(at) == "," {
                found.push((start, at));
                start = at + 1;
            }
            at = self.partner(at).filter(|end| *end > at).unwrap_or(at) + 1;
        }
        if start < close {
            found.push((start, close));
        }
        found
    }

    /// Goes back over `a.b::c` to where the expression before `index` begins.
    pub(super) fn start_of_chain(&self, index: usize) -> usize {
        let mut start = index;
        loop {
            let link = if self.ends_operator(start, "::")
                || self.ends_operator(start, "->")
                || self.ends_operator(start, "?.")
            {
                2
            } else if start > 0 && self.text(start - 1) == "." {
                1
            } else {
                return start;
            };
            let Some(before) = start.checked_sub(link + 1) else {
                return start;
            };
            if self.word(before).is_none() {
                return start;
            }
            start = before;
        }
    }

    pub(super) fn add_read(&self, facts: &mut Facts, name: &str, at: usize, need: Need) {
        let need = self.need_in_context(at, need);
        if is_loud_name(name) && name.ends_with('_') {
            facts.prefixes.push(name.to_owned());
        } else if is_name(name) {
            facts.reads.push(Read {
                name: name.to_owned(),
                need,
                line: self.line(at),
            });
        }
    }

    pub(super) fn add_set(&self, facts: &mut Facts, name: &str, at: usize) {
        if is_name(name) {
            facts.sets.push(Set {
                name: name.to_owned(),
                line: self.line(at),
                is_exported: false,
            });
        }
    }

    /// Notes that the variable is given a value whose name is at `at`, itself or
    /// in a constant.
    pub(super) fn add_set_at(&self, facts: &mut Facts, at: usize) {
        if let Some(name) = self.literal(at) {
            self.add_set(facts, name, at);
            return;
        }
        // The last word of `package.Name`.
        let last = (at..at + 6)
            .step_by(2)
            .take_while(|at| self.word(*at).is_some())
            .find(|at| self.text(at + 1) != ".");
        if let Some(name) = last.and_then(|at| self.word(at)) {
            facts.sets_by_constant.push(Set {
                name: name.to_owned(),
                line: self.line(at),
                is_exported: false,
            });
        }
    }

    /// Notes the read of the variable named at `key`, in an expression that runs
    /// from `start` up to `end`. `need` is asked when the name is known.
    pub(super) fn add_key(
        &self,
        facts: &mut Facts,
        key: usize,
        (start, end): (usize, usize),
        need: Option<Need>,
    ) {
        let need = need.unwrap_or_else(|| self.need(start, end));
        let need = self.need_in_context(start, need);
        match self.key(key) {
            Key::Name(name) => self.add_read(facts, name, key, need),
            Key::Word(word) => {
                if let Some((function, argument)) = self.parameter(key, word) {
                    facts.helpers.push(Helper {
                        function: function.name.to_owned(),
                        argument,
                        through: None,
                        has_fallback: has_fallback(function, argument),
                        passes_more: false,
                        need: function.need(argument, need),
                    });
                } else {
                    facts.by_constant.push(Read {
                        name: word.to_owned(),
                        need,
                        line: self.line(key),
                    });
                }
            }
            Key::Computed(beginning) => {
                facts.computed.push(self.line(key));
                if let Some(ending) = self.ending(key) {
                    facts.endings.push(ending.to_owned());
                }
                if is_name(beginning) {
                    facts.prefixes.push(beginning.to_owned());
                }
            }
            Key::Other => {}
        }
    }

    /// Notes that a function tests whether the variable named by its parameter at
    /// `at` is there.
    pub(super) fn add_tested_parameter(&self, facts: &mut Facts, at: usize) {
        let word = self.text(at);
        if let Some((function, argument)) = self.parameter(at, word) {
            facts.helpers.push(Helper {
                function: function.name.to_owned(),
                argument,
                through: None,
                has_fallback: has_fallback(function, argument),
                passes_more: false,
                need: Need::Optional,
            });
        }
    }

    /// The end of a name that is put together, as in `` `${prefix}_KEY` `` and
    /// `prefix + "_KEY"`.
    fn ending(&self, key: usize) -> Option<&'a str> {
        let ending = if self.mixed(key).is_some() {
            let after = self.list.get(self.partner(key + 1)?)?.end;
            let rest = self.source.text().get(after..)?;
            let length = rest.bytes().take_while(|byte| is_word(*byte)).count();
            &rest[..length]
        } else {
            (key + 1..key + 6).find_map(|at| {
                let is_added = matches!(self.text(at - 1), "+" | ".");
                self.literal(at).filter(|_| is_added)
            })?
        };
        (is_loud_name(ending) && ending.starts_with('_')).then_some(ending)
    }

    fn key(&self, index: usize) -> Key<'a> {
        let Some(token) = self.list.get(index) else {
            return Key::Other;
        };
        let is_joined = matches!(self.text(index + 1), "+" | "." | "%");
        match token.kind {
            Kind::Text if is_joined => Key::Computed(token.text),
            Kind::Text if is_name(token.text) => Key::Name(token.text),
            Kind::Mixed => Key::Computed(token.text),
            Kind::Word => {
                // The last word of `module.NAME`, `Type::NAME` or `self.name`.
                let mut at = index;
                loop {
                    let next = if self.is_operator(at + 1, "::") {
                        at + 3
                    } else if self.text(at + 1) == "." {
                        at + 2
                    } else {
                        break;
                    };
                    if self.word(next).is_none() {
                        break;
                    }
                    at = next;
                }
                if matches!(self.text(at + 1), "]" | ")" | ",") {
                    Key::Word(self.text(at))
                } else {
                    Key::Computed("")
                }
            }
            Kind::Sign if matches!(token.text, "&" | "*") => self.key(index + 1),
            _ => Key::Other,
        }
    }

    /// Whether the function around `index` returns nothing when it has nothing.
    pub(super) fn is_in_optional_function(&self, index: usize) -> bool {
        let after = self
            .functions
            .partition_point(|function| function.body <= index);
        let mut around = self.functions[..after].iter().rev().take(NEAR);
        around
            .find(|function| function.end > index)
            .is_some_and(|function| function.is_optional)
    }

    /// The function around `index` that has `word` as a parameter.
    fn parameter(&self, index: usize, word: &str) -> Option<(&Function<'a>, usize)> {
        let after = self
            .functions
            .partition_point(|function| function.body <= index);
        self.functions[..after]
            .iter()
            .rev()
            .take(NEAR)
            .filter(|function| function.end > index)
            .find_map(|function| {
                let position = function
                    .parameters
                    .iter()
                    .position(|parameter| parameter.name == word)?;
                Some((function, position))
            })
    }

    /// Whether the program can do without the value that is read between `start`
    /// and `end`.
    pub(super) fn need(&self, start: usize, end: usize) -> Need {
        let (need, start, end) = self.need_of_tested(start, end);
        need.or_else(|| self.need_of_assigned(start, end))
            .or_else(|| self.has_fallback_around(start).then_some(Need::Optional))
            .unwrap_or(Need::Plain)
    }

    /// Whether brackets around the value have a fallback after them, as in
    /// `(if small then 1 else ENV["SIZE"] end) || 5`.
    fn has_fallback_around(&self, start: usize) -> bool {
        let mut at = start;
        for _ in 0..DEPTH {
            let Some(open) = self.bracket_around(at).filter(|at| self.text(*at) == "(") else {
                return false;
            };
            let after = self.partner(open).map_or(open, |close| close + 1);
            let is_operator = ["||", "??"]
                .iter()
                .any(|sign| self.is_operator(after, sign));
            if is_operator || self.has_word_operators() && self.text(after) == "or" {
                return self.stop_instead(after).is_none();
            }
            at = open;
        }
        false
    }

    /// A read that fails only stops the program when the program gets there. One
    /// in a branch is no more than a plain use.
    fn need_in_context(&self, at: usize, need: Need) -> Need {
        let is_conditional = need == Need::Strict && self.is_alternative(at)
            || need > Need::Plain && (self.is_in_branch(at) || self.is_after_switch(at));
        if is_conditional { Need::Plain } else { need }
    }

    /// Whether other parts of the statement decide if the value at `at` is read.
    fn is_alternative(&self, at: usize) -> bool {
        let begin = self.statement_start(at);
        let mut before = at;
        // Behind a comma is another argument, which decides nothing.
        let mut is_beside = false;
        let is_before = loop {
            let Some(next) = before.checked_sub(1).filter(|next| *next >= begin) else {
                break false;
            };
            before = next;
            if let Some(open) = self.partner(next).filter(|open| *open < next) {
                before = open;
                continue;
            }
            match self.text(next) {
                "(" | "[" => is_beside = false,
                "{" | "}" | ";" => break false,
                "," => is_beside = true,
                _ if is_beside => {}
                "then" | "else" => break true,
                "or" | "and" if self.has_word_operators() => break true,
                "?" if !matches!(self.text(next + 1), "." | "(" | ")") => break true,
                _ => {
                    let decides = ["||", "??", "&&"]
                        .iter()
                        .any(|sign| self.is_operator(next, sign));
                    if decides {
                        break true;
                    }
                }
            }
        };
        is_before || self.has_word_operators() && self.has_condition_behind(at)
    }

    /// Whether `at` is the first part of `ENV.fetch("A") if b` or of
    /// `os.environ["A"] if b else c`, also through brackets.
    fn has_condition_behind(&self, at: usize) -> bool {
        let mut around = self.bracket_around(at);
        let mut next = at + 1;
        for _ in 0..2 * NEAR {
            // An argument that ends tells nothing about the call around it.
            let is_end = around.is_some() && self.text(next) == ",";
            if is_end || around.is_some_and(|open| self.partner(open) == Some(next)) {
                let Some(open) = around else {
                    return false;
                };
                next = self.partner(open).unwrap_or(self.len()) + 1;
                around = self.bracket_around(open);
                continue;
            }
            if next >= self.len() || around.is_none() && self.is_line_start(next) {
                return false;
            }
            if matches!(self.text(next), "if" | "unless") {
                return true;
            }
            next = self.partner(next).filter(|end| *end > next).unwrap_or(next) + 1;
        }
        false
    }

    /// Whether the function has left before the token at `index` in another mode,
    /// as after `if (mode !== "s3") return`.
    fn is_after_switch(&self, index: usize) -> bool {
        const FAR: usize = 400;
        /// How many blocks further out it looks, inside the same function.
        const OUTWARD: usize = 4;
        /// Whether a condition asks for a mode: it compares something with a text
        /// or looks at another variable.
        fn is_about_mode(tokens: &Tokens<'_>, from: usize, to: usize) -> bool {
            (from..to).any(|at| {
                let is_compared = ["==", "!="].iter().any(|sign| tokens.is_operator(at, sign))
                    && (at + 2..at + 4)
                        .any(|at| tokens.literal(at).is_some_and(|text| !text.is_empty()));
                let text = tokens.text(at);
                // `if (process.env.URL) return` needs no other variable then.
                is_compared
                    || matches!(text, "env" | "ENV" | "environ" | "getenv" | "Getenv")
                    || text.to_ascii_lowercase().contains("enabled")
            })
        }
        let returns = |from: usize, to: usize| {
            (from..to.min(from + NEAR)).any(|at| self.text(at) == "return")
        };
        if self.has_word_operators() {
            let is_left = |line: usize| {
                let end = |line: usize| {
                    self.lines
                        .get(line + 1)
                        .map_or(self.len(), |next| next.start)
                };
                let (start, stop) = (self.lines[line].start, end(line));
                let is_left = match self.text(start) {
                    "if" | "unless" => returns(stop, end(line + 1)),
                    "return" => (start..stop).any(|at| matches!(self.text(at), "if" | "unless")),
                    _ => false,
                };
                is_left && is_about_mode(self, start, stop)
            };
            let after = self.lines.partition_point(|line| line.start <= index);
            let mut own = after.checked_sub(1).unwrap_or(NONE);
            for _ in 0..OUTWARD {
                let Some(line) = self
                    .lines
                    .get(own)
                    .filter(|line| self.text(line.start) != "def")
                else {
                    return false;
                };
                let found = (own.saturating_sub(NEAR)..own)
                    .filter(|other| self.lines[*other].parent == line.parent)
                    .any(is_left);
                if found {
                    return true;
                }
                own = line.parent;
            }
            return false;
        }
        let mut at = index;
        for _ in 0..OUTWARD {
            let begin = self.bracket_around(at).unwrap_or_default();
            let last = at;
            while at > begin + 1 && at + FAR > last {
                at -= 1;
                let open = self.partner(at).filter(|open| *open < at);
                // The condition before `{ return }` or `return`.
                let condition = match (self.text(at), open) {
                    ("}", Some(open)) if returns(open, at) => open.checked_sub(1),
                    ("return", _) => at.checked_sub(1),
                    _ => None,
                };
                let start = condition.and_then(|end| self.partner(end));
                if let (Some(start), Some(end)) = (start, condition)
                    && start > 0
                    && self.text(start - 1) == "if"
                    && is_about_mode(self, start, end)
                {
                    return true;
                }
                at = open.unwrap_or(at);
            }
            if begin == 0 || self.begins_function(begin) {
                return false;
            }
            at = begin;
        }
        false
    }

    /// Whether the brace at `open` begins the body of a function with a name.
    fn begins_function(&self, open: usize) -> bool {
        let after = self
            .functions
            .partition_point(|function| function.body <= open);
        let mut around = self.functions[..after].iter().rev().take(NEAR);
        self.partner(open)
            .is_some_and(|end| around.any(|function| function.end == end))
    }

    /// Where the statement around `index` begins, or a place not too far before.
    fn statement_start(&self, index: usize) -> usize {
        let begin = index.saturating_sub(2 * NEAR);
        if self.has_word_operators() {
            let after = self.lines.partition_point(|line| line.start <= index);
            let line = after.checked_sub(1).map(|line| self.lines[line].start);
            return line.unwrap_or_default().max(begin);
        }
        (begin..index)
            .rev()
            .take_while(|at| !matches!(self.text(*at), ";" | "{" | "}"))
            .last()
            .unwrap_or(index)
    }

    /// Whether the statement at `index` is the body of an `if` without braces, as
    /// in `if (!key) key = process.env.KEY`.
    fn is_behind_condition(&self, index: usize) -> bool {
        let begin = self.statement_start(index);
        let mut at = index;
        while at > begin {
            at -= 1;
            let Some(open) = self.partner(at).filter(|open| *open < at) else {
                if matches!(self.text(at), "(" | "[") {
                    return false;
                }
                continue;
            };
            if open > 0 && self.text(at) == ")" && self.text(open - 1) == "if" {
                // Without semicolons only the line tells where the body ends.
                return self.line(at + 1) == self.line(index);
            }
            at = open;
        }
        false
    }

    /// Whether the token at `index` is in a block that does not always run.
    fn is_in_branch(&self, index: usize) -> bool {
        if !self.has_word_operators() && self.is_behind_condition(index) {
            return true;
        }
        let mut at = index;
        for _ in 0..DEPTH {
            let Some(open) = self.bracket_around(at) else {
                break;
            };
            let word = open.checked_sub(1).map_or("", |before| self.text(before));
            let is_branch = match self.text(open) {
                "{" => self.opens_branch(open),
                "(" => matches!(word, "unwrap_or_else" | "or_else" | "map_or_else"),
                _ => false,
            };
            if is_branch {
                return true;
            }
            at = open;
        }
        let after = self.lines.partition_point(|line| line.start <= index);
        let mut line = after
            .checked_sub(1)
            .map_or(NONE, |line| self.lines[line].parent);
        for _ in 0..DEPTH {
            let Some(Line { start, parent, .. }) = self.lines.get(line) else {
                return false;
            };
            let is_branch = (*start..*start + 4).any(|at| {
                let is_first = at == *start || self.text(at.saturating_sub(1)) == "=";
                is_first
                    && matches!(
                        self.text(at),
                        "if" | "elif"
                            | "elsif"
                            | "else"
                            | "unless"
                            | "case"
                            | "when"
                            | "try"
                            | "except"
                            | "rescue"
                            | "while"
                            | "match"
                    )
            });
            // `with suppress(KeyError):`
            let is_branch = is_branch
                || self.text(*start) == "with"
                    && (*start..*start + 6).any(|at| self.text(at) == "suppress");
            // `if __name__ == "__main__":` is where a program begins.
            if is_branch && self.text(start + 1) != "__name__" {
                return true;
            }
            line = *parent;
        }
        false
    }

    /// Whether the brace at `open` begins the body of an `if`, a `case` or the
    /// like, or the block after `ENV.fetch("NAME")`.
    fn opens_branch(&self, open: usize) -> bool {
        let mut at = open;
        while at > 0 && at + NEAR > open {
            at -= 1;
            match self.text(at) {
                ";" | "{" | "}" | "(" | "[" | "function" | "func" | "fn" | "class" | "return" => {
                    return false;
                }
                "=" if matches!(self.language, Language::JavaScript | Language::Php) => {
                    return false;
                }
                "if" | "else" | "switch" | "case" | "match" | "catch" | "try" | "unless"
                | "select" | "fetch" => return true,
                ")" | "]" => at = self.partner(at).unwrap_or(at),
                _ => {}
            }
        }
        false
    }

    fn bracket_around(&self, index: usize) -> Option<usize> {
        self.around.get(index).copied().filter(|open| *open != NONE)
    }

    fn find_brackets_around(&self) -> Vec<usize> {
        let mut open: Vec<usize> = Vec::new();
        (0..self.len())
            .map(|index| {
                let partner = self.partner(index);
                if partner.is_some_and(|partner| partner < index) {
                    while open.pop().is_some_and(|last| Some(last) != partner) {}
                }
                let around = open.last().copied().unwrap_or(NONE);
                if partner.is_some_and(|partner| partner > index) {
                    open.push(index);
                }
                around
            })
            .collect()
    }

    fn find_lines(&self) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        let mut open: Vec<usize> = Vec::new();
        for start in 0..self.len() {
            let is_continued = self
                .bracket_around(start)
                .is_some_and(|open| self.text(open) != "{" || self.language == Language::Python);
            if !self.is_line_start(start) || is_continued {
                continue;
            }
            let column = self.column(start);
            while open
                .last()
                .is_some_and(|last| lines[*last].column >= column)
            {
                open.pop();
            }
            let parent = open.last().copied().unwrap_or(NONE);
            open.push(lines.len());
            lines.push(Line {
                start,
                column,
                parent,
            });
        }
        lines
    }

    /// Looks at the test that the value is a part of, if any, and returns the
    /// value with the brackets and conversions around it.
    fn need_of_tested(&self, start: usize, end: usize) -> (Option<Need>, usize, usize) {
        let (mut start, mut end) = (start, end);
        let mut is_tested = self.is_tested(start, end);
        for _ in 0..8 {
            if self.text(end) == "as"
                && start > 0
                && self.text(start - 1) == "("
                && let Some(close) = self.partner(start - 1)
            {
                end = close;
            }
            // `limit(\n value,\n)`
            if self.text(end) == "," && self.text(end + 1) == ")" {
                end += 1;
            }
            if !is_tested && self.has_other_argument(start, end) {
                is_tested = true;
            }
            if is_tested || start == 0 || self.text(start - 1) != "(" || self.text(end) != ")" {
                break;
            }
            let word = start.checked_sub(2).and_then(|before| self.word(before));
            start -= 1;
            end += 1;
            is_tested = match word {
                Some(
                    "isset" | "empty" | "Boolean" | "bool" | "defined" | "strlen" | "len" | "if"
                    | "elif" | "elsif" | "elseif" | "unless" | "while" | "switch",
                ) => true,
                // `parseLimit(value)` and `is_true(value)` handle any value.
                Some(word) if handles_nothing(word) => true,
                Some(word) if !matches!(word, "return" | "echo" | "print" | "and" | "or") => {
                    start = self.start_of_chain(start - 1);
                    self.is_tested(start, end)
                }
                _ => self.is_tested(start, end),
            };
        }
        let need = is_tested.then(|| {
            self.guard(start, end)
                .or_else(|| {
                    self.stop_instead(end)
                        .filter(|_| !self.is_alternative(start))
                })
                .unwrap_or(Need::Optional)
        });
        (need, start, end)
    }

    /// Whether the value goes into a call together with a default, or into one
    /// whose result has one: `limit(value, DEFAULT)`, `parseInt(value, 10) || 1`.
    fn has_other_argument(&self, start: usize, end: usize) -> bool {
        let Some(open) = start.checked_sub(1).filter(|open| self.text(*open) == "(") else {
            return false;
        };
        // `list.include?(value)` works for any value.
        let mut function = open.wrapping_sub(1);
        if self.text(function) == "?" {
            function = function.wrapping_sub(1);
        }
        if matches!(
            self.text(function),
            "include" | "includes" | "contains" | "Contains" | "in_array" | "EqualFold"
        ) {
            return true;
        }
        if self.text(end) != "," {
            return false;
        }
        let close = self.partner(open).unwrap_or(end);
        let name = self.text(function).to_ascii_lowercase();
        // `default_when_empty(value, true)`
        if name.contains("default") || name.contains("fallback") {
            return true;
        }
        // `parsePort(value, 3000)`
        let converts = {
            let is_known = matches!(name.as_str(), "parseint" | "parsefloat" | "strconv");
            !is_known
                && [
                    "parse", "int", "num", "bool", "env", "value", "limit", "list",
                ]
                .iter()
                .any(|part| name.contains(part))
        };
        let is_plain = self.literal(end + 1).is_some()
            || self
                .word(end + 1)
                .is_some_and(|word| word.starts_with(|first: char| first.is_ascii_digit()));
        if converts && is_plain && matches!(self.text(end + 2), ")" | ",") {
            return true;
        }
        let has_default = (end..close.min(end + CLOSE_BY)).any(|at| {
            let text = self.text(at).to_ascii_lowercase();
            text.contains("default") || text.contains("fallback")
        });
        has_default
            || ["||", "??"]
                .iter()
                .any(|operator| self.is_operator(close + 1, operator))
    }

    fn has_word_operators(&self) -> bool {
        matches!(self.language, Language::Python | Language::Ruby)
    }

    fn is_word_operator(&self, index: usize) -> bool {
        match self.text(index) {
            "or" | "and" | "is" | "in" => true,
            // On a line of its own it begins a statement.
            "if" | "unless" | "then" | "not" => !self.is_line_start(index),
            _ => false,
        }
    }

    fn is_tested(&self, start: usize, end: usize) -> bool {
        // `cmp.Or(os.Getenv("A"), "b")`
        if start > 3 && self.are(start - 4, &["cmp", ".", "Or", "("]) && self.text(end) == "," {
            return true;
        }
        let after = ["??", "||", "&&", "==", "!=", "?", "=~", "&."];
        if after.iter().any(|operator| self.is_operator(end, operator))
            || self.has_word_operators() && self.is_word_operator(end)
            || self.language == Language::Php && matches!(self.text(end), "and" | "or")
        {
            return true;
        }
        let Some(before) = start.checked_sub(1) else {
            return false;
        };
        let operators = ["??", "||", "&&", "==", "!=", "!"];
        operators
            .iter()
            .any(|operator| self.ends_operator(start, operator))
            || matches!(
                self.text(before),
                "if" | "elif"
                    | "elsif"
                    | "unless"
                    | "while"
                    | "when"
                    | "not"
                    | "and"
                    | "or"
                    | "switch"
                    | "case"
                    | "match"
                    | "typeof"
            )
    }

    /// The need for a value that is asked whether it is there, as in
    /// `value.blank?`.
    pub(super) fn need_of_asked(&self, start: usize, end: usize) -> Need {
        let is_presence = self.are(end, &[".", "presence"]);
        self.guard(start, end)
            .or_else(|| is_presence.then(|| self.stop_instead(end + 2)).flatten())
            .unwrap_or(Need::Optional)
    }

    /// Required when the program stops where a fallback would be, as in
    /// `ENV["KEY"] || raise("no key")`. `end` is where the operator begins.
    fn stop_instead(&self, end: usize) -> Option<Need> {
        let is_word = self.text(end) == "or";
        let signs = ["??", "||", "?:"];
        let is_operator = is_word || signs.iter().any(|sign| self.is_operator(end, sign));
        let mut at = end + if is_word { 1 } else { 2 };
        while is_operator && self.text(at) == "(" {
            at += 1;
        }
        let is_member = |object: &[&str], method: &str| {
            object.contains(&self.text(at)) && self.are(at + 1, &[".", method, "("])
        };
        let word = self.text(at);
        let is_call = self.text(at + 1) == "(";
        let is_stop = match self.language {
            Language::Ruby => matches!(word, "raise" | "abort" | "fail" | "exit"),
            Language::Php => matches!(word, "throw" | "die" | "exit"),
            Language::Python => {
                is_member(&["sys"], "exit") || is_call && matches!(word, "exit" | "quit")
            }
            Language::JavaScript => {
                // `(() => { throw error })()`
                is_member(&["process", "Deno"], "exit")
                    || self.are(at, &[")", "=", ">", "{", "throw"])
                    || is_call && self.stopping.contains(word)
            }
            Language::Go | Language::Rust => false,
        };
        (is_operator && is_stop).then(|| self.need_of_error(at))
    }

    /// The functions of this file that surely stop the program: their type is
    /// `never`, or nothing decides about their `throw` and nothing returns.
    fn find_stopping(&self) -> HashSet<&'a str> {
        let mut returns = Vec::new();
        let mut stopped = HashSet::new();
        for at in 0..self.len() {
            if self.text(at) == "return" {
                returns.push(at);
            } else if (self.text(at) == "throw" || self.are(at, &["process", ".", "exit"]))
                && !self.is_in_branch(at)
            {
                stopped.extend(self.bracket_around(at));
            }
        }
        let functions = self.functions.iter().filter(|function| {
            let mut head = function.body..function.end.min(function.body + NEAR);
            let Some(open) = head.find(|at| self.text(*at) == "{") else {
                return false;
            };
            let first = returns.partition_point(|at| *at < open);
            let has_return = returns.get(first).is_some_and(|at| *at < function.end);
            (function.body..open).any(|at| self.text(at) == "never")
                || !has_return && stopped.contains(&open)
        });
        functions.map(|function| function.name).collect()
    }

    /// Required when the value is in a condition that stops the program without
    /// it, as in `if (!value) throw`.
    fn guard(&self, start: usize, end: usize) -> Option<Need> {
        let begin = if self.has_word_operators() {
            // The line before is a statement of its own.
            self.statement_start(start)
        } else {
            start.saturating_sub(NEAR)
        };
        let condition = (begin..start)
            .rev()
            .take_while(|at| {
                // In Go a statement can come first: `if v := f(); v == ""`.
                let is_end = self.text(*at) == ";" && self.language != Language::Go;
                !is_end && !matches!(self.text(*at), "{" | "}")
            })
            .find(|at| {
                matches!(
                    self.text(*at),
                    "if" | "unless" | "elif" | "elsif" | "elseif"
                )
            })?;
        let is_unless = self.text(condition) == "unless";
        if !is_unless && !self.is_absence_test(start, end) {
            return None;
        }
        // Another condition can hold as well, so the program may go on.
        let is_joined = self.is_operator(end, "&&")
            || self.text(end) == "and"
            || (condition..start).any(|at| self.is_operator(at, "&&") || self.text(at) == "and");
        if is_joined && !is_unless {
            return None;
        }
        if self.language == Language::Ruby && !self.is_line_start(condition) {
            // `raise "no name" unless ENV["NAME"]`
            let is_required = matches!(self.text(begin), "raise" | "abort" | "fail" | "exit")
                && !self.is_passed_on(begin + 1, condition);
            is_required.then(|| self.need_of_error(begin))
        } else {
            self.stop_after(end)
        }
    }

    /// What the error at `stop` says. One that names a feature as not available
    /// is there for a program that runs without the variable.
    fn need_of_error(&self, stop: usize) -> Need {
        let is_about_feature = (stop..stop + CLOSE_BY).any(|at| {
            let text = self.text(at).to_ascii_lowercase();
            [
                "forbidden",
                "unavailable",
                "disabled",
                "notimplemented",
                "badrequest",
                "notfound",
                "not_found",
                "unauthorized",
            ]
            .iter()
            .any(|word| text.contains(word))
        });
        if is_about_feature {
            Need::Optional
        } else {
            Need::Required
        }
    }

    /// Whether the error between `raise` or `throw` and `end` is one that came from
    /// elsewhere, as in `raise error unless ENV["SKIP_FAILED"]`. The variable is
    /// then a choice and not what is missing.
    fn is_passed_on(&self, from: usize, end: usize) -> bool {
        let is_name = self
            .word(from)
            .is_some_and(|word| word.starts_with(|first: char| first.is_ascii_lowercase()));
        from >= end || is_name && end == from + 1
    }

    /// Whether the condition holds when the value between `start` and `end` is
    /// missing: `!value`, `value == ""`, `value is None`.
    fn is_absence_test(&self, start: usize, end: usize) -> bool {
        // `!isNil(value)` is the opposite of `!value`, and `isNil(value)` alone
        // asks for what is missing.
        let first = start + usize::from(self.text(start) == "(");
        let function = self.text(first).to_ascii_lowercase();
        let asks_for_nothing = self.text(first + 1) == "("
            && [
                "isnil",
                "isnull",
                "isundefined",
                "isempty",
                "isblank",
                "is_null",
                "is_none",
            ]
            .iter()
            .any(|name| function.starts_with(name));
        if asks_for_nothing {
            return !self.ends_operator(start, "!");
        }
        let is_negated = self.ends_operator(start, "!") && !self.ends_operator(start, "!!")
            || start > 0 && matches!(self.text(start - 1), "not" | "empty");
        let is_empty = |at: usize| {
            self.literal(at) == Some("")
                || matches!(
                    self.text(at),
                    "undefined" | "null" | "None" | "nil" | "typeof"
                )
        };
        is_negated
            || ["===", "=="]
                .iter()
                .any(|equal| self.is_operator(end, equal) && is_empty(end + equal.len()))
            || self.text(end) == "is" && is_empty(end + 1)
            || self.are(end, &[".", "is_empty"])
            || self.are(end, &[".", "blank"])
            || self.are(end, &[".", "nil"])
            || self.are(end, &[".", "empty"])
    }

    /// How badly the value is needed when the program stops in the body that comes
    /// after a condition, which goes on after `end`. Nothing when it goes on.
    pub(super) fn stop_after(&self, end: usize) -> Option<Need> {
        // The bracket around the condition, a brace or a colon ends it.
        let mut body = end;
        while body < end + NEAR && !matches!(self.text(body), "{" | ":" | ")") {
            body += 1;
        }
        while matches!(self.text(body), ")" | "{" | ":") {
            body += 1;
        }
        let is_block = self.text(body.saturating_sub(1)) == "{";
        let block = self.partner(body.saturating_sub(1)).filter(|_| is_block);
        let last = block.unwrap_or(usize::MAX).min(body + CLOSE_BY);
        let mut has_condition = false;
        for at in body..last {
            let text = self.text(at);
            // Without braces the body is one statement.
            if !is_block && !self.has_word_operators() && text == ";" {
                return None;
            }
            has_condition |= matches!(text, "if" | "unless" | "switch" | "case");
            let is_stop = matches!(
                text,
                "throw" | "raise" | "panic" | "exit" | "die" | "abort" | "Exit"
            ) || text.starts_with("fatal")
                || text.starts_with("Fatal")
                || text == "New" && self.text(at.saturating_sub(2)) == "errors"
                || text == "Errorf" && self.text(at.saturating_sub(2)) == "fmt";
            let is_end = |at: usize| {
                matches!(self.text(at), ";" | "}") || self.is_line_start(at) || at >= self.len()
            };
            let is_passed_on = matches!(text, "throw" | "raise")
                && (is_end(at + 1) || is_end(at + 2) && self.is_passed_on(at + 1, at + 2));
            if is_stop && is_passed_on {
                return None;
            }
            // An error that is returned leaves it to the caller whether to stop.
            let is_returned = self.language == Language::Go && matches!(text, "New" | "Errorf");
            if is_stop && (has_condition || is_returned) {
                return Some(Need::Plain);
            }
            if is_stop {
                return Some(self.need_of_error(at));
            }
        }
        None
    }

    /// Follows the name that the value is given to, up to the first test of it:
    /// `v := os.Getenv("X")`, and then `if v == ""`.
    fn need_of_assigned(&self, start: usize, end: usize) -> Option<Need> {
        let equal = start.checked_sub(1)?;
        if self.text(equal) != "=" {
            return None;
        }
        let mut target = equal.checked_sub(1)?;
        if self.text(target) == ":" {
            target = target.checked_sub(1)?;
        } else if matches!(
            self.language,
            Language::JavaScript | Language::Rust | Language::Python
        ) {
            // `name: string | undefined = value`
            let is_one_line = self.language == Language::Python;
            let typed = (target.saturating_sub(CLOSE_BY)..target)
                .rev()
                .take_while(|at| !(is_one_line && self.is_line_start(at + 1)))
                .take_while(|at| !matches!(self.text(*at), ";" | "," | "(" | "{" | "}" | "="))
                .find(|at| self.text(*at) == ":");
            if let Some(colon) = typed {
                target = colon.checked_sub(1)?;
            }
        }
        let name = self.word(target)?;
        // `(key = ENV["KEY"]).present?`, and `if ($key = getenv("KEY"))` in PHP
        if target > 0 && self.text(target - 1) == "(" && self.text(end) == ")" {
            let is_asked = self.text(end + 1) == "." && ASKS.contains(&self.text(end + 2));
            let is_condition = target > 1
                && matches!(
                    self.text(target - 2),
                    "if" | "while" | "elseif" | "not" | "elif"
                );
            if is_asked || is_condition {
                return Some(Need::Optional);
            }
        }
        if target > 0 && matches!(self.text(target - 1), "if" | "elif" | "while") {
            // `if v := os.getenv("X"):` in Python. Go goes on with a condition.
            if self.text(end) != ";" {
                return Some(Need::Optional);
            }
        }
        self.need_of_name(name, end)
    }

    /// What the first test of `name` after `from` says about it.
    pub(super) fn need_of_name(&self, name: &str, from: usize) -> Option<Need> {
        // A constant of the file can be tested anywhere, a local name nearby.
        let far = if is_loud_name(name) {
            self.len()
        } else {
            self.len().min(from + FUNCTION)
        };
        for at in from..far {
            if self.word(at) != Some(name) || at > 0 && self.text(at - 1) == "." {
                continue;
            }
            let after = at + 1;
            if self.text(after) == "=" && self.text(after + 1) != "=" && !self.is_line_start(at) {
                continue;
            }
            let is_asked = self.text(after) == "." && ASKS.contains(&self.text(after + 1));
            if is_asked {
                return Some(self.guard(at, after).unwrap_or(Need::Optional));
            }
            if let (Some(need), ..) = self.need_of_tested(at, after) {
                return Some(need);
            }
        }
        None
    }

    /// Finds what is written alike in every language: calls, constants, and
    /// functions that hand a name on.
    pub(super) fn read_common(&self, facts: &mut Facts) {
        for index in 0..self.len() {
            let Some(token) = self.list.get(index) else {
                return;
            };
            match token.kind {
                Kind::Text => self.read_text(index, token.text, facts),
                Kind::Mixed if is_loud_name(token.text) && token.text.ends_with('_') => {
                    facts.prefixes.push(token.text.to_owned());
                }
                Kind::Word => {
                    if token.text == "env" {
                        self.read_env_object(index, facts);
                    }
                    self.read_call(index, token.text, facts);
                }
                _ => {}
            }
        }
    }

    fn read_text(&self, index: usize, text: &str, facts: &mut Facts) {
        if !is_loud_name(text) {
            return;
        }
        if text.ends_with('_') {
            facts.prefixes.push(text.to_owned());
            return;
        }
        if self.is_paired_with_value(index) {
            self.add_set(facts, text, index);
        }
        if let Some(constant) = self.constant(index) {
            facts.constants.push((constant.to_owned(), text.to_owned()));
        }
    }

    /// `{ name: "NAME", value: ... }`, which sets a variable for a container.
    fn is_paired_with_value(&self, index: usize) -> bool {
        index > 1
            && matches!(self.text(index - 1), ":" | "=")
            && matches!(self.text(index - 2), "name" | "Name" | "key" | "Key")
            && self.text(index + 1) == ","
            && matches!(
                self.text(index + 2),
                "value" | "Value" | "valueFrom" | "ValueFrom"
            )
    }

    /// The name that the string at `index` is given to.
    fn constant(&self, index: usize) -> Option<&'a str> {
        let sign = index.checked_sub(1)?;
        let before = sign.checked_sub(1)?;
        match self.text(sign) {
            ":" if self.language == Language::JavaScript => self.word(before),
            "=" => {
                let word = self.word(before);
                if self.text(before) == ":" {
                    return self.word(before.checked_sub(1)?);
                }
                let typed = (before.saturating_sub(6)..before)
                    .rev()
                    .take_while(|at| !matches!(self.text(*at), ";" | "," | "{" | "}" | "("))
                    .find(|at| self.text(*at) == ":");
                if let Some(colon) = typed {
                    return self.word(colon.checked_sub(1)?);
                }
                if self.language == Language::Go && word == Some("string") {
                    return self.word(before.checked_sub(1)?);
                }
                word
            }
            _ => None,
        }
    }

    /// `spawn(command, { env: { NAME: "1" } })` and `run(env={"NAME": "1"})`.
    fn read_env_object(&self, index: usize, facts: &mut Facts) {
        let is_object = matches!(self.text(index + 1), ":" | "=")
            && self.text(index + 2) == "{"
            && matches!(
                self.language,
                Language::JavaScript | Language::Python | Language::Ruby
            );
        if !is_object {
            return;
        }
        for (from, to) in self.arguments(index + 2) {
            let name = self.word(from).or_else(|| self.literal(from));
            let Some(name) = name.filter(|name| is_loud_name(name)) else {
                continue;
            };
            // `NAME: process.env.NAME` only hands it on.
            let is_itself =
                (from + 1..to).any(|at| self.text(at) == name || self.literal(at) == Some(name));
            if self.text(from + 1) == ":" && !is_itself {
                self.add_set(facts, name, from);
            }
        }
    }

    fn read_call(&self, index: usize, function: &'a str, facts: &mut Facts) {
        let mut open = index + 1;
        if self.language == Language::JavaScript && self.text(open) == "<" {
            let close = (open..open + CLOSE_BY).find(|at| self.text(*at) == ">");
            open = close.map_or(open, |close| close + 1);
        }
        if self.text(open) != "(" {
            return;
        }
        let Some(close) = self.partner(open) else {
            return;
        };
        let lowercase = function.to_ascii_lowercase();
        let is_about_names = ["env", "config", "setting", "require", "must", "var"]
            .iter()
            .any(|part| lowercase.contains(part));
        let arguments = self.arguments(open);
        for (argument, (from, to)) in arguments.iter().copied().take(3).enumerate() {
            if to != from + 1 {
                continue;
            }
            let has_more = argument + 1 < arguments.len();
            let start = || self.start_of_chain(index);
            let need = |start: usize| match self.language {
                Language::Rust => super::rust::need_of_call(self, start, close + 1),
                _ => self.need(start, close + 1),
            };
            if let Some(text) = self.literal(from) {
                if is_loud_name(text) {
                    facts.calls.push(Call {
                        function: function.to_owned(),
                        argument,
                        has_more,
                        is_sure_to_run: !self.is_alternative(index) && !self.is_in_branch(index),
                        read: Read {
                            name: text.to_owned(),
                            need: self.need_in_context(index, need(start())),
                            line: self.line(from),
                        },
                    });
                }
            } else if let Some(word) = self.word(from)
                && is_about_names
                && let Some((outer, position)) = self.parameter(from, word)
            {
                facts.helpers.push(Helper {
                    function: outer.name.to_owned(),
                    argument: position,
                    through: Some((function.to_owned(), argument)),
                    has_fallback: has_fallback(outer, position),
                    passes_more: has_more,
                    need: outer.need(position, Need::Plain),
                });
            }
        }
    }

    fn find_functions(&self) -> Vec<Function<'a>> {
        (0..self.len())
            .filter_map(|index| self.function_at(index))
            .collect()
    }

    /// The function whose name is at `index`, when it is defined there.
    fn function_at(&self, index: usize) -> Option<Function<'a>> {
        let name = self.word(index)?;
        let before = index.checked_sub(1).map_or("", |before| self.text(before));
        let mut open = index + 1;
        if self.text(open) == "<" {
            open = (open..open + NEAR).find(|at| self.text(*at) == "(")?;
        }
        let is_marked = match before {
            "function" | "def" | "fn" | "func" | "." => before != ".",
            ")" if self.language == Language::Go => {
                let receiver = self.partner(index - 1)?;
                receiver > 0 && self.text(receiver - 1) == "func"
            }
            "&" => index > 1 && self.text(index - 2) == "function",
            _ => false,
        };
        if !is_marked {
            if self.language != Language::JavaScript || before == "." {
                return None;
            }
            // `name = (a) =>`, `name = function (a)`, `name: (a) =>` or a method.
            if matches!(self.text(open), "=" | ":") {
                open += 1;
                while matches!(self.text(open), "async" | "function") {
                    open += 1;
                }
                if self.text(open) == "<" {
                    open = (open..open + NEAR).find(|at| self.text(*at) == "(")?;
                }
            } else if matches!(name, "if" | "for" | "while" | "switch" | "catch" | "return") {
                return None;
            }
        }
        if self.text(open) != "(" {
            return None;
        }
        let close = self.partner(open)?;
        let parameters = self.parameters(open);
        if parameters.is_empty() && self.language != Language::Rust {
            return None;
        }
        let end = self.end_of_function(index, close, is_marked)?;
        let is_optional = self.language == Language::Rust
            && (close..end)
                .take_while(|at| self.text(*at) != "{")
                .any(|at| self.text(at) == "Option");
        Some(Function {
            name,
            is_optional,
            parameters,
            body: close,
            end,
        })
    }

    fn end_of_function(&self, name: usize, close: usize, is_marked: bool) -> Option<usize> {
        if matches!(self.language, Language::Python | Language::Ruby) {
            // `def` begins the line, or a word such as `async` before it does.
            let mut before = (name.saturating_sub(3)..name).rev();
            let first = before.find(|at| self.is_line_start(*at))?;
            let column = self.column(first);
            let mut at = close + 1;
            while at < self.len() && !(self.is_line_start(at) && self.column(at) <= column) {
                at += 1;
            }
            return Some(at);
        }
        let brace = (close..close + NEAR).find(|at| matches!(self.text(*at), "{" | ";"));
        let is_arrow = (close..close + NEAR).find(|at| self.is_operator(*at, "=>"));
        match (brace, is_arrow) {
            (_, Some(arrow)) if brace.is_none_or(|brace| arrow < brace) => {
                let body = arrow + 2;
                Some(self.partner(body).unwrap_or(body + 2 * NEAR))
            }
            (Some(brace), _) if self.text(brace) == "{" => {
                // A call is followed by a block only when it is a definition.
                let is_method = is_marked || brace == close + 1 || self.text(close + 1) == ":";
                is_method.then(|| self.partner(brace)).flatten()
            }
            _ => None,
        }
    }

    fn parameters(&self, open: usize) -> Vec<Parameter<'a>> {
        let arguments = self.arguments(open).into_iter();
        arguments
            .map(|(from, to)| {
                let mut words = (from..to).filter_map(|at| self.word(at));
                let name = if self.language == Language::Php {
                    words.find(|word| word.starts_with('$'))
                } else {
                    words.find(|word| {
                        !matches!(
                            *word,
                            "public" | "private" | "protected" | "readonly" | "mut"
                        )
                    })
                };
                let equal = (from..to).find(|at| self.text(*at) == "=");
                let has_default = equal.is_some_and(|equal| {
                    !matches!(
                        self.text(equal + 1),
                        "None" | "null" | "nil" | "undefined" | "NULL"
                    )
                });
                Parameter {
                    name: name.unwrap_or_default(),
                    has_default,
                }
            })
            .collect()
    }
}

impl Function<'_> {
    /// What the function does without the variable named by an argument, when it
    /// reads it with this need.
    fn need(&self, argument: usize, read: Need) -> Need {
        let next = self.parameters.get(argument + 1);
        let has_default = next.is_some_and(|next| next.has_default);
        if read != Need::Required && (has_default || self.is_optional) {
            Need::Optional
        } else {
            read
        }
    }
}

/// Whether the name of a function says that it makes something of any text.
fn handles_nothing(function: &str) -> bool {
    let name = function.to_ascii_lowercase();
    ["bool", "true", "flag", "enabled"]
        .iter()
        .any(|part| name.contains(part))
        || name.starts_with("parse") && name.len() > "parsefloat".len()
}

fn has_fallback(function: &Function<'_>, argument: usize) -> bool {
    let next = function.parameters.get(argument + 1);
    next.is_some_and(|next| {
        let name = next.name.to_ascii_lowercase();
        ["def", "fallback", "alt", "other", "val", "dflt", "else"]
            .iter()
            .any(|part| name.contains(part))
    })
}

fn partners(list: &[Token<'_>]) -> Vec<usize> {
    let mut partners = vec![NONE; list.len()];
    let mut open: Vec<(usize, &str)> = Vec::new();
    for (index, token) in list.iter().enumerate() {
        match (token.kind, token.text) {
            (Kind::Enter, _) => open.push((index, "Leave")),
            (Kind::Sign, "(") => open.push((index, ")")),
            (Kind::Sign, "[") => open.push((index, "]")),
            (Kind::Sign, "{") => open.push((index, "}")),
            (Kind::Leave, _) => pair(&mut partners, &mut open, index, "Leave"),
            (Kind::Sign, close @ (")" | "]" | "}")) => {
                pair(&mut partners, &mut open, index, close);
            }
            _ => {}
        }
    }
    partners
}

/// Pairs a closing bracket, over at most a few others that were never closed.
fn pair(partners: &mut [usize], open: &mut Vec<(usize, &str)>, index: usize, close: &str) {
    const MOST_UNCLOSED: usize = 4;
    let found = open
        .iter()
        .rev()
        .take(MOST_UNCLOSED)
        .position(|(_, expected)| *expected == close);
    if let Some(unclosed) = found {
        open.truncate(open.len() - unclosed);
        if let Some((partner, _)) = open.pop() {
            partners[partner] = index;
            partners[index] = partner;
        }
    }
}
