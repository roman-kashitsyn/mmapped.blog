//! Finds the environments of a document and works out how to close them.

use rftex_syntax::{NodeId, SyntaxKind, TextRange, Tree};

/// An environment with a name, such as `\begin{itemize}...\end{itemize}`.
pub struct Environment<'a> {
    node: NodeId,
    pub name: &'a str,
    pub range: TextRange,
    /// The range of the `\begin` token, where the parser reports a missing `\end`.
    pub begin: TextRange,
    pub closed: bool,
}

/// Lists the named environments in source order, outer before inner.
pub fn all<'a>(tree: &'a Tree, src: &'a str) -> impl Iterator<Item = Environment<'a>> {
    tree.descendants(tree.root())
        .filter_map(|node| resolve(tree, src, node))
}

fn resolve<'a>(tree: &Tree, src: &'a str, node: NodeId) -> Option<Environment<'a>> {
    if tree.kind(node) != SyntaxKind::Environment {
        return None;
    }
    let begin = tree.child(node, SyntaxKind::Begin)?;
    Some(Environment {
        node,
        name: tree.text(tree.child(begin, SyntaxKind::Atom)?, src),
        range: tree.range(node),
        begin: tree.range(tree.child(begin, SyntaxKind::ControlWord)?),
        closed: tree.child(node, SyntaxKind::End).is_some(),
    })
}

/// Lists the environments that are open right before `offset`, innermost first.
pub fn enclosing<'a>(tree: &'a Tree, src: &'a str, offset: u32) -> Vec<Environment<'a>> {
    let mut envs: Vec<_> = all(tree, src)
        .filter(|env| {
            // An unclosed environment is still open where the parser gave up on it.
            env.range.start < offset
                && (offset < env.range.end || !env.closed && offset == env.range.end)
        })
        .collect();
    envs.reverse();
    envs
}

/// Returns the name of the environment that lacks an `\end` at `offset`.
pub fn missing_end<'a>(tree: &'a Tree, src: &'a str, offset: u32) -> Option<&'a str> {
    let token = tree.token_at_offset(offset)?;
    if tree.kind(token) == SyntaxKind::Comment {
        return None;
    }
    let envs = enclosing(tree, src, offset);
    // Only the innermost environment can end here.
    // It may have taken the `\end` of an outer environment with the same name,
    // in which case the parser reports the outer one.
    let inner = envs.first()?;
    let name = inner.name;
    // An unclosed `verbatim` runs up to the `\end` of the next one.
    let runs_on = name == "verbatim"
        && src[offset as usize..inner.range.end as usize].contains("\\begin{verbatim}");
    (runs_on || envs.iter().any(|env| !env.closed && env.name == name)).then_some(name)
}

/// Returns the offset and the text of an insertion that closes `env`.
pub fn closing_edit(tree: &Tree, src: &str, env: &Environment) -> Option<(u32, String)> {
    // An unclosed `verbatim` hides the rest of the file, including any `\end`
    // of the outer environments, so it needs fixing first.
    let hidden = tree.descendants(env.node).any(|node| {
        node != env.node
            && resolve(tree, src, node)
                .is_some_and(|inner| inner.name == "verbatim" && !inner.closed)
    });
    if hidden {
        return None;
    }

    let start = tree.range(tree.child(env.node, SyntaxKind::Begin)?).end as usize;
    let limit = body_limit(tree, src, env, start);
    let mut offset = start + src[start..limit].trim_end().len();
    let line_end = src[offset..].find('\n').map_or(src.len(), |n| offset + n);
    let command = format!("\\end{{{}}}", env.name);
    let rest = &src[offset..line_end];
    if !rest.trim().is_empty() {
        return Some((offset as u32, command));
    }
    // Keep trailing spaces before the insertion: one may belong to an escape.
    offset += rest.trim_end_matches('\r').len();
    let line_start = src[..env.range.start as usize]
        .rfind('\n')
        .map_or(0, |n| n + 1);
    let line = &src[line_start..];
    let indent = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    // Insert after an escaped newline so the edit leaves the escape intact.
    if let Some(token) = tree.token_at_offset(offset as u32) {
        if tree.kind(token) == SyntaxKind::Escape && tree.text(token, src) == "\\\n" {
            let end = tree.range(token).end;
            let newline = if end as usize == src.len() { "" } else { "\n" };
            return Some((end, format!("{indent}{command}{newline}")));
        }
    }
    Some((offset as u32, format!("\n{indent}{command}")))
}

/// Estimates where the body of an unclosed environment should end.
fn body_limit(tree: &Tree, src: &str, env: &Environment, start: usize) -> usize {
    let end = env.range.end as usize;
    match env.name {
        // Sections belong to the document.
        "document" => end,
        // The parser takes everything up to the end of the file for the body.
        "verbatim" => tree
            .ancestors(env.node)
            .filter_map(|node| resolve(tree, src, node))
            .filter_map(|outer| src[start..end].find(&format!("\\end{{{}}}", outer.name)))
            .min()
            .map_or(end, |n| start + n),
        // A section cannot sit inside any other environment.
        _ => tree
            .descendants(env.node)
            .find(|&node| is_section(tree, src, node) && is_exposed(tree, node, env.node))
            .map_or(end, |node| tree.range(node).start as usize),
    }
}

fn is_section(tree: &Tree, src: &str, node: NodeId) -> bool {
    tree.kind(node) == SyntaxKind::Command
        && tree
            .child(node, SyntaxKind::ControlWord)
            .is_some_and(|word| {
                matches!(
                    tree.text(word, src).trim_end(),
                    "\\section" | "\\section*" | "\\subsection"
                )
            })
}

/// Checks that no complete construct separates `node` from its ancestor `env`.
fn is_exposed(tree: &Tree, node: NodeId, env: NodeId) -> bool {
    tree.ancestors(node)
        .take_while(|&outer| outer != env)
        .all(|outer| match tree.kind(outer) {
            SyntaxKind::Row | SyntaxKind::Cell => true,
            SyntaxKind::Environment => tree.child(outer, SyntaxKind::End).is_none(),
            _ => false,
        })
}

#[cfg(test)]
mod tests;
