//! Access to the files of a LaTeX project, and `\input`/`\include` expansion.
//!
//! Source archives are untrusted: paths are normalized relative to the project root,
//! and absolute paths or `..` components are refused.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use super::LatexWarning;
use super::scan::{command_name, group};

const MAX_INCLUDE_DEPTH: usize = 16;

/// Read access to the files of a LaTeX project, by relative path with `/` separators.
pub trait SourceFiles {
    /// The file's text, or `None` if it does not exist.
    fn read(&self, path: &str) -> Option<String>;

    /// Whether the file exists. Used for figure files, which are not read.
    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some()
    }
}

impl SourceFiles for HashMap<String, String> {
    fn read(&self, path: &str) -> Option<String> {
        self.get(path).cloned()
    }
}

impl SourceFiles for BTreeMap<String, String> {
    fn read(&self, path: &str) -> Option<String> {
        self.get(path).cloned()
    }
}

/// A LaTeX project extracted into a directory.
#[derive(Debug, Clone)]
pub struct DirSource {
    root: PathBuf,
}

impl DirSource {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Full path of a project file, or `None` if `path` leaves the project.
    fn locate(&self, path: &str) -> Option<PathBuf> {
        Some(
            normalize("", path)?
                .split('/')
                .fold(self.root.clone(), |acc, part| acc.join(part)),
        )
    }
}

impl SourceFiles for DirSource {
    fn read(&self, path: &str) -> Option<String> {
        let bytes = std::fs::read(self.locate(path)?).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn exists(&self, path: &str) -> bool {
        self.locate(path).is_some_and(|full| full.is_file())
    }
}

/// Joins `path` onto `base_dir` and normalizes it. Returns `None` for absolute paths
/// or paths escaping the project root.
pub(crate) fn normalize(base_dir: &str, path: &str) -> Option<String> {
    let path = path.trim().replace('\\', "/");
    if path.starts_with('/') || path.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in base_dir.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => return None,
            p => parts.push(p),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Directory part of a normalized path (`a/b.tex` → `a`).
pub(crate) fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

/// Removes `%` comments (outside verbatim-like environments). A comment also
/// removes its line break, as in TeX.
pub(crate) fn strip_comments(s: &str) -> String {
    const VERBATIM: &[&str] = &["verbatim", "Verbatim", "lstlisting", "minted", "comment"];
    let mut out = String::with_capacity(s.len());
    let mut in_verbatim: Option<String> = None;
    for line in s.split_inclusive('\n') {
        if let Some(env) = &in_verbatim {
            if line.contains(&format!("\\end{{{env}}}")) {
                in_verbatim = None;
            }
            out.push_str(line);
            continue;
        }
        if let Some(env) = VERBATIM
            .iter()
            .find(|env| line.contains(&format!("\\begin{{{env}}}")))
        {
            if !line.contains(&format!("\\end{{{env}}}")) {
                in_verbatim = Some((*env).to_owned());
            }
            out.push_str(line);
            continue;
        }
        match comment_start(line) {
            Some(i) => out.push_str(&line[..i]),
            None => out.push_str(line),
        }
    }
    out
}

/// Byte offset of the first `%` starting a comment, skipping `\%` and the
/// content of `\verb|…|` / `\lstinline|…|`.
fn comment_start(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                let (name, after) = command_name(line, i + 1);
                if matches!(name, "verb" | "lstinline") {
                    let p = super::scan::skip_star(line, after);
                    if let Some(d) = line[p..]
                        .chars()
                        .next()
                        .filter(|c| !c.is_alphabetic() && *c != '{' && *c != '[')
                    {
                        let start = p + d.len_utf8();
                        i = line[start..]
                            .find(d)
                            .map_or(line.len(), |r| start + r + d.len_utf8());
                        continue;
                    }
                }
                // Skip the escaped character (handles `\%`).
                i = after.max(i + 2).min(bytes.len());
                continue;
            }
            b'%' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// Removes `\iffalse … \fi` blocks and `comment` environments.
pub(crate) fn strip_disabled(s: &str) -> String {
    let mut out = s.to_owned();
    while let Some(start) = out.find("\\iffalse") {
        let Some(rel) = find_fi(&out[start + 8..]) else {
            out.truncate(start);
            break;
        };
        out.replace_range(start..start + 8 + rel + 3, "");
    }
    while let Some(start) = out.find("\\begin{comment}") {
        match out[start..].find("\\end{comment}") {
            Some(rel) => out.replace_range(start..start + rel + "\\end{comment}".len(), ""),
            None => {
                out.truncate(start);
                break;
            }
        }
    }
    out
}

/// Finds the `\fi` closing an `\iffalse`, skipping nested `\if…` / `\fi` pairs.
fn find_fi(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut i = 0;
    while let Some(rel) = s[i..].find('\\') {
        let at = i + rel;
        let (name, after) = command_name(s, at + 1);
        if name == "fi" {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
        } else if name.starts_with("if") && name.len() > 2 {
            depth += 1;
        }
        i = after.max(at + 1);
    }
    None
}

/// Reads `path` and recursively expands `\input`/`\include`, stripping comments.
pub(crate) fn expand(
    files: &dyn SourceFiles,
    path: &str,
    warnings: &mut Vec<LatexWarning>,
) -> Option<String> {
    let text = files.read(path)?;
    let mut stack = vec![path.to_owned()];
    Some(expand_text(
        files,
        &strip_comments(&text),
        parent(path),
        &mut stack,
        warnings,
    ))
}

fn expand_text(
    files: &dyn SourceFiles,
    text: &str,
    base_dir: &str,
    stack: &mut Vec<String>,
    warnings: &mut Vec<LatexWarning>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while let Some(rel) = text[pos..].find('\\') {
        let at = pos + rel;
        let (name, after) = command_name(text, at + 1);
        if !matches!(name, "input" | "include" | "subfile") {
            out.push_str(&text[pos..after]);
            pos = after;
            continue;
        }
        out.push_str(&text[pos..at]);
        let (arg, end) = match group(text, after) {
            Some(g) => (g.text(text).trim().to_owned(), g.end),
            None => {
                // TeX primitive form: `\input file`
                let start = after + text[after..].len() - text[after..].trim_start().len();
                let len = text[start..]
                    .find(|c: char| c.is_whitespace())
                    .unwrap_or(text.len() - start);
                (text[start..start + len].to_owned(), start + len)
            }
        };
        pos = end;
        if arg.is_empty() {
            continue;
        }
        out.push_str(&include(files, &arg, base_dir, stack, warnings));
        out.push('\n');
    }
    out.push_str(&text[pos..]);
    out
}

fn include(
    files: &dyn SourceFiles,
    arg: &str,
    base_dir: &str,
    stack: &mut Vec<String>,
    warnings: &mut Vec<LatexWarning>,
) -> String {
    let Some(path) = normalize(base_dir, arg) else {
        warnings.push(LatexWarning::UnsafePath {
            path: arg.to_owned(),
        });
        return String::new();
    };
    let candidates = if path.ends_with(".tex") {
        vec![path.clone()]
    } else {
        vec![format!("{path}.tex"), path.clone()]
    };
    let Some((found, text)) = candidates
        .into_iter()
        .find_map(|p| files.read(&p).map(|t| (p, t)))
    else {
        warnings.push(LatexWarning::MissingInput { path });
        return String::new();
    };
    if stack.contains(&found) {
        warnings.push(LatexWarning::IncludeCycle { path: found });
        return String::new();
    }
    if stack.len() >= MAX_INCLUDE_DEPTH {
        warnings.push(LatexWarning::IncludeTooDeep { path: found });
        return String::new();
    }
    stack.push(found.clone());
    // LaTeX resolves nested inputs relative to the main file's directory.
    let expanded = expand_text(files, &strip_comments(&text), base_dir, stack, warnings);
    stack.pop();
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_refuses_escapes() {
        assert_eq!(normalize("", "a/./b"), Some("a/b".into()));
        assert_eq!(normalize("sub", "x.tex"), Some("sub/x.tex".into()));
        assert_eq!(normalize("", "../etc/passwd"), None);
        assert_eq!(normalize("", "/etc/passwd"), None);
        assert_eq!(normalize("", "C:/x"), None);
        assert_eq!(normalize("", r"a\b"), Some("a/b".into()));
    }

    #[test]
    fn comments_are_stripped_with_their_line_break() {
        assert_eq!(strip_comments("a % note\nb 50\\% c\n"), "a b 50\\% c\n");
    }

    #[test]
    fn percent_inside_verb_is_not_a_comment() {
        assert_eq!(strip_comments("\\verb|a%b| c % x\n"), "\\verb|a%b| c ");
    }

    #[test]
    fn comments_inside_verbatim_are_kept() {
        let s = "\\begin{verbatim}\nx = 1 % keep\n\\end{verbatim}\n";
        assert_eq!(strip_comments(s), s);
    }

    #[test]
    fn iffalse_blocks_are_removed() {
        assert_eq!(
            strip_disabled("a \\iffalse b \\ifx c \\fi d \\fi e"),
            "a  e"
        );
    }
}
