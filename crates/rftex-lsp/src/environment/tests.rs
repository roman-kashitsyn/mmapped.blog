use super::*;

/// Returns the suggestion for the backslash that starts the only `\e ` in `src`.
fn suggested(src: &str) -> Option<String> {
    let offset = src.find("\\e ").unwrap() as u32;
    let parse = rftex_syntax::parse(src);
    missing_end(&parse.tree, src, offset).map(str::to_owned)
}

/// Closes the innermost fixable environment until none is left.
fn close_all(src: &str) -> String {
    let mut text = src.to_owned();
    loop {
        let parse = rftex_syntax::parse(&text);
        let edit = all(&parse.tree, &text)
            .filter(|env| !env.closed)
            .filter_map(|env| closing_edit(&parse.tree, &text, &env))
            .last();
        let Some((offset, insertion)) = edit else {
            assert!(parse.errors.is_empty(), "{text}\n{:?}", parse.errors);
            return text;
        };
        text.insert_str(offset as usize, &insertion);
        assert!(text.len() < src.len() + 200, "the fixes do not converge");
    }
}

#[test]
fn missing_end_names_the_innermost_environment() {
    for (src, expected) in [
        ("\\begin{document}\n\\begin{itemize}\n\\item a\n\\e \n\\end{document}", Some("itemize")),
        // The inner list takes the `\end` of the outer one.
        ("\\begin{itemize}\\item\n\\begin{itemize}\\item\n\\e \n\\end{itemize}", Some("itemize")),
        ("\\begin{itemize}\\item\\begin{enumerate}\\item\\begin{itemize}\\item \\e \\end{itemize}", Some("itemize")),
        ("\\begin{verbatim}\n\\e \n\\end{document}", Some("verbatim")),
        ("\\begin{code}\n\\e \n", Some("code")),
        ("\\begin{tabular}{l l}\na & \\e \n", Some("tabular")),
        ("\\begin{align*}\nx &= \\e \n", Some("align*")),
        ("\\begin{document}\\begin{itemize}\\item\\end{itemize}\n\\e ", Some("document")),
        // The first block takes the `\end` of the second one.
        (
            "\\begin{verbatim}\n\\e \n\\begin{verbatim}\n\\end{verbatim}",
            Some("verbatim"),
        ),
        ("\\begin{verbatim}\n\\e \n\\end{verbatim}", None),
        // The missing `\end{document}` cannot go inside the list.
        ("\\begin{document}\\begin{itemize}\\item \\e \\end{itemize}", None),
        ("\\begin{document}\\e \\end{document}", None),
        ("\\begin{document}\n% \\e \n", None),
        ("\\e \\begin{document}", None),
    ] {
        assert_eq!(suggested(src).as_deref(), expected, "{src}");
    }
}

#[test]
fn closing_edits_produce_well_formed_documents() {
    for (src, expected) in [
        (
            "\\begin{document}\n  \\begin{itemize}\n  \\item a\n\n\\end{document}\n",
            "\\begin{document}\n  \\begin{itemize}\n  \\item a\n  \\end{itemize}\n\n\\end{document}\n",
        ),
        // The list ends before the next section.
        (
            "\\begin{document}\n\\begin{itemize}\n\\item a\n\n\\section{s}{S}\ntext\n\\end{document}",
            "\\begin{document}\n\\begin{itemize}\n\\item a\n\\end{itemize}\n\n\\section{s}{S}\ntext\n\\end{document}",
        ),
        (
            "\\begin{document}\n\\section{s}{S}\ntext",
            "\\begin{document}\n\\section{s}{S}\ntext\n\\end{document}",
        ),
        (
            "\\begin{document}\n\\begin{verbatim}\nraw\n\\end{document}\n",
            "\\begin{document}\n\\begin{verbatim}\nraw\n\\end{verbatim}\n\\end{document}\n",
        ),
        (
            "\\begin{document}\n\\begin{code}[rust]\nf()\n\\end{document}",
            "\\begin{document}\n\\begin{code}[rust]\nf()\n\\end{code}\n\\end{document}",
        ),
        // The new command stays out of the comment.
        (
            "\\begin{document}\ntext % note",
            "\\begin{document}\ntext % note\n\\end{document}",
        ),
        (
            "\\begin{document}\\begin{itemize}\\item a \\end{document}",
            "\\begin{document}\\begin{itemize}\\item a\\end{itemize} \\end{document}",
        ),
        (
            "\\begin{document}\r\ntext\r\n",
            "\\begin{document}\r\ntext\n\\end{document}\r\n",
        ),
        (
            "\\begin{document}\n\\begin{itemize}\n\\item\n\\begin{enumerate}\n\\item x\n\\end{document}",
            "\\begin{document}\n\\begin{itemize}\n\\item\n\\begin{enumerate}\n\\item x\n\\end{enumerate}\n\\end{itemize}\n\\end{document}",
        ),
    ] {
        assert_eq!(close_all(src), expected);
    }
}

#[test]
fn closing_edit_keeps_the_escaped_newline_inside_the_list() {
    let src = "\\begin{document}\n  \\begin{itemize}\\item text\\\n\\end{document}";
    let parse = rftex_syntax::parse(src);
    let list = all(&parse.tree, src)
        .find(|env| env.name == "itemize")
        .unwrap();
    let (offset, insertion) = closing_edit(&parse.tree, src, &list).unwrap();
    assert_eq!(&src[offset as usize..], "\\end{document}");
    assert_eq!(insertion, "  \\end{itemize}\n");
}

#[test]
fn unclosed_verbatim_blocks_outer_fixes() {
    let src = "\\begin{document}\n\\begin{verbatim}\n\\end{document}";
    let parse = rftex_syntax::parse(src);
    let fixable: Vec<_> = all(&parse.tree, src)
        .filter(|env| closing_edit(&parse.tree, src, env).is_some())
        .map(|env| env.name)
        .collect();
    assert_eq!(fixable, ["verbatim"]);
}
