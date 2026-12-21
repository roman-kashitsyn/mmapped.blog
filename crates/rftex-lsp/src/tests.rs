use std::fs;
use std::path::PathBuf;

use lsp_types::{Location, Position, Range, Url};

use super::*;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test site")
}

fn file(name: &str) -> Url {
    Url::from_file_path(root().join(name)).unwrap()
}

fn span(line: u32, start: u32, end: u32) -> Range {
    Range::new(Position::new(line, start), Position::new(line, end))
}

#[test]
fn protocol_session() {
    let (server, client) = Connection::memory();
    let uri = file("posts/example.rftex");
    let document = json!({"uri":uri});
    let request = |id: i32, method: &str, params| {
        client
            .sender
            .send(Request::new(id.into(), method.into(), params).into())
            .unwrap();
    };
    let send = |method: &str, params| {
        client
            .sender
            .send(Notification::new(method.into(), params).into())
            .unwrap();
    };
    request(
        1,
        "initialize",
        json!({"rootUri":file(""),"capabilities":{}}),
    );
    send("initialized", json!({}));
    send(
        "textDocument/didOpen",
        json!({"textDocument":{
            "uri":uri, "languageId":"rftex", "version":1,
            "text":"\\begin{document}\r\n😀é \\nameref{bad} \\bibref{gone}\\end{document}"
        }}),
    );
    send(
        "textDocument/didChange",
        json!({
            "textDocument":{"uri":uri,"version":2},
            "contentChanges":[{"text":"\\begin{document}\n\\section{here}{T}\n😀 \\ref{here}{link}\\end{document}"}]
        }),
    );
    request(
        2,
        "textDocument/definition",
        json!({"textDocument":document,"position":Position::new(2,8)}),
    );
    request(
        3,
        "textDocument/definition",
        json!({"textDocument":document,"position":Position::new(2,14)}),
    );
    for (id, column) in [(7, 4), (8, 9), (9, 14)] {
        request(
            id,
            "textDocument/hover",
            json!({"textDocument":document,"position":Position::new(2,column)}),
        );
    }
    request(10, "textDocument/hover", json!({}));
    request(4, "textDocument/definition", json!({}));
    request(5, "unknown", json!({}));
    send("textDocument/didClose", json!({"textDocument": document}));
    request(6, "shutdown", json!(null));
    send("exit", json!(null));
    serve(server).unwrap();

    let mut messages = client.receiver.try_iter();
    let mut next = || match messages.next().unwrap() {
        Message::Response(response) => json!(response),
        Message::Notification(note) => {
            assert_eq!(note.method, "textDocument/publishDiagnostics");
            note.params
        }
        _ => panic!("unexpected request"),
    };
    let caps = &next()["result"]["capabilities"];
    assert_eq!(caps["textDocumentSync"]["change"], 1);
    assert_eq!(caps["definitionProvider"], true);
    assert_eq!(caps["hoverProvider"], true);
    assert_eq!(
        caps["completionProvider"]["triggerCharacters"],
        json!(["\\"])
    );
    let open = next();
    assert_eq!(open["version"], 1);
    let errors = open["diagnostics"].as_array().unwrap();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0]["range"], json!(span(1, 13, 16)));
    assert_eq!(errors[1]["range"], json!(span(1, 26, 30)));
    assert_eq!(next(), json!({"uri":uri,"version":2,"diagnostics":[]}));
    assert_eq!(
        next()["result"],
        json!(Location::new(uri.clone(), span(1, 9, 13)))
    );
    assert_eq!(next()["result"], json!(null));
    assert_eq!(
        next()["result"],
        json!({
            "contents":{"kind":"plaintext","value":r"A link to a label: `\ref{label}{text}`."},
            "range":span(2,3,7)
        })
    );
    assert_eq!(
        next()["result"],
        json!({
            "contents":{"kind":"plaintext","value":"T"},
            "range":span(2,8,12)
        })
    );
    assert_eq!(next()["result"], json!(null));
    assert_eq!(next()["error"]["code"], -32602);
    assert_eq!(next()["error"]["code"], -32602);
    assert_eq!(next()["error"]["code"], -32601);
    assert_eq!(next(), json!({"uri":uri,"diagnostics":[]}));
    assert_eq!(next()["id"], 6);
    assert!(messages.next().is_none());
}

#[test]
fn local_anchors_and_open_slugs() {
    let mut site = Site::new(root());
    let uri = file("posts/current.rftex");
    let target = file("notes/other.rftex");
    let text = "\\begin{document}\n\\section{a}{A}\\subsection{sub}{S}\n\\nameref{sub} \\nameref{other}\\end{document}";
    let results = site.update(uri.clone(), 1, text.into());
    assert_eq!(results[0].diagnostics.len(), 1);
    assert_eq!(
        site.definition(&uri, Position::new(2, 10)),
        Some(Location::new(uri.clone(), span(1, 26, 29)))
    );
    assert_eq!(
        site.definition(&uri, Position::new(2, 12)),
        Some(Location::new(uri.clone(), span(1, 26, 29)))
    );
    assert_eq!(hover_text(&site, &uri, 2, 10), "S");
    assert!(site.hover(&uri, Position::new(2, 24)).is_none());
    let results = site.update(
        target.clone(),
        1,
        r"\title{Unsaved note}\begin{document}\end{document}".into(),
    );
    assert_eq!(hover_text(&site, &uri, 2, 24), "Unsaved note");
    assert!(results
        .iter()
        .find(|p| p.uri == uri)
        .unwrap()
        .diagnostics
        .is_empty());
    assert_eq!(
        site.definition(&uri, Position::new(2, 24)),
        Some(Location::new(target.clone(), Range::default()))
    );
    site.close(&target);
    assert!(site.definition(&uri, Position::new(2, 24)).is_none());
    site.update(file("index.rftex"), 1, text.into());
    assert!(site
        .definition(&file("index.rftex"), Position::new(2, 10))
        .is_none());
}

#[test]
fn bibliography_overlays_and_recovery() {
    let mut site = Site::new(root());
    let uri = file("posts/example.rftex");
    let bib = file("library.bib");
    let text = r"\begin{document}\bibref[p. 1]{key} \bibref{missing}\end{document}";
    site.update(uri.clone(), 1, text.into());
    let results = site.update(
        bib.clone(),
        1,
        "@book{bad, title={Missing author}}\n😀 @misc{key, title={Title}}".into(),
    );
    assert_eq!(
        results
            .iter()
            .find(|p| p.uri == bib)
            .unwrap()
            .diagnostics
            .len(),
        1
    );
    assert!(results
        .iter()
        .find(|p| p.uri == uri)
        .unwrap()
        .diagnostics
        .is_empty());
    assert_eq!(
        site.definition(&uri, Position::new(0, 30)),
        Some(Location::new(bib.clone(), span(1, 9, 12)))
    );
    assert_eq!(hover_text(&site, &uri, 0, 30), "Title");
    site.update(
        bib.clone(),
        2,
        "@misc{key, title={Revised},author={Alice},url={https://example.org}}".into(),
    );
    assert_eq!(
        hover_text(&site, &uri, 0, 30),
        "Revised\nAlice\nhttps://example.org"
    );
    assert_eq!(site.diagnostics(Some(&uri))[0].diagnostics.len(), 1);
    site.close(&bib);
    assert_eq!(site.diagnostics(Some(&uri))[0].diagnostics.len(), 2);
}

#[test]
fn refresh_reads_disk_but_preserves_unsaved_bibliography() {
    let path = env::temp_dir().join(format!("rftex-lsp-{}", std::process::id()));
    fs::create_dir(&path).unwrap();
    fs::create_dir(path.join("posts")).unwrap();
    let post = path.join("posts/target.rftex");
    fs::write(&post, r"\title{On disk}\begin{document}\end{document}").unwrap();
    let library = path.join("library.bib");
    fs::write(&library, "@misc{disk,title={D}}").unwrap();
    let mut site = Site::new(path.clone());
    let uri = Url::from_file_path(path.join("index.rftex")).unwrap();
    let bib = Url::from_file_path(&library).unwrap();
    let text = r"\begin{document}\nameref{target} \bibref{disk}\end{document}";
    assert!(site.update(uri.clone(), 1, text.into())[0]
        .diagnostics
        .is_empty());
    assert_eq!(hover_text(&site, &uri, 0, 27), "On disk");
    fs::write(&post, r"\title{Edited}\begin{document}\end{document}").unwrap();
    assert_eq!(hover_text(&site, &uri, 0, 27), "On disk");
    site.refresh();
    assert_eq!(hover_text(&site, &uri, 0, 27), "Edited");
    site.update(bib.clone(), 1, String::new());
    fs::remove_file(post).unwrap();
    let save = Notification::new(
        "textDocument/didSave".into(),
        json!({"textDocument":{"uri":uri}}),
    );
    let results = notify(&mut site, save).unwrap();
    assert_eq!(
        results
            .iter()
            .find(|p| p.uri == uri)
            .unwrap()
            .diagnostics
            .len(),
        2
    );
    site.close(&bib);
    assert_eq!(site.diagnostics(Some(&uri))[0].diagnostics.len(), 1);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn syntax_errors_suppress_reference_checks_until_repaired() {
    let mut site = Site::new(root());
    let uri = file("posts/broken.rftex");
    let broken = "\\begin{document}\n\\begin{itemize}\\item one\\end{enumerate}\né \\b{unclosed\n\n\\nameref{unknown}\\end{document}";
    let reports = site.update(uri.clone(), 1, broken.into());
    let errors = &reports[0].diagnostics;
    assert!(errors.len() >= 2);
    assert!(errors
        .iter()
        .all(|e| !e.message.contains("unknown reference")));
    let fixed = r"\begin{document}\nameref{unknown}\end{document}";
    let reports = site.update(uri, 2, fixed.into());
    assert_eq!(reports[0].diagnostics.len(), 1);
    assert!(reports[0].diagnostics[0]
        .message
        .starts_with("unknown reference `unknown`"));
}

#[test]
fn rejected_headings_do_not_define_labels() {
    let mut site = Site::new(root());
    let uri = file("posts/invalid.rftex");
    let text = r"\begin{document}
\subsection{orphan}{Orphan}
\nameref{orphan} \nameref{extra}
\end{document}
\begin{document}\section{extra}{Extra}\end{document}";
    let reports = site.update(uri.clone(), 1, text.into());
    let errors = &reports[0].diagnostics;
    assert_eq!(
        errors
            .iter()
            .filter(|e| e.message.starts_with("unknown reference"))
            .count(),
        2
    );
    assert!(errors.iter().any(|e| e.related_information.is_some()));
    assert_eq!(site.definition(&uri, Position::new(2, 10)), None);
    assert_eq!(site.definition(&uri, Position::new(2, 27)), None);
}

#[test]
fn site_root_finds_the_enclosing_site() {
    assert_eq!(site::site_root(&root().join("posts/drafts")), root());
    assert_eq!(site::site_root(&root()), root());
}

#[test]
fn panics_become_diagnostics() {
    let error = site::guard(|| -> () { panic!("boom") }).unwrap_err();
    assert_eq!(error.message, "internal error: boom");
    assert_eq!(site::guard(|| 1).unwrap(), 1);
}

fn hover_text(site: &Site, uri: &Url, line: u32, column: u32) -> String {
    let hover = site.hover(uri, Position::new(line, column)).unwrap();
    let lsp::HoverContents::Markup(content) = hover.contents else {
        panic!("expected markup");
    };
    content.value
}

#[test]
fn hover_uses_syntax_even_in_incomplete_documents() {
    let mut site = Site::new(root());
    let uri = file("posts/edit.rftex");
    let text = r"\begin{document}
\begin{verbatim}
\title
\end{verbatim}
% \title
$\frac{1}{2}$
\pi text
\unknown
\keyword{title}
\b{unfinished";
    site.update(uri.clone(), 1, text.into());
    assert_eq!(hover_text(&site, &uri, 0, 7), "The body of the document.");
    assert_eq!(
        hover_text(&site, &uri, 3, 6),
        "Text reproduced exactly as written."
    );
    assert!(hover_text(&site, &uri, 5, 2).contains("fraction"));
    assert_eq!(hover_text(&site, &uri, 6, 0), "π");
    assert_eq!(
        site.hover(&uri, Position::new(6, 1)).unwrap().range,
        Some(span(6, 0, 3))
    );
    assert_eq!(hover_text(&site, &uri, 9, 1), "Bold text.");
    for (line, column) in [(2, 2), (4, 3), (6, 3), (7, 2), (8, 10), (10, 0)] {
        assert!(site.hover(&uri, Position::new(line, column)).is_none());
    }
}

#[test]
fn completion_offers_commands_after_a_backslash() {
    let mut site = Site::new(root());
    let uri = file("posts/complete.rftex");
    site.update(
        uri.clone(),
        1,
        "\\begin{document}\n\\ \\sec x \\\\ 😀\\fr".into(),
    );
    let complete = |line, column| site.completion(&uri, Position::new(line, column));

    let items = complete(1, 1).unwrap();
    assert!(!items.iter().any(|item| item.label == "itemize"));
    assert!(items.iter().any(|item| item.label == "code"));
    for name in ["frac", "binom", "left"] {
        let item = items.iter().find(|item| item.label == name).unwrap();
        assert_eq!(item.kind, Some(lsp::CompletionItemKind::FUNCTION));
    }
    let pi = items.iter().find(|item| item.label == "pi").unwrap();
    assert_eq!(pi.detail.as_deref(), Some("π"));
    assert_eq!(pi.kind, Some(lsp::CompletionItemKind::KEYWORD));
    let section = items.iter().find(|item| item.label == "section").unwrap();
    assert_eq!(section.kind, Some(lsp::CompletionItemKind::FUNCTION));
    let Some(lsp::CompletionTextEdit::Edit(edit)) = &section.text_edit else {
        panic!("expected a text edit");
    };
    assert_eq!(edit.range, span(1, 1, 1));

    // The edit replaces the entire name, even after non-ASCII text.
    let edit_range = |column| match &complete(1, column).unwrap()[0].text_edit {
        Some(lsp::CompletionTextEdit::Edit(edit)) => edit.range,
        _ => panic!("expected a text edit"),
    };
    assert_eq!(edit_range(5), span(1, 3, 6));
    assert_eq!(edit_range(17), span(1, 15, 17));

    // Neither plain words nor a line break start a command.
    assert!(complete(1, 7).is_none());
    assert!(complete(1, 11).is_none());
    assert!(complete(0, 0).is_none());
    assert!(site
        .completion(&file("posts/missing.rftex"), Position::new(0, 0))
        .is_none());
}

#[test]
fn completion_replaces_the_whole_control_word() {
    let mut site = Site::new(root());
    let uri = file("posts/complete.rftex");
    site.update(uri.clone(), 1, r"\section*{a}{Title}".into());
    let items = site.completion(&uri, Position::new(0, 4)).unwrap();
    let section = items.iter().find(|item| item.label == "section").unwrap();
    let Some(lsp::CompletionTextEdit::Edit(edit)) = &section.text_edit else {
        panic!("expected a text edit");
    };
    assert_eq!(edit.range, span(0, 1, 9));
    assert_eq!(edit.new_text, "section");
}
