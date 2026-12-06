//! The text that the parser sees in a listing.
//!
//! The parser sees what the reader sees.
//! Plain text is code.
//! Styles and links wrap code and pass their text through.
//! Other inlines that the reader sees stand for text that keeps the code
//! around them apart: math stands for a name, and line breaks, spaces,
//! callouts, references and images for whitespace.
//! Inlines that the reader does not see, such as anchors, take no room in the
//! code.

use rftex_doc::document::Inline;

/// What an inline contributes to the text of a listing.
pub(crate) enum Part<'a> {
    Text(&'a str),
    /// An inline that passes the text of its body through.
    Wrapper(&'a [Inline]),
    /// An inline that the parser sees as the given text.
    StandIn(&'static str),
    /// An inline that contributes nothing.
    Opaque,
}

/// Tells what an inline contributes to the text of a listing.
pub(crate) fn part(inline: &Inline) -> Part<'_> {
    match inline {
        Inline::Str(text) => Part::Text(text),
        Inline::Strong(body)
        | Inline::Emph(body)
        | Inline::Italic(body)
        | Inline::Underline(body)
        | Inline::SmallCaps(body)
        | Inline::Strikethrough(body)
        | Inline::Kbd(body)
        | Inline::Sub(body)
        | Inline::Sup(body)
        | Inline::Quotation(body)
        | Inline::Cite(body)
        | Inline::Fun(body)
        | Inline::MathSpan(body)
        | Inline::Normal(body)
        | Inline::Code { body, .. }
        | Inline::Highlighted(_, body)
        | Inline::Link { body, .. }
        | Inline::Ref { body, .. } => Part::Wrapper(body),
        Inline::LineBreak => Part::StandIn("\n"),
        Inline::Math(..) => Part::StandIn("x"),
        Inline::NumericSpace
        | Inline::CircledRef(_)
        | Inline::Nameref(_)
        | Inline::Bibref { .. }
        | Inline::Image { .. } => Part::StandIn(" "),
        Inline::MarginNote { .. }
        | Inline::SideNote { .. }
        | Inline::Anchor(_)
        | Inline::HorizontalRule => Part::Opaque,
    }
}

/// Collects the text of a listing.
pub(crate) fn text(inlines: &[Inline]) -> String {
    fn collect(inlines: &[Inline], out: &mut String) {
        for inline in inlines {
            match part(inline) {
                Part::Text(text) | Part::StandIn(text) => out.push_str(text),
                Part::Wrapper(body) => collect(body, out),
                Part::Opaque => {}
            }
        }
    }
    let mut out = String::new();
    collect(inlines, &mut out);
    out
}

/// Measures the text of an inline in bytes.
pub(crate) fn width(inline: &Inline) -> usize {
    match part(inline) {
        Part::Text(text) | Part::StandIn(text) => text.len(),
        Part::Wrapper(body) => body.iter().map(width).sum(),
        Part::Opaque => 0,
    }
}

/// Rebuilds a wrapper inline around a new body.
pub(crate) fn with_body(inline: &Inline, body: Vec<Inline>) -> Inline {
    match inline {
        Inline::Strong(_) => Inline::Strong(body),
        Inline::Emph(_) => Inline::Emph(body),
        Inline::Italic(_) => Inline::Italic(body),
        Inline::Underline(_) => Inline::Underline(body),
        Inline::SmallCaps(_) => Inline::SmallCaps(body),
        Inline::Strikethrough(_) => Inline::Strikethrough(body),
        Inline::Kbd(_) => Inline::Kbd(body),
        Inline::Sub(_) => Inline::Sub(body),
        Inline::Sup(_) => Inline::Sup(body),
        Inline::Quotation(_) => Inline::Quotation(body),
        Inline::Cite(_) => Inline::Cite(body),
        Inline::Fun(_) => Inline::Fun(body),
        Inline::MathSpan(_) => Inline::MathSpan(body),
        Inline::Normal(_) => Inline::Normal(body),
        Inline::Code { classes, .. } => Inline::Code {
            classes: classes.clone(),
            body,
        },
        Inline::Highlighted(role, _) => Inline::Highlighted(*role, body),
        Inline::Link { url, .. } => Inline::Link {
            url: url.clone(),
            body,
        },
        Inline::Ref { label, .. } => Inline::Ref {
            label: label.clone(),
            body,
        },
        other => other.clone(),
    }
}
