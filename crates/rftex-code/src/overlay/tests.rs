use super::*;

use crate::flatten;

fn s(text: &str) -> Inline {
    Inline::Str(text.to_string())
}

fn hl(role: Role, body: Vec<Inline>) -> Inline {
    Inline::Highlighted(role, body)
}

fn link(body: Vec<Inline>) -> Inline {
    Inline::Link {
        url: "#x".to_string(),
        body,
    }
}

/// Overlays segments given as `(end, role)` pairs.
fn run(inlines: Vec<Inline>, ends: &[(usize, Option<Role>)]) -> Vec<Inline> {
    let text = flatten::text(&inlines);
    let mut start = 0;
    let segments: Vec<Segment> = ends
        .iter()
        .map(|&(end, role)| {
            let segment = Segment {
                range: start..end,
                role,
            };
            start = end;
            segment
        })
        .collect();
    assert_eq!(start, text.len(), "the segments must cover {text:?}");
    overlay(&inlines, &text, &segments)
}

#[test]
fn text_splits_at_segment_ends() {
    assert_eq!(
        run(
            vec![s("let x")],
            &[
                (3, Some(Role::Keyword)),
                (4, None),
                (5, Some(Role::Variable))
            ]
        ),
        [
            hl(Role::Keyword, vec![s("let")]),
            s(" "),
            hl(Role::Variable, vec![s("x")])
        ]
    );
}

#[test]
fn spans_do_not_cross_line_breaks() {
    assert_eq!(
        run(vec![s("/* a\nb */")], &[(9, Some(Role::Comment))]),
        [
            hl(Role::Comment, vec![s("/* a")]),
            s("\n"),
            hl(Role::Comment, vec![s("b */")])
        ]
    );
}

#[test]
fn a_comment_takes_a_link_with_it() {
    assert_eq!(
        run(
            vec![s("x // see "), link(vec![s("here")]), s(" now\ny")],
            &[(2, None), (17, Some(Role::Comment)), (19, None)]
        ),
        [
            s("x "),
            hl(
                Role::Comment,
                vec![s("// see "), link(vec![s("here")]), s(" now")]
            ),
            s("\ny"),
        ]
    );
}

#[test]
fn a_wrapper_with_many_roles_is_split_inside() {
    assert_eq!(
        run(
            vec![Inline::Strong(vec![s("pic: Buf")])],
            &[
                (3, Some(Role::Variable)),
                (5, None),
                (8, Some(Role::Identifier))
            ]
        ),
        [Inline::Strong(vec![
            hl(Role::Variable, vec![s("pic")]),
            s(": "),
            hl(Role::Identifier, vec![s("Buf")]),
        ])]
    );
}

#[test]
fn opaque_inlines_join_the_span_around_them() {
    assert_eq!(
        run(
            vec![s("// a"), Inline::Anchor("a".to_string()), s(" b")],
            &[(6, Some(Role::Comment))]
        ),
        [hl(
            Role::Comment,
            vec![s("// a"), Inline::Anchor("a".to_string()), s(" b")]
        )]
    );
    assert_eq!(
        run(
            vec![s("x"), Inline::Anchor("a".to_string()), s(" y")],
            &[(1, Some(Role::Identifier)), (3, None)]
        ),
        [
            hl(Role::Identifier, vec![s("x")]),
            Inline::Anchor("a".to_string()),
            s(" y"),
        ]
    );
}
