use lsp_types::{self as lsp, Position, Range, Url};
use rftex_doc::{Diagnostic, LineIndex};
use rftex_syntax::TextRange;

pub struct Source {
    pub text: String,
    lines: LineIndex,
}

impl Source {
    pub fn new(text: String) -> Self {
        Self {
            lines: LineIndex::new(&text),
            text,
        }
    }

    fn position(&self, offset: u32) -> Position {
        let line = self.lines.line_col(&self.text, offset).line;
        let start = self.lines.line_range(line).unwrap().start;
        let prefix = &self.text[start as usize..offset as usize];
        Position::new(
            line - 1,
            prefix.trim_end_matches('\r').encode_utf16().count() as u32,
        )
    }

    pub fn range(&self, span: TextRange) -> Range {
        Range::new(self.position(span.start), self.position(span.end))
    }

    pub fn offset(&self, position: Position) -> Option<u32> {
        let line = self.lines.line_range(position.line.checked_add(1)?)?;
        let text = line.slice(&self.text).trim_end_matches('\r');
        let mut column = 0;
        for (byte, ch) in text.char_indices() {
            if column >= position.character {
                return (column == position.character).then_some(line.start + byte as u32);
            }
            column += ch.len_utf16() as u32;
        }
        Some(line.start + text.len() as u32)
    }

    pub fn diagnostic(&self, uri: &Url, error: &Diagnostic) -> lsp::Diagnostic {
        let mut message = error.message.clone();
        if !error.label.is_empty() {
            message.push('\n');
            message.push_str(&error.label);
        }
        if let Some(help) = &error.help {
            message.push_str("\nHelp: ");
            message.push_str(help);
        }
        let related = error
            .related
            .iter()
            .map(|note| lsp::DiagnosticRelatedInformation {
                location: lsp::Location::new(uri.clone(), self.range(note.range)),
                message: note.message.clone(),
            });
        lsp::Diagnostic {
            range: self.range(error.range),
            severity: Some(lsp::DiagnosticSeverity::ERROR),
            source: Some("rftex".into()),
            message,
            related_information: (!error.related.is_empty()).then(|| related.collect()),
            ..Default::default()
        }
    }
}
