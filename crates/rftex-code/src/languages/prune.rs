//! Dropping the patterns of a query that capture nothing of use.
//!
//! A grammar's highlights query styles many kinds of tokens, and listings show
//! only a few of them.
//! The fewer patterns a query has, the faster it compiles and runs.

/// Keeps the top-level patterns of `source` that have a capture that `keep`
/// accepts.
/// The patterns stay in their order, so earlier ones still win.
pub(crate) fn prune(source: &str, keep: impl Fn(&str) -> bool) -> String {
    let mut out = String::new();
    for pattern in patterns(source) {
        if captures(pattern).any(&keep) {
            out.push_str(pattern);
            out.push('\n');
        }
    }
    out
}

/// Splits a query into its top-level patterns.
/// A pattern is a node, a list of alternatives, a string or a wildcard, with
/// the quantifiers and captures that follow it.
fn patterns(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut patterns = Vec::new();
    let mut start: Option<usize> = None;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b';' => i = line_end(bytes, i),
            b'(' | b'[' | b'"' | b'_' => {
                if let Some(start) = start {
                    patterns.push(source[start..i].trim_end());
                }
                start = Some(i);
                i = item_end(bytes, i);
            }
            _ => i += 1,
        }
    }
    if let Some(start) = start {
        patterns.push(source[start..].trim_end());
    }
    patterns
}

/// Finds where the item that starts at `i` ends.
fn item_end(bytes: &[u8], i: usize) -> usize {
    match bytes[i] {
        b'"' => string_end(bytes, i),
        b'(' | b'[' => {
            let mut depth = 0;
            let mut j = i;
            while j < bytes.len() {
                match bytes[j] {
                    b'(' | b'[' => depth += 1,
                    b')' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return j + 1;
                        }
                    }
                    b'"' => {
                        j = string_end(bytes, j);
                        continue;
                    }
                    b';' => {
                        j = line_end(bytes, j);
                        continue;
                    }
                    _ => {}
                }
                j += 1;
            }
            j
        }
        _ => i + 1,
    }
}

/// Finds the end of the string literal that starts at `i`.
fn string_end(bytes: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => j += 2,
            b'"' => return j + 1,
            _ => j += 1,
        }
    }
    j
}

fn line_end(bytes: &[u8], i: usize) -> usize {
    bytes[i..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(bytes.len(), |offset| i + offset)
}

/// Lists the names of the captures in a pattern.
fn captures(pattern: &str) -> impl Iterator<Item = &str> {
    let bytes = pattern.as_bytes();
    let mut names = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => i = string_end(bytes, i),
            b';' => i = line_end(bytes, i),
            b'@' => {
                let start = i + 1;
                i = start;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'.' | b'-'))
                {
                    i += 1;
                }
                names.push(&pattern[start..i]);
            }
            _ => i += 1,
        }
    }
    names.into_iter()
}

#[cfg(test)]
mod tests;
