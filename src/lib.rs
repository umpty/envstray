#![forbid(unsafe_code)]

//! Compares the environment variables that code uses with the ones that env
//! files, Docker Compose files and CI workflows define.
//!
//! [`project::Project`] reads a directory, [`check::check`] decides what is
//! wrong, and only [`cli`] prints. No type in here holds the value of a
//! variable, so none can be shown by mistake.

pub mod check;
pub mod cli;
mod config;
pub mod env_file;
pub mod example;
mod file;
mod kind;
mod known;
mod lexer;
mod parallel;
pub mod pattern;
pub mod problem;
pub mod project;
pub mod read;
mod report;
mod shell;
pub mod source;
mod walk;
mod yaml;
