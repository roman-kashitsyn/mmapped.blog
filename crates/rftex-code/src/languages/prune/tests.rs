use super::*;

fn keep(capture: &str) -> bool {
    capture.starts_with("keyword")
}

#[test]
fn keeps_patterns_with_wanted_captures() {
    let source = r#"
; A comment with (parens) and @keyword.
(identifier) @variable
"if" @keyword
[
  "for"
  "while" ; loops
] @keyword.repeat
((identifier) @constant
  (#match? @constant "^[A-Z]"))
((identifier) @keyword (#eq? @keyword "self"))
(string "\")" @punctuation) @string
(_ (comment)+ @comment) _ @keyword
"#;
    assert_eq!(
        prune(source, keep),
        "\"if\" @keyword\n\
         [\n  \"for\"\n  \"while\" ; loops\n] @keyword.repeat\n\
         ((identifier) @keyword (#eq? @keyword \"self\"))\n\
         _ @keyword\n"
    );
}

#[test]
fn splits_patterns_without_separators() {
    assert_eq!(patterns("(a) @x(b)@y \"c\""), ["(a) @x", "(b)@y", "\"c\""]);
}
