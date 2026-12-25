//! Access to the files of a LaTeX project, and `\input`/`\include` expansion.
//!
//! Source archives are untrusted: paths are normalized relative to the project root,
//! and absolute paths or `..` components are refused.

use std::collections::{BTreeMap, BTreeSet, HashMap};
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
pub fn strip_comments(s: &str) -> String {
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

/// A file's text with what TeX ignores blanked out: `%` comments (with their line break),
/// `\iffalse … \fi` and `comment` environments become spaces, so every byte offset is
/// the same as in the file. The same parts [`strip_comments`] and [`strip_disabled`] remove.
#[derive(Debug, Clone)]
pub(crate) struct Masked {
    pub text: String,
    /// Blanked byte ranges, sorted and disjoint.
    hidden: Vec<(usize, usize)>,
}

impl Masked {
    pub fn new(s: &str) -> Self {
        let mut hidden = comment_ranges(s);
        let blanked = blank(s, &hidden);
        hidden.extend(disabled_ranges(&blanked));
        hidden.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(hidden.len());
        for (a, b) in hidden {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        Self {
            text: blank(s, &merged),
            hidden: merged,
        }
    }

    /// The text of `range` as TeX reads it: blanked parts and the `skip` ranges removed.
    pub fn visible(&self, range: (usize, usize), skip: &[(usize, usize)]) -> String {
        let mut cuts: Vec<(usize, usize)> = self
            .hidden
            .iter()
            .chain(skip)
            .filter(|(a, b)| *b > range.0 && *a < range.1)
            .map(|(a, b)| ((*a).max(range.0), (*b).min(range.1)))
            .collect();
        cuts.sort_unstable();
        let mut out = String::with_capacity(range.1 - range.0);
        let mut pos = range.0;
        for (a, b) in cuts {
            if a > pos {
                out.push_str(&self.text[pos..a]);
            }
            pos = pos.max(b);
        }
        if pos < range.1 {
            out.push_str(&self.text[pos..range.1]);
        }
        out
    }
}

/// `s` with the bytes in `ranges` replaced by spaces. Ranges start and end on character
/// boundaries, so the result is valid UTF-8 of the same length.
fn blank(s: &str, ranges: &[(usize, usize)]) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pos = 0;
    for &(a, b) in ranges {
        if a < pos {
            continue;
        }
        out.push_str(&s[pos..a]);
        out.extend(std::iter::repeat_n(' ', b - a));
        pos = b;
    }
    out.push_str(&s[pos..]);
    out
}

/// The `%` comments of `s`, each with its line break; see [`strip_comments`].
fn comment_ranges(s: &str) -> Vec<(usize, usize)> {
    const VERBATIM: &[&str] = &["verbatim", "Verbatim", "lstlisting", "minted", "comment"];
    let mut ranges = Vec::new();
    let mut in_verbatim: Option<String> = None;
    let mut offset = 0;
    for line in s.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        if let Some(env) = &in_verbatim {
            if line.contains(&format!("\\end{{{env}}}")) {
                in_verbatim = None;
            }
            continue;
        }
        if let Some(env) = VERBATIM
            .iter()
            .find(|env| line.contains(&format!("\\begin{{{env}}}")))
        {
            if !line.contains(&format!("\\end{{{env}}}")) {
                in_verbatim = Some((*env).to_owned());
            }
            continue;
        }
        if let Some(i) = comment_start(line) {
            ranges.push((start + i, start + line.len()));
        }
    }
    ranges
}

/// `\iffalse … \fi` blocks and `comment` environments; see [`strip_disabled`].
fn disabled_ranges(s: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(rel) = s[from..].find("\\iffalse") {
        let start = from + rel;
        match find_fi(&s[start + 8..]) {
            Some(fi) => {
                let end = start + 8 + fi + 3;
                ranges.push((start, end));
                from = end;
            }
            None => {
                ranges.push((start, s.len()));
                break;
            }
        }
    }
    from = 0;
    while let Some(rel) = s[from..].find("\\begin{comment}") {
        let start = from + rel;
        match s[start..].find("\\end{comment}") {
            Some(r) => {
                let end = start + r + "\\end{comment}".len();
                ranges.push((start, end));
                from = end;
            }
            None => {
                ranges.push((start, s.len()));
                break;
            }
        }
    }
    ranges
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
        if !matches!(name, "input" | "include" | "subfile" | "loadglsentries") {
            out.push_str(&text[pos..after]);
            pos = after;
            continue;
        }
        out.push_str(&text[pos..at]);
        // `\loadglsentries[type]{file}`: the type does not matter here.
        let after = if name == "loadglsentries" {
            super::scan::optional(text, after).map_or(after, |g| g.end)
        } else {
            after
        };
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
    let text = strip_comments(&text);
    let expanded = expand_text(files, document_body(&text), base_dir, stack, warnings);
    stack.pop();
    expanded
}

/// The body of an included file that is a whole document (`\documentclass` …
/// `\begin{document}` … `\end{document}`), as the `standalone` and `subfiles` packages
/// include it; any other file whole. Without this, the included `\end{document}` would end
/// the paper there.
fn document_body(text: &str) -> &str {
    let Some(class) = text.find("\\documentclass") else {
        return text;
    };
    let begin_tag = "\\begin{document}";
    let Some(begin) = text[class..]
        .find(begin_tag)
        .map(|r| class + r + begin_tag.len())
    else {
        return text;
    };
    let end = text[begin..]
        .find("\\end{document}")
        .map_or(text.len(), |r| begin + r);
    &text[begin..end]
}

/// Most nested local packages read for their acronyms.
const MAX_PACKAGE_DEPTH: usize = 4;

/// The acronym definitions in the paper's own packages: every `\usepackage` or
/// `\RequirePackage` of `source` that names a `.sty` file of the project (next to the main
/// file), with its `\input`s, and the packages those load in turn. The importer does not read
/// packages otherwise; an acronym list kept in one would leave only its keys in the text.
pub(crate) fn package_acronyms(files: &dyn SourceFiles, main: &str, source: &str) -> String {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    collect_package_acronyms(files, parent(main), source, 0, &mut seen, &mut out);
    out
}

fn collect_package_acronyms(
    files: &dyn SourceFiles,
    base_dir: &str,
    text: &str,
    depth: usize,
    seen: &mut BTreeSet<String>,
    out: &mut String,
) {
    if depth >= MAX_PACKAGE_DEPTH {
        return;
    }
    let mut pos = 0;
    while let Some(rel) = text[pos..].find('\\') {
        let at = pos + rel;
        let (name, after) = command_name(text, at + 1);
        pos = after.max(at + 1);
        if !matches!(name, "usepackage" | "RequirePackage") {
            continue;
        }
        let after = super::scan::optional(text, after).map_or(after, |g| g.end);
        let Some(g) = group(text, after) else {
            continue;
        };
        pos = g.end;
        for package in g.text(text).split(',') {
            let Some(path) = normalize(base_dir, &format!("{}.sty", package.trim())) else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            let Some(text) = files.read(&path) else {
                continue;
            };
            // As for `\input`, a package's own inputs are found from the main file's
            // directory. Their warnings are the package's business, not the paper's.
            let mut ignored = Vec::new();
            let mut stack = vec![path.clone()];
            let sty = expand_text(
                files,
                &strip_comments(&text),
                base_dir,
                &mut stack,
                &mut ignored,
            );
            out.push_str(&super::acronyms::definitions(&sty));
            collect_package_acronyms(files, base_dir, &sty, depth + 1, seen, out);
        }
    }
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
    fn masking_keeps_offsets_and_matches_stripping() {
        let src = "a % note\nb 50\\% c\n\\iffalse x \\fi d\n\\begin{comment}\ny\n\\end{comment}e";
        let m = Masked::new(src);
        assert_eq!(m.text.len(), src.len());
        assert_eq!(&m.text[..9], "a        ");
        let all = m.visible((0, src.len()), &[]);
        assert_eq!(all, strip_disabled(&strip_comments(src)));
        // Skipped ranges are cut too.
        assert_eq!(m.visible((0, 2), &[(0, 1)]), " ");
    }

    #[test]
    fn iffalse_blocks_are_removed() {
        assert_eq!(
            strip_disabled("a \\iffalse b \\ifx c \\fi d \\fi e"),
            "a  e"
        );
    }
}
