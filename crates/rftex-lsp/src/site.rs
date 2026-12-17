//! Tracks the site's reference targets and the editor's unsaved documents.

use std::collections::BTreeMap;
use std::any::Any;
use std::fs;
use std::io;
use std::panic::{self, UnwindSafe};
use std::path::{Path, PathBuf};

use lsp_types::{Location, Position, PublishDiagnosticsParams, Range, Url};
use rftex_doc::bib::{self, Bibliography};
use rftex_doc::refs::{self, Reference, Target};
use rftex_doc::{Analysis, Diagnostic};
use rftex_syntax::TextRange;

use crate::source::Source;

#[derive(Default)]
struct Document {
    references: Vec<Reference>,
    anchors: Vec<TextRange>,
    errors: Vec<Diagnostic>,
}

impl<T> From<Analysis<T>> for Document {
    fn from(analysis: Analysis<T>) -> Self {
        Self {
            references: analysis.references,
            anchors: analysis.anchors,
            errors: analysis.diagnostics,
        }
    }
}

struct Buffer {
    version: i32,
    source: Source,
    document: Document,
}

pub struct Site {
    root: PathBuf,
    buffers: BTreeMap<Url, Buffer>,
    slugs: BTreeMap<String, Url>,
    library: Url,
    bibliography: Bibliography,
    keys: BTreeMap<String, Range>,
    index: refs::Index,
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
        };
        site.refresh();
        site
    }

    fn analyze(&self, uri: &Url, text: &str) -> Document {
        let path = uri.to_file_path().unwrap_or_default();
        let name = slug(&path);
        if path.parent() == Some(&self.root.join("notes")) {
            let mut doc = Document::from(rftex_doc::analyze_note(name, text));
            doc.errors.extend(refs::note_slug_error(name));
            doc
        } else {
            let mut doc = Document::from(rftex_doc::analyze_article(name, text));
            if path == self.root.join("index.rftex") {
                doc.anchors.clear();
            }
            doc
        }
    }

    pub fn update(
        &mut self,
        uri: Url,
        version: i32,
        text: String,
    ) -> Vec<PublishDiagnosticsParams> {
        let library = uri == self.library;
        let opened = !self.buffers.contains_key(&uri);
        let document = if library {
            Document::default()
        } else {
            guard(|| self.analyze(&uri, &text)).unwrap_or_else(|error| Document {
                errors: vec![error],
                ..Document::default()
            })
        };
        self.buffers.insert(
            uri.clone(),
            Buffer {
                version,
                source: Source::new(text),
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
            self.bibliography = guard(|| bib::parse(&src.text)).unwrap_or_else(|error| {
                Bibliography {
                    diagnostics: vec![error],
                    ..Bibliography::default()
                }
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
                        .map(|range| range.slice(&src.text))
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
                if let Some(anchor) = doc
                    .anchors
                    .iter()
                    .rev()
                    .find(|span| span.slice(&buffer.source.text) == name)
                {
                    return Some(Location::new(uri.clone(), buffer.source.range(*anchor)));
                }
                Some(Location::new(
                    self.slugs.get(name)?.clone(),
                    Range::default(),
                ))
            }
        }
    }
}
