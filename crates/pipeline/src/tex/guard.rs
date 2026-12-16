//! A check run before compiling TeX that came from somewhere else (a paper's arXiv
//! source), so it cannot run Lua or read and write files outside its folder.
//!
//! Shell escape is already off for every compile (see [`super::args`]). What is left is
//! refused here: Lua code (LuaTeX runs it with the user's rights) and file names that are
//! absolute or climb out of the project with `..`. The check reads the source after
//! removing comments; it is a static check, not a TeX interpreter, so it errs on the side
//! of refusing (a path built by a macro is not seen, but it cannot be absolute or have
//! `..` unless one of the commands below writes it).

use std::fs;
use std::io;
use std::path::Path;

use paperz_core::latex::strip_comments;
use schemars::JsonSchema;
use serde::Serialize;

/// Extensions of the files the guard reads.
const CHECKED: [&str; 5] = ["tex", "sty", "cls", "ltx", "def"];

/// The largest file the guard reads; larger TeX files are refused as they are.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// Commands that run Lua.
const LUA: [&str; 5] = ["directlua", "latelua", "luaexec", "luadirect", "luacode"];

/// Commands whose `{…}` arguments are file names (or lists of them, separated by commas).
const PATH_ARGS: [&str; 17] = [
    "input",
    "include",
    "InputIfFileExists",
    "IfFileExists",
    "includegraphics",
    "includepdf",
    "lstinputlisting",
    "verbatiminput",
    "inputminted",
    "bibliography",
    "addbibresource",
    "import",
    "subimport",
    "includefrom",
    "subfile",
    "usepackage",
    "documentclass",
];

/// Why a file was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GuardIssue {
    /// Lua code, which LuaTeX would run.
    Lua { command: String },
    /// A file name outside the project: absolute, or with a `..` part.
    UnsafePath { command: String, path: String },
    /// A TeX file too large to check.
    TooLarge,
}

/// One refused spot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct GuardFinding {
    /// Relative to the checked folder, parts joined by `/`.
    pub file: String,
    /// 1-based line, in the file as written.
    pub line: u32,
    pub issue: GuardIssue,
}

/// Every finding in the TeX files under `dir` (folders starting with `.` are skipped).
pub fn check_dir(dir: &Path) -> io::Result<Vec<GuardFinding>> {
    let mut findings = Vec::new();
    walk(dir, "", &mut findings)?;
    Ok(findings)
}

fn walk(dir: &Path, prefix: &str, findings: &mut Vec<GuardFinding>) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&entry.path(), &rel, findings)?;
            continue;
        }
        let checked = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| CHECKED.contains(&e.to_ascii_lowercase().as_str()));
        if !checked || !kind.is_file() {
            continue;
        }
        if entry.metadata()?.len() > MAX_FILE_BYTES {
            findings.push(GuardFinding {
                file: rel,
                line: 1,
                issue: GuardIssue::TooLarge,
            });
            continue;
        }
        let text = String::from_utf8_lossy(&fs::read(entry.path())?).into_owned();
        findings.extend(check_text(&rel, &text));
    }
    Ok(())
}

/// The findings in one file's text.
pub fn check_text(file: &str, text: &str) -> Vec<GuardFinding> {
    // Comments are removed line by line, so lines keep their numbers.
    let mut findings = Vec::new();
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let code = strip_comments(line);
        let line_no = u32::try_from(index + 1).unwrap_or(u32::MAX);
        for issue in check_line(&code) {
            findings.push(GuardFinding {
                file: file.to_owned(),
                line: line_no,
                issue,
            });
        }
    }
    // Arguments that span lines (`\usepackage{a,\n../b}`) are checked on the whole text.
    let joined = strip_comments(text);
    for issue in check_line(&joined) {
        if !findings.iter().any(|f| f.issue == issue) {
            findings.push(GuardFinding {
                file: file.to_owned(),
                line: 1,
                issue,
            });
        }
    }
    findings
}

fn check_line(s: &str) -> Vec<GuardIssue> {
    let mut issues = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
            end += 1;
        }
        if end == start {
            i = start + 1;
            continue;
        }
        let name = &s[start..end];
        if LUA.contains(&name) {
            issues.push(GuardIssue::Lua {
                command: name.to_owned(),
            });
        } else if name == "begin" {
            let env = braced(s, end).map(|(arg, _)| arg.trim());
            if let Some(env) = env.filter(|e| e.trim_end_matches('*') == "luacode") {
                issues.push(GuardIssue::Lua {
                    command: format!("begin{{{env}}}"),
                });
            }
        } else if PATH_ARGS.contains(&name) || name == "graphicspath" {
            for path in path_args(s, end, name) {
                if unsafe_path(&path) {
                    issues.push(GuardIssue::UnsafePath {
                        command: name.to_owned(),
                        path,
                    });
                }
            }
        } else if matches!(name, "openin" | "openout") {
            // `\openin\stream=file` or `\immediate\openout3 file`.
            let path = primitive_file(s, end);
            if unsafe_path(&path) {
                issues.push(GuardIssue::UnsafePath {
                    command: name.to_owned(),
                    path,
                });
            }
        }
        i = end;
    }
    issues
}

/// The file names in the arguments after a command at `pos`: every `{…}` and `[…]` group
/// that follows (for `\import{dir}{file}` both parts), split at commas; for `\input file`
/// without braces, the word after it.
fn path_args(s: &str, pos: usize, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut p = pos;
    let mut groups = 0;
    loop {
        let rest = &s[p..];
        let trimmed = rest.trim_start_matches([' ', '\t', '*']);
        let skipped = rest.len() - trimmed.len();
        if trimmed.starts_with('[') {
            // Options are not file names, except `\includegraphics[…]` keys are not either.
            match trimmed.find(']') {
                Some(close) => p += skipped + close + 1,
                None => break,
            }
            continue;
        }
        match braced(s, p) {
            Some((arg, end)) => {
                groups += 1;
                if name == "graphicspath" {
                    // `\graphicspath{{a/}{b/}}`
                    let mut q = 0;
                    while let Some((inner, e)) = braced(arg, q) {
                        out.push(inner.trim().to_owned());
                        q = e;
                    }
                } else {
                    out.extend(arg.split(',').map(|a| a.trim().to_owned()));
                }
                p = end;
                // Only `\import{dir}{file}` and its kin have two file-name groups; after
                // `\IfFileExists{file}` come the code to run, not names.
                let path_groups = if matches!(name, "import" | "subimport" | "includefrom") {
                    2
                } else {
                    1
                };
                if groups >= path_groups {
                    break;
                }
            }
            None => {
                if groups == 0 && name == "input" {
                    let word: String = trimmed
                        .chars()
                        .take_while(|c| !c.is_whitespace() && *c != '\\' && *c != '}')
                        .collect();
                    out.push(word);
                }
                break;
            }
        }
    }
    out.retain(|p| !p.is_empty());
    out
}

/// The file name after `\openin` / `\openout`: skips the stream number or name and `=`.
fn primitive_file(s: &str, pos: usize) -> String {
    let rest = s[pos..].trim_start();
    // Stream: `\name`, digits, or nothing.
    let rest = if let Some(r) = rest.strip_prefix('\\') {
        r.trim_start_matches(|c: char| c.is_ascii_alphabetic())
    } else {
        rest.trim_start_matches(|c: char| c.is_ascii_digit())
    };
    let rest = rest.trim_start().trim_start_matches('=').trim_start();
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    rest.chars()
        .take_while(|c| !c.is_whitespace() && *c != '}' && *c != '\\')
        .collect()
}

/// `{…}` at `pos` (after spaces), with nesting; returns the inside and the end.
fn braced(s: &str, pos: usize) -> Option<(&str, usize)> {
    let rest = &s[pos..];
    let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
    let open = pos + (rest.len() - trimmed.len());
    if !trimmed.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    for (offset, c) in s[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let close = open + offset;
                    return Some((&s[open + 1..close], close + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// Absolute (`/x`, `~/x`, `C:…`) or with a `..` part, once control sequences and braces are
/// taken out (`\jobname.aux` is fine, `\detokenize{/etc/x}` and `..\x` are not).
fn unsafe_path(path: &str) -> bool {
    let mut plain = String::with_capacity(path.len());
    let mut chars = path.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                // `@` is a letter in names of style files (`\@tempb`).
                let letter = |n: &char| n.is_ascii_alphabetic() || *n == '@';
                if chars.peek().is_some_and(letter) {
                    while chars.peek().is_some_and(letter) {
                        chars.next();
                    }
                } else {
                    // `\\server` or a lone backslash: keep it as a separator.
                    plain.push('/');
                }
            }
            '{' | '}' | '"' => {}
            c => plain.push(c),
        }
    }
    let normalized = plain.trim().to_owned();
    if normalized.is_empty() {
        return false;
    }
    normalized.starts_with('/')
        || normalized.starts_with('~')
        || normalized.contains(':')
        || normalized.split('/').any(|part| part == "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issues(text: &str) -> Vec<GuardIssue> {
        check_text("main.tex", text)
            .into_iter()
            .map(|f| f.issue)
            .collect()
    }

    #[test]
    fn ordinary_papers_pass() {
        let text = "\\documentclass{article}\n\\usepackage{amsmath,graphicx}\n\
                    \\graphicspath{{figs/}{./img/}}\n\\begin{document}\n\\input{sections/intro}\n\
                    \\input intro2\n\\includegraphics[width=\\linewidth]{figs/a.pdf}\n\
                    \\bibliography{refs}\n\\end{document}\n";
        assert_eq!(issues(text), []);
    }

    #[test]
    fn lua_is_refused() {
        assert_eq!(
            issues("\\directlua{os.execute('x')}\n\\begin{luacode*}\nprint(1)\n\\end{luacode*}\n"),
            [
                GuardIssue::Lua {
                    command: "directlua".into()
                },
                GuardIssue::Lua {
                    command: "begin{luacode*}".into()
                },
            ]
        );
    }

    #[test]
    fn paths_outside_the_project_are_refused() {
        let found = check_text(
            "a.tex",
            "ok\n\\input{../secret}\n\\includegraphics{/etc/x.png}\n\\usepackage{a,C:/b}\n\
             \\import{..}{x}\n\\openin\\f=/etc/passwd\n\\graphicspath{{../img/}}\n\\input ../x\n",
        );
        let lines: Vec<u32> = found.iter().map(|f| f.line).collect();
        assert_eq!(lines, [2, 3, 4, 5, 6, 7, 8], "{found:?}");
        assert!(matches!(
            &found[0].issue,
            GuardIssue::UnsafePath { command, path } if command == "input" && path == "../secret"
        ));
    }

    #[test]
    fn only_file_name_arguments_are_checked() {
        let natbib = "\\IfFileExists{#1}{\\bibAnnote{#1}{#2}{\\input{#2}}}{}\n\
                      \\InputIfFileExists{natbib.cfg}{\\typeout{Local config file used}}{}\n\
                      \\input{\\jobname.aux}\n";
        assert_eq!(issues(natbib), []);
        assert_eq!(issues("\\IfFileExists{\\@tempb.sty}{}{}\n"), []);
        assert_eq!(issues("\\input{\\detokenize{/etc/passwd}}\n").len(), 1);
        assert_eq!(issues("\\input{..\\secret}\n").len(), 1);
        assert_eq!(issues("\\input{C:\\x\\y}\n").len(), 1);
    }

    #[test]
    fn comments_are_ignored() {
        assert_eq!(issues("% \\directlua{x}\n\\input{a} % \\input{../b}\n"), []);
        assert_eq!(issues("50\\% \\input{../b}\n").len(), 1);
    }

    #[test]
    fn arguments_over_two_lines_are_checked() {
        assert_eq!(
            issues("\\usepackage{a,\n../b}\n"),
            [GuardIssue::UnsafePath {
                command: "usepackage".into(),
                path: "../b".into()
            }]
        );
    }

    #[test]
    fn check_dir_walks_tex_files_only() {
        let dir = std::env::temp_dir().join(format!("paperz-guard-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let write = |rel: &str, text: &str| {
            let path = dir.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{e}"));
            }
            fs::write(path, text).unwrap_or_else(|e| panic!("{e}"));
        };
        write("main.tex", "\\input{sub/a}\n");
        write("sub/a.tex", "x\n\\directlua{y}\n");
        write("notes.txt", "\\directlua{z}\n");
        write(".paperz/build/x.tex", "\\directlua{w}\n");
        let found = check_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].file, "sub/a.tex");
        assert_eq!(found[0].line, 2);
    }
}
