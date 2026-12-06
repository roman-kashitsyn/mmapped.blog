//! Laying the roles of the text over the inlines of a listing.
//!
//! A role wraps the largest inlines that lie inside one segment, so a comment
//! that runs past a link keeps the link inside the comment.
//! Text is split where segments end.
//! No highlighted inline crosses a line break.

use rftex_doc::document::{HighlightRole as Role, Inline};

use crate::analyze::Segment;
use crate::flatten::{part, width, with_body, Part};

/// Gives the inlines of a listing the roles of the segments of its text.
/// `text` is the text of `inlines`, and `segments` cover all of it.
pub(crate) fn overlay(inlines: &[Inline], text: &str, segments: &[Segment]) -> Vec<Inline> {
    let layout = Layout { text, segments };
    let mut cursor = 0;
    let mut out = Vec::new();
    layout.walk(inlines, &mut cursor, &mut out);
    out
}

struct Layout<'a> {
    text: &'a str,
    segments: &'a [Segment],
}

impl Layout<'_> {
    fn walk(&self, inlines: &[Inline], cursor: &mut usize, out: &mut Vec<Inline>) {
        for inline in inlines {
            let start = *cursor;
            let end = start + width(inline);
            match part(inline) {
                Part::Text(_) => self.split(start, end, out),
                Part::StandIn(_) => push(
                    out,
                    wrap(self.uniform(start, end).flatten(), inline.clone()),
                ),
                Part::Opaque => push(out, inline.clone()),
                Part::Wrapper(body) => match self.uniform(start, end) {
                    Some(role) => push(out, wrap(role, inline.clone())),
                    None => {
                        let mut inner = Vec::new();
                        let mut inner_cursor = start;
                        self.walk(body, &mut inner_cursor, &mut inner);
                        push(out, with_body(inline, inner));
                    }
                },
            }
            *cursor = end;
        }
    }

    /// Finds the role of all of `start..end` if it has one role and stays on
    /// one line.
    /// `Some(None)` means the text has no role.
    fn uniform(&self, start: usize, end: usize) -> Option<Option<Role>> {
        if start == end {
            return Some(None);
        }
        if self.text[start..end].contains('\n') {
            return None;
        }
        let segment = self.segment_at(start)?;
        (segment.range.end >= end).then_some(segment.role)
    }

    fn segment_at(&self, offset: usize) -> Option<&Segment> {
        let index = self
            .segments
            .partition_point(|segment| segment.range.end <= offset);
        self.segments.get(index)
    }

    /// Splits the text in `start..end` at segment ends and line breaks.
    fn split(&self, start: usize, end: usize, out: &mut Vec<Inline>) {
        let mut offset = start;
        while offset < end {
            if self.text[offset..end].starts_with('\n') {
                push(out, Inline::Str("\n".to_string()));
                offset += 1;
                continue;
            }
            let (segment_end, role) = match self.segment_at(offset) {
                Some(segment) => (segment.range.end.min(end), segment.role),
                None => (end, None),
            };
            // Searching only the segment keeps long lines linear.
            let stop = self.text[offset..segment_end]
                .find('\n')
                .map_or(segment_end, |index| offset + index);
            push(
                out,
                wrap(role, Inline::Str(self.text[offset..stop].to_string())),
            );
            offset = stop;
        }
    }
}

fn wrap(role: Option<Role>, inline: Inline) -> Inline {
    match role {
        Some(role) => Inline::Highlighted(role, vec![inline]),
        None => inline,
    }
}

fn is_opaque(inline: &Inline) -> bool {
    matches!(part(inline), Part::Opaque)
}

/// Appends an inline, joining it with the inlines before it where it can.
/// Opaque inlines between two spans of the same role join the span.
fn push(out: &mut Vec<Inline>, inline: Inline) {
    match inline {
        Inline::Str(text) => {
            if let Some(Inline::Str(last)) = out.last_mut() {
                last.push_str(&text);
            } else {
                out.push(Inline::Str(text));
            }
        }
        Inline::Highlighted(role, body) => {
            let opaque = out
                .iter()
                .rev()
                .take_while(|inline| is_opaque(inline))
                .count();
            let span = out.len().checked_sub(opaque + 1);
            match span.map(|index| &out[index]) {
                Some(Inline::Highlighted(last_role, _)) if *last_role == role => {
                    let between: Vec<Inline> = out.drain(out.len() - opaque..).collect();
                    let Some(Inline::Highlighted(_, last_body)) = out.last_mut() else {
                        unreachable!("the span is the last inline once the rest is gone");
                    };
                    extend(last_body, between);
                    extend(last_body, body);
                }
                _ => out.push(Inline::Highlighted(role, body)),
            }
        }
        inline => out.push(inline),
    }
}

/// Appends inlines to a body, joining adjacent text.
fn extend(body: &mut Vec<Inline>, inlines: Vec<Inline>) {
    for inline in inlines {
        match (body.last_mut(), inline) {
            (Some(Inline::Str(last)), Inline::Str(text)) => last.push_str(&text),
            (_, inline) => body.push(inline),
        }
    }
}

#[cfg(test)]
mod tests;
