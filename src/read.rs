//! Finds in source code which environment variables it reads and sets.

mod go;
mod javascript;
mod php;
mod python;
mod ruby;
mod rust;
mod tokens;

use std::collections::HashSet;

use crate::lexer::{Language, split};
use crate::source::Source;
pub(crate) use javascript::html_names;
use tokens::Tokens;

/// Whether a program can do without a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The code has a fallback or tests whether the variable is there.
    Optional,
    /// The code uses the value as it is.
    Plain,
    /// Reading it fails when it is missing, as `os.environ["NAME"]` does.
    Strict,
    /// The code tests whether it is there, and stops when it is not.
    Required,
}

/// A place that reads a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub name: String,
    pub need: Need,
    pub line: u32,
}

/// A place that gives a variable a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub name: String,
    pub line: u32,
    /// Whether a script hands it on to every program that it starts later.
    pub is_exported: bool,
}

/// A function that reads the variable named by one of its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Helper {
    pub(crate) function: String,
    pub(crate) argument: usize,
    /// The function that it hands the name on to, when it does not read itself.
    pub(crate) through: Option<(String, usize)>,
    /// Whether the argument after the name is a fallback.
    pub(crate) has_fallback: bool,
    /// Whether the function hands over more than the name.
    pub(crate) passes_more: bool,
    /// What the function does without the variable.
    pub(crate) need: Need,
}

/// A call with what may be the name of a variable among its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    pub(crate) function: String,
    pub(crate) argument: usize,
    pub(crate) has_more: bool,
    /// Whether it runs whenever the code around it does.
    pub(crate) is_sure_to_run: bool,
    pub(crate) read: Read,
}

/// A class whose fields are read from variables (pydantic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Class {
    pub(crate) name: String,
    /// With their modules, as `package.module.Name`.
    pub(crate) bases: Vec<String>,
    pub(crate) prefix: Option<String>,
    pub(crate) fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) read: Read,
    /// Whether the code names the variable itself, without the prefix.
    pub(crate) is_alias: bool,
}

/// What one file says about environment variables.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Facts {
    pub reads: Vec<Read>,
    /// What looks like a read in the value of a variable, and may be a part of a
    /// password. Nobody may see it unless another file has the name.
    pub in_values: Vec<Read>,
    /// Reads in a step of a workflow of what only other steps are given.
    pub out_of_reach: Vec<Read>,
    pub sets: Vec<Set>,
    /// Names that are only read through a library, a class or a function of the
    /// project, as far as this program understands it.
    pub(crate) inferred: HashSet<String>,
    /// Lines that read a variable whose name is only known when the code runs.
    pub computed: Vec<u32>,
    /// The first and the last line of each test inside a file with other code.
    pub tests: Vec<(u32, u32)>,
    /// Beginnings of such names, as in `"APP_" + name`.
    pub prefixes: Vec<String>,
    /// Ends of such names, as in `name + "_KEY"`.
    pub endings: Vec<String>,
    /// Reads of the variable that a constant names.
    pub(crate) by_constant: Vec<Read>,
    /// Sets of the variable that a constant names.
    pub(crate) sets_by_constant: Vec<Set>,
    pub(crate) constants: Vec<(String, String)>,
    pub(crate) helpers: Vec<Helper>,
    pub(crate) calls: Vec<Call>,
    pub(crate) classes: Vec<Class>,
    /// Whether a library is given defaults that are not in this file.
    pub(crate) has_other_defaults: bool,
    /// Classes that are made with a value for a field, or `*` for any field.
    pub(crate) given: Vec<(String, String)>,
    /// Reads of a service for settings that is not the one of `NestJS`. They name
    /// variables only when it is built on that one.
    pub(crate) by_own_service: Vec<Read>,
    /// Whether the file has such a service that is built on the one of `NestJS`.
    pub(crate) wraps_service: bool,
    /// What a schema for the whole environment says about a name.
    pub(crate) declared: Vec<(String, Need)>,
}

/// Reads the code between two offsets of a file.
pub(crate) fn read(language: Language, source: &Source, from: usize, to: usize, facts: &mut Facts) {
    let Some(code) = source.text().get(from..to) else {
        return;
    };
    let list = split(language, code, from);
    let tokens = Tokens::new(language, source, &list);
    match language {
        Language::JavaScript => javascript::read(&tokens, facts),
        Language::Python => python::read(&tokens, facts),
        Language::Go => go::read(&tokens, facts),
        Language::Rust => rust::read(&tokens, facts),
        Language::Php => php::read(&tokens, facts),
        Language::Ruby => ruby::read(&tokens, facts),
    }
    tokens.read_common(facts);
}

/// Whether `name` can be the name of a variable.
pub fn is_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && name.len() <= MAX_NAME
}

/// Whether `name` is written the way that names of variables are, in capitals.
pub(crate) fn is_loud_name(name: &str) -> bool {
    is_name(name)
        && name.len() > 1
        && name.bytes().any(|byte| byte.is_ascii_uppercase())
        && !name.bytes().any(|byte| byte.is_ascii_lowercase())
}

const MAX_NAME: usize = 128;
