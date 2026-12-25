//! Splits source code into words, texts and signs, without its comments.
//!
//! One loop serves six languages, because the part that matters here is the
//! same in each: where a comment ends, where a string ends, and which code is
//! inside a string. It never fails. Code that is cut off or that it does not
//! understand gives odd tokens, and the search goes on after them.

mod quote;

use std::collections::VecDeque;

use quote::{End, Inside, Quote};

/// The longest name that is looked for after a sign that may announce one.
const MAX_NAME: usize = 200;

/// How the code in a file is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Language {
    JavaScript,
    Python,
    Go,
    Rust,
    Php,
    Ruby,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// An identifier, a keyword or a number. In PHP with the `$` of a variable.
    Word,
    /// The content of a string that is the same on every run.
    Text,
    /// The start of a string that code is mixed into, up to that code.
    Mixed,
    /// One character of punctuation.
    Sign,
    /// Around the code inside a string.
    Enter,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token<'a> {
    pub(crate) kind: Kind,
    pub(crate) text: &'a str,
    /// Where the token begins, for a string with its quote.
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// Splits `text`, whose first byte is at `offset` in its file.
pub(crate) fn split(language: Language, text: &str, offset: usize) -> Vec<Token<'_>> {
    let mut lexer = Lexer {
        language,
        text,
        bytes: text.as_bytes(),
        at: 0,
        offset,
        tokens: Vec::with_capacity(text.len() / 6),
        open: Vec::new(),
        heredocs: VecDeque::new(),
        broken: [0; 3],
    };
    lexer.run();
    lexer.tokens
}

struct Lexer<'a> {
    language: Language,
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    offset: usize,
    tokens: Vec<Token<'a>>,
    /// The strings around the current code, each with the braces open in it.
    open: Vec<(Quote<'a>, u32)>,
    /// Ruby heredocs that begin on the next line.
    heredocs: VecDeque<(Quote<'a>, usize)>,
    /// Up to where a `'`, a `"` and a `/` are known to begin nothing.
    broken: [usize; 3],
}

#[derive(PartialEq, Eq)]
enum Entered {
    /// Tokens follow until the brace closes.
    Code,
    /// It was a variable, which is over.
    Variable,
}

impl<'a> Lexer<'a> {
    fn run(&mut self) {
        while let Some(&byte) = self.bytes.get(self.at) {
            match byte {
                b'\n' => {
                    self.at += 1;
                    self.heredoc_bodies();
                }
                b if b.is_ascii_whitespace() => self.at += 1,
                b'}' if self.open.last().is_some_and(|(_, braces)| *braces == 0) => {
                    self.push(Kind::Leave, self.at, self.at + 1);
                    self.at += 1;
                    if let Some((quote, _)) = self.open.pop() {
                        self.rest_of_string(quote);
                    }
                }
                _ if self.skip_comment() || self.string() => {}
                b if is_word(b) || (b == b'$' && self.takes_dollar()) => self.word(),
                _ => self.sign(),
            }
        }
    }

    fn rest(&self) -> &'a [u8] {
        &self.bytes[self.at..]
    }

    fn starts(&self, with: &str) -> bool {
        self.rest().starts_with(with.as_bytes())
    }

    fn push(&mut self, kind: Kind, start: usize, end: usize) {
        self.push_text(kind, start, end, start, end);
    }

    fn push_text(&mut self, kind: Kind, start: usize, end: usize, from: usize, to: usize) {
        self.tokens.push(Token {
            kind,
            text: self.text.get(from..to).unwrap_or_default(),
            start: start + self.offset,
            end: end + self.offset,
        });
    }

    fn takes_dollar(&self) -> bool {
        matches!(self.language, Language::JavaScript | Language::Php)
    }

    fn word(&mut self) {
        let start = self.at;
        let length = self.rest()[1..]
            .iter()
            .position(|byte| !is_word(*byte) && (*byte != b'$' || !self.takes_dollar()));
        self.at = length.map_or(self.bytes.len(), |length| start + 1 + length);
        self.push(Kind::Word, start, self.at);
    }

    fn sign(&mut self) {
        let byte = self.bytes[self.at];
        if let Some((_, braces)) = self.open.last_mut() {
            match byte {
                b'{' => *braces += 1,
                b'}' => *braces -= 1,
                _ => {}
            }
        }
        self.push(Kind::Sign, self.at, self.at + 1);
        self.at += 1;
    }

    /// Skips a comment, or what else is not code, and tells whether there was one.
    fn skip_comment(&mut self) -> bool {
        use Language::{Go, JavaScript, Php, Python, Ruby, Rust};
        let is_line = match self.language {
            JavaScript | Go | Rust => self.starts("//"),
            Php => self.starts("//") || (self.starts("#") && !self.starts("#[")),
            Python | Ruby => self.starts("#"),
        };
        if is_line {
            self.at = self.end_of_line(self.at);
            return true;
        }
        if self.language == Ruby && self.is_line_start() {
            if self.starts("=begin") {
                let end = memchr::memmem::find(self.rest(), b"\n=end");
                self.at = end.map_or(self.bytes.len(), |end| self.end_of_line(self.at + end + 1));
                return true;
            }
            if self.starts("__END__") {
                self.at = self.bytes.len();
                return true;
            }
        }
        if matches!(self.language, Python | Ruby) || !self.starts("/*") {
            return false;
        }
        let mut depth = 0_u32;
        while self.at < self.bytes.len() {
            if self.starts("/*") && (depth == 0 || self.language == Rust) {
                depth += 1;
                self.at += 2;
            } else if self.starts("*/") {
                depth -= 1;
                self.at += 2;
                if depth == 0 {
                    break;
                }
            } else {
                self.at += 1;
            }
        }
        true
    }

    fn end_of_line(&self, from: usize) -> usize {
        memchr::memchr(b'\n', &self.bytes[from..]).map_or(self.bytes.len(), |length| from + length)
    }

    /// The end of the line, or of the part of it that a name can take.
    fn end_of_name(&self, from: usize) -> usize {
        let most = self.bytes.len().min(from + MAX_NAME);
        memchr::memchr(b'\n', &self.bytes[from..most]).map_or(most, |length| from + length)
    }

    fn is_line_start(&self) -> bool {
        self.at == 0 || self.bytes[self.at - 1] == b'\n'
    }

    /// Reads a string when one begins here.
    fn string(&mut self) -> bool {
        if self.language == Language::Ruby && self.starts("<<") && self.ruby_heredoc() {
            return true;
        }
        let Some((quote, length)) = self.opening() else {
            return false;
        };
        let start = self.at;
        if quote.is_line && start < self.broken[quote.index()] {
            return false;
        }
        self.at += length;
        self.begin_string(quote, start);
        true
    }

    fn begin_string(&mut self, quote: Quote<'a>, start: usize) {
        let from = self.at;
        match quote.scan(self.text, from) {
            (End::Closed { content, after }, _) => {
                self.at = after;
                if !quote.is_pattern {
                    self.push_text(Kind::Text, start, after, from, content);
                }
            }
            (End::Broken, _) => {
                self.broken[quote.index()] = self.end_of_line(from);
                self.push(Kind::Sign, start, from);
            }
            (End::Code { content, after }, inside) => {
                self.at = after;
                self.push_text(Kind::Mixed, start, after, from, content);
                if self.enter(quote, inside) == Entered::Variable {
                    self.rest_of_string(quote);
                }
            }
        }
    }

    /// Goes on after the code inside a string.
    fn rest_of_string(&mut self, quote: Quote<'a>) {
        loop {
            match quote.scan(self.text, self.at) {
                (End::Closed { after, .. }, _) => {
                    self.at = after;
                    return;
                }
                (End::Broken, _) => return,
                (End::Code { after, .. }, inside) => {
                    self.at = after;
                    if self.enter(quote, inside) == Entered::Code {
                        return;
                    }
                }
            }
        }
    }

    fn enter(&mut self, quote: Quote<'a>, inside: Inside) -> Entered {
        self.push(Kind::Enter, self.at, self.at);
        if inside != Inside::Variable {
            self.open.push((quote, 0));
            return Entered::Code;
        }
        // PHP: "$name" or "$name[key]", which ends by itself.
        self.word();
        let end = self.end_of_name(self.at);
        let close = self
            .starts("[")
            .then(|| memchr::memchr(b']', &self.bytes[self.at..end]));
        if let Some(length) = close.flatten() {
            let (from, to) = (self.at + 1, self.at + length);
            self.push(Kind::Sign, self.at, from);
            let is_variable = self.bytes[from] == b'$';
            self.push(if is_variable { Kind::Word } else { Kind::Text }, from, to);
            self.push(Kind::Sign, to, to + 1);
            self.at = to + 1;
        }
        self.push(Kind::Leave, self.at, self.at);
        Entered::Variable
    }

    fn opening(&self) -> Option<(Quote<'a>, usize)> {
        match self.language {
            Language::JavaScript => self.javascript(),
            Language::Python => self.python(),
            Language::Go => self.go(),
            Language::Rust => self.rust(),
            Language::Php => self.php(),
            Language::Ruby => self.ruby(),
        }
    }

    fn javascript(&self) -> Option<(Quote<'a>, usize)> {
        let quote = match self.bytes[self.at] {
            quote @ (b'"' | b'\'') => Quote::line(quote),
            b'`' => Quote::block(b'`').with(Inside::DollarBrace),
            b'/' if self.may_be_pattern() => Quote::pattern(),
            _ => return None,
        };
        Some((quote, 1))
    }

    fn go(&self) -> Option<(Quote<'a>, usize)> {
        let quote = match self.bytes[self.at] {
            quote @ (b'"' | b'\'') => Quote::line(quote),
            b'`' => Quote::block(b'`').raw(),
            _ => return None,
        };
        Some((quote, 1))
    }

    fn python(&self) -> Option<(Quote<'a>, usize)> {
        let letters = self
            .rest()
            .iter()
            .take(3)
            .take_while(|b| b.is_ascii_alphabetic());
        let prefix = letters.count();
        if prefix > 2 {
            return None;
        }
        let mut is_mixed = false;
        for byte in &self.rest()[..prefix] {
            match byte.to_ascii_lowercase() {
                b'f' | b't' => is_mixed = true,
                // Even in a raw string a quote after a backslash does not end it.
                b'r' | b'b' | b'u' => {}
                _ => return None,
            }
        }
        let rest = &self.rest()[prefix..];
        let quote = *rest.first().filter(|byte| matches!(byte, b'"' | b'\''))?;
        let is_long = rest.starts_with(&[quote; 3]);
        let mut found = if is_long {
            Quote::triple(quote)
        } else {
            Quote::line(quote)
        };
        if is_mixed {
            found = found.with(Inside::Brace);
        }
        Some((found, prefix + if is_long { 3 } else { 1 }))
    }

    fn rust(&self) -> Option<(Quote<'a>, usize)> {
        let rest = self.rest();
        if rest[0] == b'"' {
            return Some((Quote::block(b'"'), 1));
        }
        if rest[0] == b'\'' {
            // A character, or else a lifetime.
            let is_character = if rest.get(1)? == &b'\\' {
                true
            } else {
                let next = self.text.get(self.at + 1..)?.chars().next()?;
                rest.get(1 + next.len_utf8()) == Some(&b'\'')
            };
            return is_character.then_some((Quote::line(b'\''), 1));
        }
        let letters = rest.iter().take(2).take_while(|b| b.is_ascii_alphabetic());
        let prefix = letters.count();
        match &rest[..prefix] {
            b"b" | b"c" if rest.get(1) == Some(&b'"') => Some((Quote::block(b'"'), 2)),
            b"r" | b"br" | b"cr" => {
                let hashes = rest[prefix..].iter().take_while(|b| **b == b'#').count();
                let is_string = rest.get(prefix + hashes) == Some(&b'"');
                is_string.then(|| (Quote::hashes(hashes), prefix + hashes + 1))
            }
            _ => None,
        }
    }

    fn php(&self) -> Option<(Quote<'a>, usize)> {
        let quote = match self.bytes[self.at] {
            b'\'' => Quote::block(b'\''),
            quote @ (b'"' | b'`') => Quote::block(quote).with(Inside::Php),
            b'<' if self.starts("<<<") => return self.php_heredoc(),
            _ => return None,
        };
        Some((quote, 1))
    }

    fn php_heredoc(&self) -> Option<(Quote<'a>, usize)> {
        let end = self.end_of_name(self.at);
        let line = self.text.get(self.at..end)?;
        let name = line[3..].trim();
        let is_plain = name.starts_with('\'');
        let word = name.trim_matches(['\'', '"']);
        if word.is_empty() || !word.bytes().all(is_word) {
            return None;
        }
        let quote = Quote::heredoc(word);
        let quote = if is_plain {
            quote
        } else {
            quote.with(Inside::Php)
        };
        Some((quote, (line.len() + 1).min(self.rest().len())))
    }

    fn ruby(&self) -> Option<(Quote<'a>, usize)> {
        let rest = self.rest();
        let quote = match rest[0] {
            b'\'' => Quote::block(b'\''),
            quote @ (b'"' | b'`') => Quote::block(quote).with(Inside::HashBrace),
            b'/' if self.may_be_pattern() => Quote::pattern().with(Inside::HashBrace),
            b'%' if self.may_be_value() => {
                let kind = *rest.get(1)?;
                let (open, length) = if kind.is_ascii_alphabetic() {
                    (*rest.get(2)?, 3)
                } else {
                    (kind, 2)
                };
                let is_quote = matches!(open, b'(' | b'[' | b'{' | b'<' | b'|' | b'!' | b'/');
                if !is_quote || (length == 3 && !b"qQwWiIrxs".contains(&kind)) {
                    return None;
                }
                let quote = Quote::paired(open);
                let quote = if matches!(kind, b'q' | b'w' | b'i' | b's') {
                    quote
                } else {
                    quote.with(Inside::HashBrace)
                };
                return Some((quote, length));
            }
            _ => return None,
        };
        Some((quote, 1))
    }

    /// Notes a heredoc. Its text begins on the next line.
    fn ruby_heredoc(&mut self) -> bool {
        let end = self.end_of_name(self.at);
        let Some(rest) = self.text.get(self.at + 2..end) else {
            return false;
        };
        let name = rest.trim_start_matches(['~', '-']);
        let marks = rest.len() - name.len();
        let quote = name
            .bytes()
            .next()
            .filter(|b| matches!(b, b'"' | b'\'' | b'`'));
        let name = &name[usize::from(quote.is_some())..];
        let length = name.bytes().take_while(|byte| is_word(*byte)).count();
        let is_name = name.starts_with(|first: char| first.is_ascii_uppercase() || first == '_');
        if marks > 1 || !is_name && quote.is_none() || length == 0 {
            return false;
        }
        let word = &name[..length];
        let mut found = Quote::heredoc(word);
        if quote != Some(b'\'') {
            found = found.with(Inside::HashBrace);
        }
        self.heredocs.push_back((found, self.at));
        self.at += 2 + marks + length + 2 * usize::from(quote.is_some());
        self.at = self.at.min(self.bytes.len());
        true
    }

    fn heredoc_bodies(&mut self) {
        // Only the first can hold code, which needs the others to wait.
        while self.open.is_empty()
            && let Some((quote, start)) = self.heredocs.pop_front()
        {
            let from = self.at;
            self.begin_string(quote, start.min(from));
        }
    }

    /// Whether a `/` begins a regular expression and does not divide.
    fn may_be_pattern(&self) -> bool {
        match self.bytes.get(self.at + 1) {
            None | Some(b'>') => return false,
            Some(b' ' | b'=') if self.language == Language::Ruby => return false,
            _ => {}
        }
        self.may_be_value() && self.tokens.last().is_none_or(|token| token.text != "<")
    }

    /// Whether a value can begin here, because none ended just before.
    fn may_be_value(&self) -> bool {
        const BEFORE_VALUE: [&str; 20] = [
            "return", "typeof", "case", "in", "of", "delete", "void", "throw", "new", "if",
            "unless", "when", "and", "or", "not", "while", "until", "else", "elsif", "puts",
        ];
        let Some(last) = self.tokens.last() else {
            return true;
        };
        match last.kind {
            Kind::Word => BEFORE_VALUE.contains(&last.text),
            Kind::Sign => !matches!(last.text, ")" | "]" | "}"),
            Kind::Enter => true,
            Kind::Text | Kind::Mixed | Kind::Leave => false,
        }
    }
}

/// Whether a byte can be part of a name. Every byte of a letter outside ASCII is.
pub(crate) fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const LANGUAGES: [Language; 6] = [
        Language::JavaScript,
        Language::Python,
        Language::Go,
        Language::Rust,
        Language::Php,
        Language::Ruby,
    ];

    /// Writes the tokens with a mark for each kind of string.
    fn shown(language: Language, text: &str) -> String {
        let tokens = split(language, text, 0);
        let tokens = tokens.iter().map(|token| match token.kind {
            Kind::Word | Kind::Sign => token.text.to_owned(),
            Kind::Text => format!("<{}>", token.text),
            Kind::Mixed => format!("<{}..", token.text),
            Kind::Enter => "(".to_owned(),
            Kind::Leave => ")>".to_owned(),
        });
        tokens.collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn knows_strings_comments_and_code_in_strings() {
        use Language::{Go, JavaScript, Php, Python, Ruby, Rust};
        for (language, text, expected) in [
            (JavaScript, "a // b\n/* c */ d", "a d"),
            (JavaScript, "'a\\'b' \"c\"", "<a\\'b> <c>"),
            (JavaScript, "`a${b}c${d}` e", "<a.. ( b )> ( d )> e"),
            (JavaScript, "`${`x${y}`}` z", "<.. ( <x.. ( y )> )> z"),
            (JavaScript, "`${{a: 1}}` z", "<.. ( { a : 1 } )> z"),
            (JavaScript, "a = /[/'\"]/g; b", "a = g ; b"),
            (JavaScript, "a / b / 'c'", "a / b / <c>"),
            (JavaScript, "<p>don't</p>\n'a'", "< p > don ' t < / p > <a>"),
            (Python, "a # b\nr'c' f\"{d}{{e}}\"", "a <c> <.. ( d )>"),
            (Python, "\"\"\"a\n'b\"\"\" c", "<a\n'b> c"),
            (Go, "`a\\` \"b\" 'c'", "<a\\> <b> <c>"),
            (
                Rust,
                "r#\"a\"b\"# 'c' &'d e /* f /* g */ h */",
                "<a\"b> <c> & ' d e",
            ),
            (
                Php,
                "$a # b\n\"c $d[e] {$f['g']}\"",
                "$a <c .. ( $d [ <e> ] )> ( $f [ <g> ] )>",
            ),
            (Php, "<<<'X'\na $b\nX;\nc", "<a $b\n> ; c"),
            (Ruby, "a # b\n\"c #{d['e']}\"", "a <c .. ( d [ <e> ] )>"),
            (
                Ruby,
                "f(<<~X, 1)\n  a #{b}\nX\nc",
                "f ( , 1 ) <  a .. ( b )> c",
            ),
            (
                Ruby,
                "[%w[a b], %q(c (d)), 5 % 2]",
                "[ <a b> , <c (d)> , 5 % 2 ]",
            ),
            (Ruby, "=begin\na\n=end\nb\n__END__\nc", "b"),
        ] {
            assert_eq!(shown(language, text), expected, "{language:?} {text}");
        }
    }

    proptest! {
        #[test]
        fn never_fails_and_stays_in_the_text(
            text in "([a-zA-Z_$ \n'\"`#{}()\\[\\]<>%/*=\\\\é-]|\\$\\{|#\\{|<<~?A|<<<A|r#\"|\"\"\"|=begin|A\n|/\\*){0,120}",
            offset in 0_usize..10,
        ) {
            for language in LANGUAGES {
                let mut last = offset;
                for token in split(language, &text, offset) {
                    prop_assert!(token.start <= token.end && token.end <= offset + text.len());
                    // A heredoc is noted where it is announced.
                    if language != Language::Ruby {
                        prop_assert!(token.start >= last, "{:?} {:?}", language, token);
                    }
                    last = token.start;
                }
            }
        }
    }
}
