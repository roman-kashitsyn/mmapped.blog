//! The languages that listings can be highlighted in.
//!
//! A language is a tree-sitter grammar with two queries.
//! The grammar's own highlights query finds keywords, strings and comments.
//! An optional roles query from this crate (`queries/<language>/roles.scm`)
//! finds definitions and other names, and corrects the highlights where the
//! two disagree.
//! In both queries, the `@none` capture keeps the text plain.

use std::sync::OnceLock;

mod prune;

use rftex_doc::document::HighlightRole as Role;
use tree_sitter::Query;

/// A language that listings can be highlighted in.
pub(crate) struct Language {
    pub(crate) grammar: tree_sitter::Language,
    pub(crate) highlights: Query,
    /// What each capture of [`Language::highlights`] does.
    pub(crate) highlight_captures: Vec<Capture>,
    pub(crate) roles: Option<Query>,
    /// What each capture of [`Language::roles`] does.
    pub(crate) role_captures: Vec<Capture>,
}

/// What a capture does to the text it covers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Capture {
    /// Does nothing: the capture serves only the query's predicates or styles
    /// what listings don't show.
    Ignored,
    /// Keeps the text plain, even inside a node that has a role.
    Plain,
    /// Gives the text a role.
    Role(Role),
}

/// What it takes to build a [`Language`].
struct Entry {
    /// The classes that select the language, the first being its name.
    classes: &'static [&'static str],
    grammar: fn() -> tree_sitter::Language,
    highlights: fn() -> String,
    roles: Option<&'static str>,
    cell: OnceLock<Language>,
}

macro_rules! entry {
    ($classes:expr, $grammar:expr, $highlights:expr, $roles:expr) => {
        Entry {
            classes: $classes,
            grammar: || $grammar.into(),
            highlights: || $highlights.to_string(),
            roles: $roles,
            cell: OnceLock::new(),
        }
    };
}

static ENTRIES: [Entry; 13] = [
    entry!(
        &["bash", "shell", "sh"],
        tree_sitter_bash::LANGUAGE,
        tree_sitter_bash::HIGHLIGHT_QUERY,
        None
    ),
    entry!(
        &["c"],
        tree_sitter_c::LANGUAGE,
        tree_sitter_c::HIGHLIGHT_QUERY,
        Some(include_str!("../queries/c/roles.scm"))
    ),
    // The C++ highlights extend the C ones.
    entry!(
        &["cpp", "c++"],
        tree_sitter_cpp::LANGUAGE,
        format!(
            "{}\n{}",
            tree_sitter_c::HIGHLIGHT_QUERY,
            tree_sitter_cpp::HIGHLIGHT_QUERY
        ),
        Some(include_str!("../queries/cpp/roles.scm"))
    ),
    entry!(
        &["fsharp"],
        tree_sitter_fsharp::LANGUAGE_FSHARP,
        tree_sitter_fsharp::HIGHLIGHTS_QUERY,
        Some(include_str!("../queries/fsharp/roles.scm"))
    ),
    entry!(
        &["go"],
        tree_sitter_go::LANGUAGE,
        tree_sitter_go::HIGHLIGHTS_QUERY,
        Some(include_str!("../queries/go/roles.scm"))
    ),
    entry!(
        &["haskell"],
        tree_sitter_haskell::LANGUAGE,
        tree_sitter_haskell::HIGHLIGHTS_QUERY,
        Some(include_str!("../queries/haskell/roles.scm"))
    ),
    entry!(
        &["json"],
        tree_sitter_json::LANGUAGE,
        tree_sitter_json::HIGHLIGHTS_QUERY,
        None
    ),
    entry!(
        &["ocaml"],
        tree_sitter_ocaml::LANGUAGE_OCAML,
        tree_sitter_ocaml::HIGHLIGHTS_QUERY,
        Some(include_str!("../queries/ocaml/roles.scm"))
    ),
    entry!(
        &["python"],
        tree_sitter_python::LANGUAGE,
        tree_sitter_python::HIGHLIGHTS_QUERY,
        Some(include_str!("../queries/python/roles.scm"))
    ),
    entry!(
        &["rust"],
        tree_sitter_rust::LANGUAGE,
        tree_sitter_rust::HIGHLIGHTS_QUERY,
        Some(include_str!("../queries/rust/roles.scm"))
    ),
    entry!(
        &["scala"],
        tree_sitter_scala::LANGUAGE,
        tree_sitter_scala::HIGHLIGHTS_QUERY,
        None
    ),
    entry!(
        &["scheme"],
        tree_sitter_scheme::LANGUAGE,
        tree_sitter_scheme::HIGHLIGHTS_QUERY,
        None
    ),
    entry!(
        &["toml"],
        tree_sitter_toml_ng::LANGUAGE,
        tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
        None
    ),
];

/// Finds the language that one of `classes` names.
pub(crate) fn find(classes: &[String]) -> Option<&'static Language> {
    let entry = ENTRIES.iter().find(|entry| {
        classes
            .iter()
            .any(|class| entry.classes.contains(&class.as_str()))
    })?;
    Some(entry.cell.get_or_init(|| build(entry)))
}

/// Lists the names of all languages.
#[cfg(test)]
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    ENTRIES.iter().map(|entry| entry.classes[0])
}

fn build(entry: &Entry) -> Language {
    let name = entry.classes[0];
    let grammar = (entry.grammar)();
    // The queries come with the crate, so a broken one is a bug that the
    // tests catch.
    // Patterns that capture no role would only cost time.
    let source = prune::prune(&(entry.highlights)(), |capture| {
        highlight_capture(capture) != Capture::Ignored
    });
    let highlights = Query::new(&grammar, &source)
        .unwrap_or_else(|err| panic!("the {name} highlights query is broken: {err}"));
    let roles = entry.roles.map(|source| {
        Query::new(&grammar, source)
            .unwrap_or_else(|err| panic!("the {name} roles query is broken: {err}"))
    });
    Language {
        highlight_captures: highlights
            .capture_names()
            .iter()
            .map(|name| highlight_capture(name))
            .collect(),
        role_captures: roles
            .iter()
            .flat_map(|query| query.capture_names())
            .map(|name| role_capture(name))
            .collect(),
        grammar,
        highlights,
        roles,
    }
}

/// Interprets a capture of a grammar's highlights query.
fn highlight_capture(capture: &str) -> Capture {
    let head = capture.split('.').next().unwrap_or_default();
    match head {
        "keyword" | "conditional" | "repeat" | "include" | "exception" => {
            Capture::Role(Role::Keyword)
        }
        "string" | "character" => Capture::Role(Role::String),
        "comment" => Capture::Role(Role::Comment),
        "none" => Capture::Plain,
        _ => Capture::Ignored,
    }
}

/// Interprets a capture of a roles query.
fn role_capture(capture: &str) -> Capture {
    match capture {
        "keyword" => Capture::Role(Role::Keyword),
        "string" => Capture::Role(Role::String),
        "comment" => Capture::Role(Role::Comment),
        "defun" => Capture::Role(Role::Defun),
        "typedef" => Capture::Role(Role::Typedef),
        "variable" => Capture::Role(Role::Variable),
        "identifier" => Capture::Role(Role::Identifier),
        "none" => Capture::Plain,
        _ => Capture::Ignored,
    }
}

#[cfg(test)]
mod tests;
