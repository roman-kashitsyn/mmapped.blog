//! Parsing the text of a listing and finding the role of each piece.

use std::cell::RefCell;
use std::ops::Range;

use rftex_doc::document::HighlightRole as Role;
use tree_sitter::{Parser, Query, QueryCursor, StreamingIterator, Tree};

use crate::languages::{Capture, Language};

/// A piece of the text and its role, if it has one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Segment {
    pub(crate) range: Range<usize>,
    pub(crate) role: Option<Role>,
}

/// A capture that gives a role to a piece of the text or keeps it plain.
struct Span {
    range: Range<usize>,
    role: Option<Role>,
    /// Of two spans over the same text, the higher priority wins.
    priority: usize,
}

/// How far apart the priorities of the kinds of spans are.
const PRIORITY_STEP: usize = 1 << 20;

thread_local! {
    static PARSER: RefCell<Parser> = RefCell::new(Parser::new());
}

/// Splits `text` into segments that together cover all of it.
/// Adjacent segments have different roles.
pub(crate) fn segments(language: &Language, text: &str) -> Vec<Segment> {
    let Some(tree) = parse(language, text) else {
        return vec![Segment {
            range: 0..text.len(),
            role: None,
        }];
    };
    let mut spans = Vec::new();
    collect(
        &language.highlights,
        &language.highlight_captures,
        &tree,
        text,
        |_, pattern| PRIORITY_STEP + rank(pattern),
        &mut spans,
    );
    if let Some(roles) = &language.roles {
        collect(
            roles,
            &language.role_captures,
            &tree,
            text,
            // Plain names give way to everything else; other roles override
            // the grammar's highlights.
            |role, pattern| match role {
                Some(Role::Identifier) => rank(pattern),
                _ => 2 * PRIORITY_STEP + rank(pattern),
            },
            &mut spans,
        );
    }
    paint(text.len(), spans)
}

fn parse(language: &Language, text: &str) -> Option<Tree> {
    PARSER.with_borrow_mut(|parser| {
        parser.set_language(&language.grammar).ok()?;
        parser.parse(text, None)
    })
}

/// Ranks the patterns of a query so that earlier ones win.
fn rank(pattern: usize) -> usize {
    PRIORITY_STEP - 1 - pattern.min(PRIORITY_STEP - 1)
}

fn collect(
    query: &Query,
    captures: &[Capture],
    tree: &Tree,
    text: &str,
    priority: impl Fn(Option<Role>, usize) -> usize,
    spans: &mut Vec<Span>,
) {
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), text.as_bytes());
    while let Some(found) = matches.next() {
        for capture in found.captures() {
            let role = match captures[capture.index as usize] {
                Capture::Ignored => continue,
                Capture::Plain => None,
                Capture::Role(role) => Some(role),
            };
            let range = capture.node.byte_range();
            if range.is_empty() {
                continue;
            }
            spans.push(Span {
                range,
                role,
                priority: priority(role, found.pattern_index),
            });
        }
    }
}

/// Resolves overlapping spans into segments.
/// A comment wins over everything inside it, since the code there does not
/// run.
/// Otherwise, the inner span wins over the outer one; of two spans over the
/// same text, the one with the higher priority wins.
/// A span without a role keeps the text it wins plain.
fn paint(len: usize, mut spans: Vec<Span>) -> Vec<Segment> {
    // The spans go in the order they win, and each takes only the bytes that
    // no earlier span took.
    spans.sort_by(|a, b| {
        let comment = |span: &Span| span.role != Some(Role::Comment);
        comment(a)
            .cmp(&comment(b))
            .then(a.range.len().cmp(&b.range.len()))
            .then(b.priority.cmp(&a.priority))
    });
    let mut roles: Vec<Option<Role>> = vec![None; len];
    let mut free = Free::new(len);
    for span in spans {
        let mut offset = free.next(span.range.start);
        while offset < span.range.end {
            roles[offset] = span.role;
            free.take(offset);
            offset = free.next(offset + 1);
        }
    }
    let mut segments: Vec<Segment> = Vec::new();
    for (offset, role) in roles.into_iter().enumerate() {
        match segments.last_mut() {
            Some(last) if last.role == role => last.range.end = offset + 1,
            _ => segments.push(Segment {
                range: offset..offset + 1,
                role,
            }),
        }
    }
    segments
}

/// The bytes that no span has taken yet.
struct Free {
    /// Leads from each byte towards the first free byte at or after it; the
    /// last entry stands for the end of the text.
    next: Vec<usize>,
}

impl Free {
    fn new(len: usize) -> Free {
        Free {
            next: (0..=len).collect(),
        }
    }

    /// Finds the first free byte at or after `offset`, or the end of the
    /// text.
    fn next(&mut self, mut offset: usize) -> usize {
        while self.next[offset] != offset {
            // Halving the path keeps later searches short.
            self.next[offset] = self.next[self.next[offset]];
            offset = self.next[offset];
        }
        offset
    }

    fn take(&mut self, offset: usize) {
        self.next[offset] = offset + 1;
    }
}

#[cfg(test)]
mod tests;
