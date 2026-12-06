use super::*;

fn span(range: Range<usize>, role: Role, priority: usize) -> Span {
    Span {
        range,
        role: Some(role),
        priority,
    }
}

fn segment(range: Range<usize>, role: Option<Role>) -> Segment {
    Segment { range, role }
}

#[test]
fn inner_spans_win() {
    assert_eq!(
        paint(
            6,
            vec![span(2..4, Role::Identifier, 0), span(0..6, Role::String, 9)]
        ),
        [
            segment(0..2, Some(Role::String)),
            segment(2..4, Some(Role::Identifier)),
            segment(4..6, Some(Role::String)),
        ]
    );
}

#[test]
fn higher_priority_wins_over_the_same_text() {
    let spans = || {
        vec![
            span(0..2, Role::Identifier, 0),
            span(0..2, Role::Defun, 5),
            span(0..2, Role::Keyword, 3),
        ]
    };
    assert_eq!(
        paint(3, spans()),
        [segment(0..2, Some(Role::Defun)), segment(2..3, None),]
    );
    let mut reversed = spans();
    reversed.reverse();
    assert_eq!(paint(3, reversed), paint(3, spans()));
}

#[test]
fn plain_spans_clear_outer_roles() {
    let plain = Span {
        range: 2..4,
        role: None,
        priority: 0,
    };
    assert_eq!(
        paint(6, vec![plain, span(0..6, Role::String, 9)]),
        [
            segment(0..2, Some(Role::String)),
            segment(2..4, None),
            segment(4..6, Some(Role::String)),
        ]
    );
}

#[test]
fn earlier_patterns_rank_higher() {
    assert!(rank(0) > rank(1));
}

#[test]
fn comments_win_over_their_contents() {
    assert_eq!(
        paint(
            6,
            vec![span(0..6, Role::Comment, 0), span(2..4, Role::Keyword, 9)]
        ),
        [segment(0..6, Some(Role::Comment))]
    );
}

#[test]
fn deeply_nested_spans_paint_each_byte_once() {
    // Each span starts one byte later and ends one byte earlier than the one
    // around it, so painting every span in full would take quadratic time.
    let len = 200_000;
    let spans: Vec<Span> = (0..len / 2)
        .map(|depth| span(depth..len - depth, Role::String, 0))
        .collect();
    assert_eq!(paint(len, spans), [segment(0..len, Some(Role::String))]);
}
