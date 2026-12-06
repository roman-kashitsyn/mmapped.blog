//! Code listings of rftex documents.
//!
//! This crate highlights the listings of a document with tree-sitter
//! grammars.
//! A listing is a list of inlines, not plain text: it may hold links, anchors
//! and styled text.
//! The parser sees the text that the reader sees, and the roles it finds are
//! laid over the inlines, which survive unchanged.
//! Malformed code is never an error: the parts the grammar cannot make sense
//! of stay plain.
//!
//! The entry point is [`highlight`].

use rftex_doc::document::Inline;

mod analyze;
mod flatten;
mod languages;
mod overlay;

/// Highlights a listing whose classes name a supported language.
/// Returns `None` for listings in other languages.
pub fn highlight(classes: &[String], body: &[Inline]) -> Option<Vec<Inline>> {
    let language = languages::find(classes)?;
    let text = flatten::text(body);
    let segments = analyze::segments(language, &text);
    Some(overlay::overlay(body, &text, &segments))
}

#[cfg(test)]
mod tests;
