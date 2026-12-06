use super::*;

#[test]
fn every_language_builds() {
    for name in names() {
        assert!(find(&[name.to_string()]).is_some(), "{name}");
    }
}

#[test]
fn classes_select_languages() {
    let classes = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert!(find(&classes(&["good", "rust"])).is_some());
    assert!(find(&classes(&["shell"])).is_some());
    assert!(find(&classes(&["good"])).is_none());
    // Matching is exact.
    assert!(find(&classes(&["golang"])).is_none());
}

#[test]
fn highlight_captures_map_to_roles() {
    let role = |name| highlight_capture(name);
    assert_eq!(role("keyword.function"), Capture::Role(Role::Keyword));
    assert_eq!(role("string.special"), Capture::Role(Role::String));
    assert_eq!(role("comment.documentation"), Capture::Role(Role::Comment));
    assert_eq!(role("none"), Capture::Plain);
    assert_eq!(role("function"), Capture::Ignored);
    assert_eq!(role("variable"), Capture::Ignored);
}
