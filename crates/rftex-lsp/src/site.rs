//! Tracks the site's reference targets and the editor's unsaved documents.

use std::any::Any;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::panic::{self, UnwindSafe};
use std::path::{Path, PathBuf};

use lsp_types::{self as lsp, Location, Position, PublishDiagnosticsParams, Range, Url};
use rftex_doc::bib::{self, Bibliography};
use rftex_doc::document::{plain_text, Block, Inline};
use rftex_doc::refs::{self, Reference, Target};
use rftex_doc::{elaborate, Analysis, Diagnostic};
use rftex_syntax::registry::{MathSig, Sym};
use rftex_syntax::{lexer, Parse, SyntaxKind, TextRange, Tree};

use crate::source::Source;

#[derive(Default)]
struct Document {
    references: Vec<Reference>,
    title: String,
    anchors: Vec<Anchor>,
    errors: Vec<Diagnostic>,
}

struct Anchor {
    range: TextRange,
    title: String,
}

impl Document {
    fn new<T>(
        src: &str,
        analysis: Analysis<T>,
        parts: impl FnOnce(&T) -> (&[Inline], &[Block]),
    ) -> Self {
        let (title, body) = analysis.doc.as_ref().map(parts).unwrap_or_default();
        let headings: Vec<_> = refs::section_headings(body).collect();
        // Match headings by name: pairing them by position would drop
        // anchors if the two lists ever disagreed.
        let anchors = analysis
            .anchors
            .into_iter()
            .map(|range| Anchor {
                range,
                title: headings
                    .iter()
                    .find(|heading| heading.anchor == range.slice(src))
                    .map(|heading| plain_text(&heading.title))
                    .unwrap_or_default(),
            })
            .collect();
        Self {
            title: plain_text(title),
            references: analysis.references,
            anchors,
            errors: analysis.diagnostics,
        }
    }
}

struct Buffer {
    version: i32,
    source: Source,
    tree: Option<Tree>,
    document: Document,
}

impl Buffer {
    fn anchor(&self, name: &str) -> Option<&Anchor> {
        self.document
            .anchors
            .iter()
            .rev()
            .find(|anchor| anchor.range.slice(&self.source.text) == name)
    }

    fn symbol(&self, offset: u32) -> Option<(TextRange, String)> {
        let tree = self.tree.as_ref()?;
        let token = tree.token_at_offset(offset)?;
        let text = tree.text(token, &self.source.text);
        let mut range = tree.range(token);
        let name = match tree.kind(token) {
            // A control word token includes the whitespace that follows it.
            SyntaxKind::ControlWord => {
                let word = text.trim_end();
                range.end = range.start + word.len() as u32;
                if !range.contains(offset) {
                    return None;
                }
                word.strip_prefix('\\')?
            }
            SyntaxKind::Atom
                if matches!(
                    tree.kind(tree.parent(token)?),
                    SyntaxKind::Begin | SyntaxKind::End
                ) =>
            {
                text
            }
            _ => return None,
        };
        Some((range, describe(Sym::from_name(name))?.to_owned()))
    }
}

/// Returns the documentation of a registered name, or the text it stands for.
fn describe(sym: Sym) -> Option<&'static str> {
    let spec = sym.spec();
    if spec.doc().is_empty() {
        spec.replacement
    } else {
        Some(spec.doc())
    }
}

pub struct Site {
    root: PathBuf,
    buffers: BTreeMap<Url, Buffer>,
    slugs: BTreeMap<String, Url>,
    library: Url,
    bibliography: Bibliography,
    keys: BTreeMap<String, Range>,
    index: refs::Index,
    /// Caches the titles of unopened documents; `None` marks an unreadable file.
    titles: RefCell<BTreeMap<Url, Option<String>>>,
}

fn slug(path: &Path) -> &str {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}

/// Finds the site that contains `dir`: the closest directory with an `index.rftex`.
pub fn site_root(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|ancestor| ancestor.join("index.rftex").is_file())
        .unwrap_or(dir)
        .to_owned()
}

/// Runs `f` and reports a panic as an error at the start of the file.
pub fn guard<T>(f: impl FnOnce() -> T + UnwindSafe) -> Result<T, Diagnostic> {
    panic::catch_unwind(f).map_err(|payload| {
        Diagnostic::new(
            TextRange::empty(0),
            format!("internal error: {}", panic_message(&*payload)),
        )
        .with_help("the analysis of this file failed; please report the bug")
    })
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("the analyzer panicked")
}

/// Elaborates a parsed document of the site rooted at `root`.
fn analyze(root: &Path, uri: &Url, text: &str, parse: &Parse) -> Document {
    let path = uri.to_file_path().unwrap_or_default();
    let name = slug(&path);
    if path.parent() == Some(&root.join("notes")) {
        let analysis = rftex_doc::analyze_parsed(text, parse, |nodes| elaborate::note(name, nodes));
        let mut doc = Document::new(text, analysis, |doc| (&doc.title, &doc.body));
        doc.errors.extend(refs::note_slug_error(name));
        doc
    } else {
        let analysis =
            rftex_doc::analyze_parsed(text, parse, |nodes| elaborate::article(name, nodes));
        let mut doc = Document::new(text, analysis, |doc| (&doc.title, &doc.body));
        if path == root.join("index.rftex") {
            doc.anchors.clear();
        }
        doc
    }
}

impl Site {
    pub fn new(root: PathBuf) -> Self {
        let library = Url::from_file_path(root.join("library.bib")).unwrap();
        let mut site = Self {
            root,
            buffers: BTreeMap::new(),
            slugs: BTreeMap::new(),
            library,
            bibliography: Bibliography::default(),
            keys: BTreeMap::new(),
            index: refs::Index::default(),
            titles: RefCell::default(),
        };
        site.refresh();
        site
    }

    pub fn update(
        &mut self,
        uri: Url,
        version: i32,
        text: String,
    ) -> Vec<PublishDiagnosticsParams> {
        let library = uri == self.library;
        let opened = !self.buffers.contains_key(&uri);
        let failed = |error| Document {
            errors: vec![error],
            ..Document::default()
        };
        let (tree, document) = if library {
            (None, Document::default())
        } else {
            // Guard parsing and elaboration separately, so that syntax-based
            // hovers keep working when only the elaborator panics.
            match guard(|| rftex_syntax::parse(&text)) {
                Ok(parse) => {
                    let root = &self.root;
                    let document =
                        guard(|| analyze(root, &uri, &text, &parse)).unwrap_or_else(failed);
                    (Some(parse.tree), document)
                }
                Err(error) => (None, failed(error)),
            }
        };
        self.buffers.insert(
            uri.clone(),
            Buffer {
                version,
                source: Source::new(text),
                tree,
                document,
            },
        );
        if library || opened {
            self.refresh();
            self.diagnostics(None)
        } else {
            self.diagnostics(Some(&uri))
        }
    }

    pub fn close(&mut self, uri: &Url) {
        self.buffers.remove(uri);
        self.refresh();
    }

    pub fn refresh(&mut self) {
        self.titles.get_mut().clear();
        self.slugs.clear();
        // Like the renderer, prefer notes when two documents share a slug.
        for dir in ["posts", "notes"] {
            let path = self.root.join(dir);
            let disk = fs::read_dir(&path)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.path());
            let open = self
                .buffers
                .keys()
                .filter_map(|uri| uri.to_file_path().ok())
                .filter(|file| file.parent() == Some(&path));
            for file in disk.chain(open) {
                if file.extension().is_some_and(|ext| ext == "rftex") {
                    if let Ok(uri) = Url::from_file_path(&file) {
                        self.slugs.insert(slug(&file).to_owned(), uri);
                    }
                }
            }
        }

        let disk;
        let source = if let Some(buffer) = self.buffers.get(&self.library) {
            Some(&buffer.source)
        } else {
            let path = self.root.join("library.bib");
            disk = match fs::read_to_string(path) {
                Ok(text) => Some(Source::new(text)),
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    Some(Source::new(String::new()))
                }
                Err(err) => {
                    eprintln!("Cannot read library.bib: {err}");
                    None
                }
            };
            disk.as_ref()
        };
        self.keys.clear();
        self.bibliography = Bibliography::default();
        if let Some(src) = source {
            self.bibliography =
                guard(|| bib::parse(&src.text)).unwrap_or_else(|error| Bibliography {
                    diagnostics: vec![error],
                    ..Bibliography::default()
                });
            for (entry, range) in self
                .bibliography
                .entries
                .iter()
                .zip(&self.bibliography.key_ranges)
            {
                self.keys.insert(entry.key().to_owned(), src.range(*range));
            }
        }
        let valid = source.is_some() && self.bibliography.diagnostics.is_empty();
        self.index = refs::Index::new(
            self.slugs.keys().cloned(),
            valid.then_some(&self.bibliography.entries),
        );
    }

    pub fn diagnostics(&self, only: Option<&Url>) -> Vec<PublishDiagnosticsParams> {
        self.buffers
            .iter()
            .filter(|(uri, _)| only.is_none_or(|target| target == *uri))
            .map(|(uri, buffer)| {
                let src = &buffer.source;
                let doc = &buffer.document;
                let mut errors = if *uri == self.library {
                    self.bibliography.diagnostics.clone()
                } else {
                    let anchors: Vec<_> = doc
                        .anchors
                        .iter()
                        .map(|anchor| anchor.range.slice(&src.text))
                        .collect();
                    let mut errors = doc.errors.clone();
                    errors.extend(self.index.check(&doc.references, &anchors));
                    errors
                };
                errors.sort_by_key(|e| (e.range.start, e.range.end));
                let diagnostics = errors.iter().map(|e| src.diagnostic(uri, e)).collect();
                PublishDiagnosticsParams::new(uri.clone(), diagnostics, Some(buffer.version))
            })
            .collect()
    }

    pub fn hover(&self, uri: &Url, position: Position) -> Option<lsp::Hover> {
        let buffer = self.buffers.get(uri)?;
        let offset = buffer.source.offset(position)?;
        // Unlike `definition`, exclude the end: a hover position names the
        // character under the mouse, not a caret between characters.
        let (range, value) = match buffer
            .document
            .references
            .iter()
            .find(|r| r.range.contains(offset))
        {
            Some(reference) => (reference.range, self.preview(buffer, reference)?),
            None => buffer.symbol(offset)?,
        };
        if value.trim().is_empty() {
            return None;
        }
        Some(lsp::Hover {
            contents: lsp::HoverContents::Markup(lsp::MarkupContent {
                kind: lsp::MarkupKind::PlainText,
                value,
            }),
            range: Some(buffer.source.range(range)),
        })
    }

    fn preview(&self, buffer: &Buffer, reference: &Reference) -> Option<String> {
        let name = &reference.name;
        match reference.target {
            Target::Bib => {
                let entry = self
                    .bibliography
                    .entries
                    .iter()
                    .rev()
                    .find(|entry| entry.key() == name)?;
                Some(
                    [Some(entry.title()), entry.author(), entry.url()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            }
            Target::Label => {
                if let Some(anchor) = buffer.anchor(name) {
                    return Some(anchor.title.clone());
                }
                let uri = self.slugs.get(name)?;
                if let Some(target) = self.buffers.get(uri) {
                    return Some(target.document.title.clone());
                }
                self.titles
                    .borrow_mut()
                    .entry(uri.clone())
                    .or_insert_with(|| self.read_title(uri))
                    .clone()
            }
        }
    }

    /// Reads the title of a document that the editor has not opened.
    fn read_title(&self, uri: &Url) -> Option<String> {
        // `slugs` holds only URLs built from file paths.
        let path = uri.to_file_path().expect("slugs hold file URLs");
        match fs::read_to_string(&path) {
            Ok(text) => {
                let parse = rftex_syntax::parse(&text);
                Some(analyze(&self.root, uri, &text, &parse).title)
            }
            Err(err) => {
                eprintln!("Cannot read {}: {err}", path.display());
                None
            }
        }
    }

    /// Lists the registered commands that the name before the cursor may start.
    pub fn completion(&self, uri: &Url, position: Position) -> Option<Vec<lsp::CompletionItem>> {
        let buffer = self.buffers.get(uri)?;
        let offset = buffer.source.offset(position)? as usize;
        let text = buffer.source.text.as_bytes();
        let start = offset
            - text[..offset]
                .iter()
                .rev()
                .take_while(|&&c| lexer::is_cmd_name_char(c))
                .count();
        // An even run of backslashes ends in `\\`, which starts no command.
        let backslashes = text[..start]
            .iter()
            .rev()
            .take_while(|&&c| c == b'\\')
            .count();
        if backslashes % 2 == 0 {
            return None;
        }
        let end = offset
            + text[offset..]
                .iter()
                .take_while(|&&c| lexer::is_cmd_name_char(c))
                .count();
        let range = buffer
            .source
            .range(TextRange::new(start as u32, end as u32));
        let items = Sym::ALL
            .iter()
            .filter(|sym| !sym.spec().environment_only)
            .map(|&sym| {
                let spec = sym.spec();
                lsp::CompletionItem {
                    label: spec.name.to_owned(),
                    kind: Some(if spec.args.is_empty() && spec.math == MathSig::Plain {
                        lsp::CompletionItemKind::KEYWORD
                    } else {
                        lsp::CompletionItemKind::FUNCTION
                    }),
                    detail: describe(sym).map(str::to_owned),
                    text_edit: Some(lsp::CompletionTextEdit::Edit(lsp::TextEdit::new(
                        range,
                        spec.name.to_owned(),
                    ))),
                    ..Default::default()
                }
            })
            .collect();
        Some(items)
    }

    pub fn definition(&self, uri: &Url, position: Position) -> Option<Location> {
        let buffer = self.buffers.get(uri)?;
        let offset = buffer.source.offset(position)?;
        let doc = &buffer.document;
        // Accept the cursor right after the name, where editors often leave it.
        let reference = doc
            .references
            .iter()
            .find(|r| r.range.start <= offset && offset <= r.range.end)?;
        let name = &reference.name;
        match reference.target {
            Target::Bib => Some(Location::new(self.library.clone(), *self.keys.get(name)?)),
            Target::Label => {
                if let Some(anchor) = buffer.anchor(name) {
                    return Some(Location::new(
                        uri.clone(),
                        buffer.source.range(anchor.range),
                    ));
                }
                Some(Location::new(
                    self.slugs.get(name)?.clone(),
                    Range::default(),
                ))
            }
        }
    }
}
