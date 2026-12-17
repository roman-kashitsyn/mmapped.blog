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
    let results = site.update(target.clone(), 1, String::new());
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
    site.update(bib.clone(), 2, "@misc{key, title={Title}}".into());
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
    fs::write(&post, "").unwrap();
    let library = path.join("library.bib");
    fs::write(&library, "@misc{disk,title={D}}").unwrap();
    let mut site = Site::new(path.clone());
    let uri = Url::from_file_path(path.join("index.rftex")).unwrap();
    let bib = Url::from_file_path(&library).unwrap();
    let text = r"\begin{document}\nameref{target} \bibref{disk}\end{document}";
    assert!(site.update(uri.clone(), 1, text.into())[0]
        .diagnostics
        .is_empty());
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
