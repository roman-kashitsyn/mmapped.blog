//! Serves one rftex site over standard input and output.

mod environment;
mod site;
mod source;

use std::env;
use std::error::Error;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types as lsp;
use lsp_types::notification::{self, Notification as _};
use lsp_types::request::{
    CodeActionRequest, Completion, GotoDefinition, HoverRequest, Request as _, Shutdown,
};
use serde_json::json;

use site::Site;

fn main() -> Result<(), Box<dyn Error>> {
    let (connection, threads) = Connection::stdio();
    serve(connection)?;
    threads.join()?;
    Ok(())
}

fn serve(connection: Connection) -> Result<(), Box<dyn Error>> {
    let params = connection.initialize(json!({
        "textDocumentSync": {
            "openClose": true,
            "change": lsp::TextDocumentSyncKind::FULL,
            "save": true
        },
        "definitionProvider": true,
        "hoverProvider": true,
        "completionProvider": { "triggerCharacters": ["\\", "{"] },
        "codeActionProvider": { "codeActionKinds": [lsp::CodeActionKind::QUICKFIX] }
    }))?;
    let params: lsp::InitializeParams = serde_json::from_value(params)?;
    #[allow(deprecated)]
    let root = params
        .workspace_folders
        .as_ref()
        .and_then(|folders| folders.first())
        .map(|folder| &folder.uri)
        .or(params.root_uri.as_ref())
        .and_then(|uri| uri.to_file_path().ok())
        .unwrap_or(env::current_dir()?);
    // The editor may have opened a directory inside the site, such as `posts`.
    let mut site = Site::new(site::site_root(&root));

    // Keep responding to requests between shutdown and exit (LSP 3.17).
    let mut shutdown = false;
    for message in &connection.receiver {
        match message {
            Message::Request(request) => {
                let response = if shutdown {
                    Response::new_err(
                        request.id,
                        ErrorCode::InvalidRequest as i32,
                        "server has shut down".into(),
                    )
                } else if request.method == Shutdown::METHOD {
                    shutdown = true;
                    Response::new_ok(request.id, ())
                } else {
                    respond(&site, request)
                };
                connection.sender.send(response.into())?;
            }
            Message::Notification(note) => {
                if note.method == notification::Exit::METHOD {
                    return if shutdown {
                        Ok(())
                    } else {
                        Err("exit before shutdown".into())
                    };
                }
                if shutdown {
                    continue;
                }
                match notify(&mut site, note) {
                    Ok(publications) => {
                        for params in publications {
                            let note = Notification::new(
                                notification::PublishDiagnostics::METHOD.into(),
                                params,
                            );
                            connection.sender.send(note.into())?;
                        }
                    }
                    Err(err) => eprintln!("Invalid notification: {err}"),
                }
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

fn respond(site: &Site, request: Request) -> Response {
    let params = request.params;
    let result = match request.method.as_str() {
        HoverRequest::METHOD => position(params).map(|(uri, at)| json!(site.hover(&uri, at))),
        Completion::METHOD => position(params).map(|(uri, at)| json!(site.completion(&uri, at))),
        GotoDefinition::METHOD => {
            position(params).map(|(uri, at)| json!(site.definition(&uri, at)))
        }
        CodeActionRequest::METHOD => serde_json::from_value(params).map(
            |lsp::CodeActionParams {
                 text_document,
                 range,
                 context,
                 ..
             }| {
                let wanted = context.only.is_none_or(|kinds| {
                    kinds.contains(&lsp::CodeActionKind::EMPTY)
                        || kinds.contains(&lsp::CodeActionKind::QUICKFIX)
                });
                json!(wanted.then(|| site.quick_fixes(&text_document.uri, range)))
            },
        ),
        _ => {
            return Response::new_err(request.id, ErrorCode::MethodNotFound as i32, request.method)
        }
    };
    match result {
        Ok(result) => Response::new_ok(request.id, result),
        Err(err) => Response::new_err(request.id, ErrorCode::InvalidParams as i32, err.to_string()),
    }
}

/// Extracts the document and position that a request points at.
fn position(params: serde_json::Value) -> serde_json::Result<(lsp::Url, lsp::Position)> {
    let target: lsp::TextDocumentPositionParams = serde_json::from_value(params)?;
    Ok((target.text_document.uri, target.position))
}

fn notify(
    site: &mut Site,
    note: Notification,
) -> serde_json::Result<Vec<lsp::PublishDiagnosticsParams>> {
    match note.method.as_str() {
        notification::DidOpenTextDocument::METHOD => {
            let params: lsp::DidOpenTextDocumentParams = serde_json::from_value(note.params)?;
            let doc = params.text_document;
            return Ok(site.update(doc.uri, doc.version, doc.text));
        }
        notification::DidChangeTextDocument::METHOD => {
            let params: lsp::DidChangeTextDocumentParams = serde_json::from_value(note.params)?;
            let doc = params.text_document;
            let Some(change) = params.content_changes.into_iter().last() else {
                return Ok(Vec::new());
            };
            if change.range.is_some() {
                return Ok(Vec::new());
            }
            return Ok(site.update(doc.uri, doc.version, change.text));
        }
        notification::DidSaveTextDocument::METHOD => site.refresh(),
        notification::DidCloseTextDocument::METHOD => {
            let params: lsp::DidCloseTextDocumentParams = serde_json::from_value(note.params)?;
            let uri = params.text_document.uri;
            site.close(&uri);
            let mut results = site.diagnostics(None);
            results.push(lsp::PublishDiagnosticsParams::new(uri, Vec::new(), None));
            return Ok(results);
        }
        _ => return Ok(Vec::new()),
    }
    Ok(site.diagnostics(None))
}

#[cfg(test)]
mod tests;
