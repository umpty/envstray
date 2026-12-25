//! JavaScript and TypeScript.

use super::tokens::Tokens;
use super::{Facts, Need, is_loud_name};
use crate::lexer::is_word;

/// Functions that take the whole environment and check it against a schema.
const VALIDATORS: [&str; 9] = [
    "parse",
    "safeParse",
    "parseAsync",
    "safeParseAsync",
    "validate",
    "validateSync",
    "cleanEnv",
    "decodeUnknownSync",
    "validateEnv",
];
/// Functions whose object names one variable per key.
const SCHEMAS: [&str; 7] = [
    "object",
    "extend",
    "strictObject",
    "looseObject",
    "cleanEnv",
    "createEnv",
    "defineEnvVars",
];
/// How many keys in capitals make an object a schema of the environment.
const FEW: usize = 3;
/// How far before a schema the union around it is looked for.
const UNION: usize = 60;
/// The parts of the object of `createEnv` that hold variables.
const SECTIONS: [&str; 3] = ["server", "client", "shared"];

pub(super) fn read(tokens: &Tokens<'_>, facts: &mut Facts) {
    let mut reader = Reader {
        tokens,
        names: Vec::new(),
        has_schema: false,
        is_checked: false,
        has_own_service: false,
    };
    reader.find_names(facts);
    for index in 0..tokens.len() {
        reader.look(index, facts);
    }
    for index in 0..tokens.len() {
        reader.schema(index, facts);
        reader.class(index, facts);
    }
}

struct Reader<'a> {
    tokens: &'a Tokens<'a>,
    /// Names that stand for the whole environment in this file.
    names: Vec<&'a str>,
    has_schema: bool,
    /// Whether a schema is surely held against the environment.
    is_checked: bool,
    /// Whether the service for settings comes from the project itself.
    has_own_service: bool,
}

impl<'a> Reader<'a> {
    fn look(&mut self, index: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let Some(word) = tokens.word(index) else {
            return;
        };
        if let Some(end) = self.end_of_environment(index) {
            self.environment(index, end, facts);
            return;
        }
        match word {
            "Deno" if tokens.are(index + 1, &[".", "env", "."]) => {
                let method = tokens.text(index + 4);
                if tokens.text(index + 5) == "("
                    && let Some(close) = tokens.partner(index + 5)
                {
                    match method {
                        "get" => tokens.add_key(facts, index + 6, (index, close + 1), None),
                        "has" => {
                            let need = Some(Need::Optional);
                            tokens.add_key(facts, index + 6, (index, close + 1), need);
                        }
                        "set" => {
                            if let Some(name) = tokens.literal(index + 6) {
                                tokens.add_set(facts, name, index);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "get" | "getOrThrow" if index > 1 && tokens.text(index - 1) == "." => {
                self.config_service(index, facts);
            }
            "env" if tokens.text(index.saturating_sub(1)) != "." => self.env_call(index, facts),
            // `new Option("--key <key>").env("KEY")` of commander
            "env"
                if tokens.text(index + 1) == "("
                    && tokens.partner(index + 1) == Some(index + 3) =>
            {
                if let Some(name) = tokens.literal(index + 2).filter(|name| is_loud_name(name)) {
                    tokens.add_read(facts, name, index, Need::Optional);
                }
            }
            "createEnv" | "defineEnvVars" => (self.has_schema, self.is_checked) = (true, true),
            // Of a form as well as of the environment.
            "validationSchema" => self.has_schema = true,
            _ => {}
        }
    }

    /// The end of `process.env`, `import.meta.env`, `Bun.env` or a name for one.
    fn end_of_environment(&self, index: usize) -> Option<usize> {
        let tokens = self.tokens;
        let word = tokens.word(index)?;
        let is_member = index > 0 && tokens.text(index - 1) == ".";
        if is_member
            && !(index > 1 && matches!(tokens.text(index - 2), "globalThis" | "global" | "window"))
        {
            return None;
        }
        match word {
            "process" | "Bun" if tokens.are(index + 1, &[".", "env"]) => Some(index + 3),
            "process" if tokens.are(index + 1, &["?", ".", "env"]) => Some(index + 4),
            "process"
                if tokens.text(index + 1) == "[" && tokens.literal(index + 2) == Some("env") =>
            {
                Some(index + 4)
            }
            "import" if tokens.are(index + 1, &[".", "meta", ".", "env"]) => Some(index + 5),
            "import" if tokens.are(index + 1, &[".", "meta", "?", ".", "env"]) => Some(index + 6),
            _ if self.names.contains(&word) && tokens.text(index + 1) != ":" => Some(index + 1),
            _ => None,
        }
    }

    /// Looks at what is done with the environment between `start` and `end`.
    fn environment(&mut self, start: usize, end: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let (mut start, mut end) = (start, end);
        if start > 0
            && tokens.text(start - 1) == "("
            && tokens.text(end) == "as"
            && let Some(close) = tokens.partner(start - 1)
        {
            (start, end) = (start - 1, close + 1);
        }
        if tokens.text(end) == "!" && matches!(tokens.text(end + 1), "." | "[") {
            end += 1;
        }
        let mut at = end;
        if tokens.is_operator(at, "?.") {
            at += 2;
        } else if tokens.text(at) == "." {
            at += 1;
        } else if tokens.text(at) != "[" {
            self.whole(start, end, facts);
            return;
        }
        if tokens.text(at) == "[" {
            if let Some(close) = tokens.partner(at) {
                self.use_of(at + 1, start, close + 1, facts);
            }
        } else if let Some(name) = tokens.word(at) {
            // Vite puts these in itself.
            let is_built_in = tokens.text(start) == "import"
                && matches!(
                    name,
                    "MODE" | "DEV" | "PROD" | "SSR" | "BASE_URL" | "LEGACY"
                );
            if is_built_in {
                return;
            }
            let is_method = tokens.text(at + 1) == "(" && !is_loud_name(name);
            let is_from_name = end == start + 1;
            if !is_method && (is_loud_name(name) || !is_from_name) {
                self.use_of(at, start, at + 1, facts);
            }
        }
    }

    /// A read or a write of the variable named at `key`.
    fn use_of(&self, key: usize, start: usize, end: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        if start > 0 && tokens.text(start - 1) == "delete" {
            return;
        }
        let is_whole = tokens.text(key + 1) == "]";
        let name = tokens.literal(key).filter(|_| is_whole).or_else(|| {
            let is_property = tokens.text(key - 1) == ".";
            tokens.word(key).filter(|_| is_property)
        });
        let is_equal =
            |at: usize| tokens.text(at) == "=" && !matches!(tokens.text(at + 1), "=" | ">");
        if is_equal(end) {
            match name {
                Some(name) => tokens.add_set(facts, name, start),
                None => tokens.add_set_at(facts, key),
            }
            return;
        }
        if ["??=", "||="]
            .iter()
            .any(|sign| tokens.is_operator(end, sign))
        {
            if let Some(name) = name {
                tokens.add_set(facts, name, start);
                tokens.add_read(facts, name, start, Need::Optional);
            }
            return;
        }
        let is_asserted = tokens.text(end) == "!" && tokens.text(end + 1) != "=";
        let end = if is_asserted { end + 1 } else { end };
        match name {
            Some(name) => tokens.add_read(facts, name, key, tokens.need(start, end)),
            None => tokens.add_key(facts, key, (start, end), None),
        }
    }

    /// The environment as a value: taken apart, tested, or given to a schema.
    fn whole(&mut self, start: usize, _end: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let Some(before) = start.checked_sub(1) else {
            return;
        };
        if tokens.text(before) == "="
            && before > 0
            && tokens.text(before - 1) == "}"
            && let Some(open) = tokens.partner(before - 1)
        {
            self.taken_apart(open, facts);
        } else if tokens.text(before) == "in"
            && let Some(name) = before.checked_sub(1).and_then(|at| tokens.literal(at))
        {
            tokens.add_read(facts, name, before, Need::Optional);
        } else if tokens.text(before) == "(" && before > 0 {
            let is_checked = VALIDATORS.contains(&tokens.text(before - 1));
            self.has_schema |= is_checked;
            self.is_checked |= is_checked;
        }
    }

    /// `const { A, B: b, C = 1 } = process.env`
    fn taken_apart(&self, open: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        for (from, to) in tokens.arguments(open) {
            let Some(name) = tokens.word(from).or_else(|| tokens.literal(from)) else {
                continue;
            };
            let has_default = (from..to).any(|at| tokens.text(at) == "=");
            // `{ A: b }` calls it `b`.
            let given = tokens.word(to - 1).unwrap_or(name);
            // `{ A: _, ...rest }` is there to leave it out.
            let need = if has_default || given == "_" {
                Need::Optional
            } else {
                let end = tokens.partner(open).unwrap_or(to);
                tokens.need_of_name(given, end).unwrap_or(Need::Plain)
            };
            tokens.add_read(facts, name, from, need);
        }
    }

    /// Finds names for the environment: `const env = process.env`, a parameter
    /// `env: NodeJS.ProcessEnv`, and imports.
    fn find_names(&mut self, facts: &mut Facts) {
        let tokens = self.tokens;
        for index in 0..tokens.len() {
            match tokens.text(index) {
                "process" | "import" | "Bun" => {
                    if tokens.text(index) == "import" {
                        self.import(index, facts);
                    }
                    if let Some(end) = self.end_of_environment(index)
                        && !matches!(tokens.text(end), "." | "[" | "!")
                        && !tokens.is_operator(end, "?.")
                    {
                        self.name_before(index);
                    }
                }
                "loadEnv" if tokens.text(index + 1) == "(" => self.name_before(index),
                "ProcessEnv" if index > 3 && tokens.are(index - 3, &[":", "NodeJS", "."]) => {
                    self.names.extend(tokens.word(index - 4));
                }
                _ => {}
            }
        }
    }

    /// Takes the word that the value at `index` is given to.
    fn name_before(&mut self, index: usize) {
        let tokens = self.tokens;
        let is_given = index > 1
            && tokens.text(index - 1) == "="
            && (index < 3 || tokens.text(index - 3) != ".");
        if is_given && let Some(name) = tokens.word(index - 2) {
            self.names.push(name);
        }
    }

    /// `import { env } from "node:process"` and the modules of `SvelteKit`.
    fn import(&mut self, index: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let open = if tokens.text(index + 1) == "type" {
            index + 2
        } else {
            index + 1
        };
        if tokens.text(open) != "{" {
            return;
        }
        let Some(close) = tokens.partner(open) else {
            return;
        };
        let Some(module) = tokens.literal(close + 2) else {
            return;
        };
        let is_static = module.starts_with("$env/static/") || module.starts_with("$app/env/");
        let is_whole =
            matches!(module, "process" | "node:process") || module.starts_with("$env/dynamic/");
        let names_service = tokens.arguments(open).into_iter().any(|(from, _)| {
            let name = tokens.word(from);
            name.is_some_and(|name| name.eq_ignore_ascii_case("ConfigService"))
        });
        if module == "@nestjs/config" {
            facts.wraps_service |= (0..tokens.len()).any(|at| {
                tokens.text(at) == "class" && tokens.text(at + 1).ends_with("ConfigService")
            });
        } else {
            self.has_own_service |= names_service;
        }
        for (from, to) in tokens.arguments(open) {
            if is_static {
                tokens.add_read(facts, tokens.text(from), from, Need::Plain);
            } else if is_whole && tokens.text(from) == "env" {
                self.names.extend(tokens.word(to - 1));
            }
        }
    }

    /// `configService.get("NAME")` of `NestJS`.
    fn config_service(&self, index: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let is_config = tokens
            .word(index - 2)
            .is_some_and(|word| word.to_ascii_lowercase().contains("config"));
        let open = (index + 1..index + 12).find(|at| tokens.text(*at) == "(");
        let Some(open) =
            open.filter(|open| is_config && (*open == index + 1 || tokens.text(index + 1) == "<"))
        else {
            return;
        };
        if self.has_own_service {
            let mut own = Facts::default();
            self.first_argument(index, open, &mut own);
            facts.by_own_service.append(&mut own.reads);
        } else {
            self.first_argument(index, open, facts);
        }
    }

    /// `env("NAME")` and `env.int("NAME", 1)` of Prisma and Strapi.
    fn env_call(&self, index: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let open = if tokens.text(index + 1) == "." {
            index + 3
        } else {
            index + 1
        };
        if tokens.text(open) == "(" {
            self.first_argument(index, open, facts);
        }
    }

    fn first_argument(&self, index: usize, open: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        let (Some(name), Some(close)) = (tokens.literal(open + 1), tokens.partner(open)) else {
            return;
        };
        if !is_loud_name(name) {
            return;
        }
        let need = if tokens.text(open + 2) == "," {
            Need::Optional
        } else if tokens.text(index) == "getOrThrow" {
            Need::Strict
        } else {
            tokens.need(tokens.start_of_chain(index), close + 1)
        };
        tokens.add_read(facts, name, open, need);
    }

    /// The keys of `z.object({...})` and of what is given to `createEnv`.
    fn schema(&self, index: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        if self.has_schema && tokens.text(index) == "=" && tokens.text(index + 1) == "{" {
            // `const server = { NAME: z.string() }`
            if self.has_only_loud_keys(index + 1) {
                self.keys(index + 1, false, facts);
            }
            return;
        }
        if !SCHEMAS.contains(&tokens.text(index)) || tokens.text(index + 1) != "(" {
            return;
        }
        for (from, _) in tokens.arguments(index + 1) {
            let is_schema = tokens.text(from) == "{"
                && (self.has_schema
                    || self.has_only_loud_keys(from)
                        && tokens.arguments(from).len() >= FEW
                        && !self.has_objects(from));
            if !is_schema {
                continue;
            }
            // Only one of the objects in a union has to fit.
            let is_one_of_many = (index.saturating_sub(UNION)..index)
                .any(|at| matches!(tokens.text(at), "union" | "discriminatedUnion"));
            self.keys(from, is_one_of_many, facts);
            for (key, _) in tokens.arguments(from) {
                if SECTIONS.contains(&tokens.text(key)) && tokens.are(key + 1, &[":", "{"]) {
                    self.keys(key + 2, false, facts);
                }
            }
        }
    }

    fn key(&self, at: usize) -> Option<&'a str> {
        let name = self.tokens.word(at).or_else(|| self.tokens.literal(at));
        name.filter(|name| is_loud_name(name) && self.tokens.text(at + 1) == ":")
    }

    fn has_only_loud_keys(&self, open: usize) -> bool {
        let keys = self.tokens.arguments(open);
        !keys.is_empty()
            && keys
                .iter()
                .all(|(from, _)| self.key(*from).is_some() || self.tokens.text(*from) == ".")
    }

    /// Whether the type at `at` is one of a library, so that everything about it
    /// is here to see.
    fn is_known_type(&self, at: usize, end: usize) -> bool {
        let handles_nothing = (at..end).any(|at| {
            matches!(
                self.tokens.text(at),
                "preprocess" | "union" | "or" | "any" | "unknown" | "undefined" | "custom" | "lazy"
            )
        });
        !handles_nothing
            && matches!(
                self.tokens.text(at),
                "z" | "zod"
                    | "str"
                    | "bool"
                    | "num"
                    | "url"
                    | "email"
                    | "host"
                    | "port"
                    | "json"
                    | "Joi"
                    | "joi"
                    | "yup"
                    | "v"
                    | "t"
                    | "Schema"
                    | "S"
                    | "Type"
            )
    }

    /// Whether a value in the object is an object again, which no variable is.
    fn has_objects(&self, open: usize) -> bool {
        let mut arguments = self.tokens.arguments(open).into_iter();
        arguments.any(|(from, to)| (from..to).any(|at| self.tokens.text(at) == "object"))
    }

    fn keys(&self, open: usize, is_one_of_many: bool, facts: &mut Facts) {
        for (from, to) in self.tokens.arguments(open) {
            // `...(isCloud && { NAME: str() })`
            if self.tokens.text(from) == "."
                && let Some(inner) = (from..to).find(|at| self.tokens.text(*at) == "{")
            {
                self.keys(inner, true, facts);
                continue;
            }
            let Some(name) = self.key(from) else {
                continue;
            };
            let is_optional = is_one_of_many
                || self.allows_nothing(from + 2, to)
                || self.is_own_type_with_default(from + 2, to)
                || to == from + 3 && self.is_optional_type(self.tokens.text(from + 2));
            let need = if is_optional {
                Need::Optional
            } else if self.is_checked && self.is_known_type(from + 2, to) {
                facts.inferred.insert(name.to_owned());
                Need::Strict
            } else {
                Need::Plain
            };
            self.tokens.add_read(facts, name, from, need);
            facts.declared.push((name.to_owned(), need));
        }
    }

    /// The fields of a class for settings: `@IsString() NAME: string = "1";`
    fn class(&self, index: usize, facts: &mut Facts) {
        let tokens = self.tokens;
        if tokens.text(index) != "class" {
            return;
        }
        let Some(open) = (index + 1..index + 12).find(|at| tokens.text(*at) == "{") else {
            return;
        };
        let Some(close) = tokens.partner(open) else {
            return;
        };
        // Any class can have constants. These have a name or checks that tell.
        let is_about_settings = tokens.word(index + 1).is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            ["env", "config", "setting"]
                .iter()
                .any(|part| name.contains(part))
        }) || (open..close).any(|at| {
            tokens.text(at) == "@"
                && tokens
                    .word(at + 1)
                    .is_some_and(|word| word.starts_with("Is"))
        });
        if !is_about_settings {
            return;
        }
        let mut fields = Vec::new();
        let (mut at, mut start) = (open + 1, open + 1);
        while at < close {
            let is_named = matches!(tokens.text(at + 1), ":" | "?" | "!" | "=" | ";")
                && (matches!(
                    tokens.text(at - 1),
                    "{" | ";" | ")" | "}" | "readonly" | "public" | "static"
                ) || tokens.is_line_start(at));
            if is_named && let Some(name) = tokens.word(at).filter(|name| is_loud_name(name)) {
                let mut end = at + 1;
                while end < close && tokens.text(end) != ";" {
                    end = tokens.partner(end).filter(|end| *end > at).unwrap_or(end) + 1;
                }
                let is_optional = tokens.text(at + 1) == "?"
                    || (at..end).any(|at| tokens.text(at) == "=")
                    || (start..at).any(|at| {
                        matches!(
                            tokens.text(at),
                            "IsOptional" | "IsOptionalOrEmptyString" | "ValidateIf"
                        )
                    });
                fields.push((name, at, is_optional));
                (at, start) = (end, end);
            }
            at = tokens.partner(at).filter(|end| *end > at).unwrap_or(at) + 1;
        }
        if fields.len() < FEW {
            return;
        }
        for (name, at, is_optional) in fields {
            let need = if is_optional {
                Need::Optional
            } else {
                Need::Plain
            };
            tokens.add_read(facts, name, at, need);
            facts.declared.push((name.to_owned(), need));
        }
    }

    /// Whether the type between two places can do without a value.
    fn allows_nothing(&self, from: usize, to: usize) -> bool {
        (from..to).any(|at| {
            let text = self.tokens.text(at);
            matches!(
                text,
                "optional" | "default" | "nullish" | "catch" | "devDefault" | "prefault"
            ) || ["default", "optional"].iter().any(|part| {
                let is_part = text.len() > part.len();
                is_part && text.to_ascii_lowercase().contains(part)
            })
        })
    }

    /// Whether the type is made by a function of the project that is given a
    /// text or a number, as in `flag("false")`.
    fn is_own_type_with_default(&self, from: usize, to: usize) -> bool {
        const KNOWN: [&str; 10] = [
            "str", "bool", "num", "url", "email", "host", "port", "json", "string", "number",
        ];
        let tokens = self.tokens;
        let Some(close) = tokens
            .partner(from + 1)
            .filter(|_| tokens.text(from + 1) == "(")
        else {
            return false;
        };
        // `flag("false")`, also with `.describe(...)` and the like after it.
        let is_call = close + 1 == to || tokens.text(close + 1) == ".";
        let name = tokens.text(from);
        is_call
            && !KNOWN.contains(&name)
            && (close == from + 3 && tokens.text(from + 2) != "{"
                || close == from + 2 && self.is_optional_type(name))
    }

    /// Whether `name` stands for a type of this file that needs no value.
    fn is_optional_type(&self, name: &str) -> bool {
        const LONGEST: usize = 80;
        let tokens = self.tokens;
        let Some(start) = (1..tokens.len()).find(|at| {
            tokens.text(*at) == name && tokens.text(at + 1) == "=" && tokens.text(at - 1) == "const"
        }) else {
            return false;
        };
        let end = (start + 2..start + LONGEST)
            .find(|at| matches!(tokens.text(*at), "const" | "export" | "function" | ";"));
        self.allows_nothing(start + 2, end.unwrap_or(start + LONGEST))
    }
}

/// Finds `%VITE_NAME%`, which Vite and others replace in HTML.
pub(crate) fn html_names(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let bytes = text.as_bytes();
    memchr::memchr_iter(b'%', bytes).filter_map(move |at| {
        let rest = &bytes[at + 1..];
        let length = rest.iter().take_while(|byte| is_word(**byte)).count();
        let name = text.get(at + 1..at + 1 + length)?;
        let is_name = rest.get(length) == Some(&b'%')
            && ["VITE_", "REACT_APP_", "PUBLIC_"]
                .iter()
                .any(|prefix| name.starts_with(prefix));
        is_name.then_some((at, name))
    })
}
