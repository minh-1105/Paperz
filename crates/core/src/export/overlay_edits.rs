//! What the user changed in the `main.tex` of a PDF overlay project ([`super::overlay`]),
//! read back as translations.
//!
//! [`texts`] finds each `pztext` environment and its text. [`unrender`] turns the LaTeX of
//! one unit back into a translation with `⟦…⟧` placeholders: the escapes the writer made
//! are undone, and each placeholder is found by the LaTeX the writer gave it, so a formula
//! or a citation the user changed is reported, not guessed at. Only what the writer could
//! have written is read: any other command is reported too, since saving it as text would
//! print it.

use std::collections::{BTreeMap, VecDeque};

use schemars::JsonSchema;
use serde::Serialize;

use super::latex::math_command;
use super::overlay::{WrittenUnit, placeholder_overlay};
use crate::placeholder::{self, Mark};
use crate::schema::Document;

/// The text of one `pztext` environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditedText {
    /// The LaTeX between `\begin{pztext}{id}` and `\end{pztext}`.
    pub latex: String,
    /// The line of its `\begin`, counted from 1.
    pub line: usize,
}

/// Why `main.tex` cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadError {
    #[error("unit {id} is in main.tex twice (line {line})")]
    Twice { id: String, line: usize },
    #[error("the pztext of unit {id} (line {line}) has no \\end{{pztext}}")]
    Unclosed { id: String, line: usize },
}

const BEGIN: &str = "\\begin{pztext}{";
const END: &str = "\\end{pztext}";

/// The text of every `pztext` environment of `main_tex`, by unit ID. Comments outside them
/// are skipped.
pub fn texts(main_tex: &str) -> Result<BTreeMap<String, EditedText>, ReadError> {
    let mut out = BTreeMap::new();
    let mut pos = 0;
    while pos < main_tex.len() {
        let rest = &main_tex[pos..];
        if rest.starts_with('%') {
            pos += rest.find('\n').map_or(rest.len(), |n| n + 1);
            continue;
        }
        if rest.starts_with('\\') && !rest.starts_with(BEGIN) {
            // `\%` is not a comment; skip the escaped character with its backslash.
            pos += 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            continue;
        }
        if let Some(after) = rest.strip_prefix(BEGIN) {
            let line = main_tex[..pos].matches('\n').count() + 1;
            let Some(close) = after.find('}') else {
                break;
            };
            let id = after[..close].trim().to_owned();
            let body = &after[close + 1..];
            let Some(end) = body.find(END) else {
                return Err(ReadError::Unclosed { id, line });
            };
            if out.contains_key(&id) {
                return Err(ReadError::Twice { id, line });
            }
            out.insert(
                id,
                EditedText {
                    latex: body[..end].to_owned(),
                    line,
                },
            );
            pos += BEGIN.len() + close + 1 + end + END.len();
            continue;
        }
        pos += rest.chars().next().map_or(1, char::len_utf8);
    }
    Ok(out)
}

/// Why a unit's LaTeX could not be read back.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Unreadable {
    /// A formula that is not one of the unit's own as written.
    #[error("a formula was changed: {found}")]
    Formula { found: String },
    /// A command PaperZ did not write.
    #[error("a LaTeX command PaperZ cannot read back: {found}")]
    Command { found: String },
    /// A `}` with no `{`, or a group left open.
    #[error("the braces do not match")]
    Braces,
}

/// `latex` (the pieces of `written` as the user left them, joined by spaces) as a
/// translation with the placeholders of `written.translation`.
pub fn unrender(doc: &Document, written: &WrittenUnit, latex: &str) -> Result<String, Unreadable> {
    let mut plain: Vec<(String, VecDeque<Mark>)> = Vec::new();
    let mut formats: Vec<(String, VecDeque<Mark>)> = Vec::new();
    for mark in placeholder::marks(&written.translation) {
        if mark.closing {
            continue;
        }
        let Some(p) = doc.placeholders.get(&mark.id.to_string()) else {
            continue;
        };
        let rendered = placeholder_overlay(p, false);
        let list = if mark.id.kind.is_paired() {
            &mut formats
        } else {
            &mut plain
        };
        match list.iter_mut().find(|(r, _)| *r == rendered) {
            Some((_, marks)) => marks.push_back(mark),
            None => list.push((rendered, VecDeque::from([mark]))),
        }
    }
    // The longest first, so `[3, 4]` wins over `[3]`.
    plain.sort_by_key(|(r, _)| std::cmp::Reverse(r.len()));
    let mut used: BTreeMap<String, Mark> = BTreeMap::new();
    let mut take = |list: &mut Vec<(String, VecDeque<Mark>)>, rendered: &str| {
        let (_, marks) = list.iter_mut().find(|(r, _)| r == rendered)?;
        let mark = marks.pop_front().or_else(|| used.get(rendered).copied())?;
        used.insert(rendered.to_owned(), mark);
        Some(mark)
    };

    let mut out = String::with_capacity(latex.len());
    // The open groups: a formatting mark, or a plain `{`.
    let mut open: Vec<Option<Mark>> = Vec::new();
    let mut pos = 0;
    let mut space = false;
    while pos < latex.len() {
        let rest = &latex[pos..];
        let c = rest.chars().next().unwrap_or(' ');
        if c.is_whitespace() || c == '~' {
            space = true;
            pos += c.len_utf8();
            continue;
        }
        if c == '%' {
            pos += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        let found = |list: &[(String, VecDeque<Mark>)]| {
            list.iter()
                .find_map(|(r, _)| starts_with(rest, r).map(|len| (r.clone(), len)))
        };
        if let Some((rendered, len)) = found(&plain) {
            if let Some(mark) = take(&mut plain, &rendered) {
                out.push_str(&mark.token());
            }
            pos += len;
            continue;
        }
        if let Some((rendered, len)) = found(&formats) {
            let Some(mark) = take(&mut formats, &rendered) else {
                return Err(Unreadable::Command { found: rendered });
            };
            out.push_str(&mark.token());
            open.push(Some(mark));
            pos += len;
            continue;
        }
        match c {
            '{' => {
                open.push(None);
                pos += 1;
            }
            '}' => {
                match open.pop() {
                    Some(Some(mark)) => out.push_str(
                        &Mark {
                            closing: true,
                            ..mark
                        }
                        .token(),
                    ),
                    Some(None) => {}
                    None => return Err(Unreadable::Braces),
                }
                pos += 1;
            }
            '\\' => {
                let (text, len) = unescape(rest, &written.translation)?;
                out.push_str(&text);
                pos += len;
            }
            _ => {
                out.push(c);
                pos += c.len_utf8();
            }
        }
    }
    if !open.is_empty() {
        return Err(Unreadable::Braces);
    }
    Ok(out.trim().to_owned())
}

/// How long the start of `text` is that reads as `rendered`, white space aside (TeX does not
/// mind it in a formula), or `None` if it does not.
fn starts_with(text: &str, rendered: &str) -> Option<usize> {
    let mut chars = text.char_indices().filter(|(_, c)| !c.is_whitespace());
    let mut end = 0;
    for want in rendered.chars().filter(|c| !c.is_whitespace()) {
        let (i, c) = chars.next()?;
        if c != want {
            return None;
        }
        end = i + c.len_utf8();
    }
    (end > 0).then_some(end)
}

/// The text of the escape at the start of `rest` (which starts with `\`), and its length.
fn unescape(rest: &str, translation: &str) -> Result<(String, usize), Unreadable> {
    const WORDS: [(&str, char); 3] = [
        ("\\textbackslash{}", '\\'),
        ("\\textasciicircum{}", '^'),
        ("\\textasciitilde{}", '~'),
    ];
    for (escape, c) in WORDS {
        if rest.starts_with(escape) {
            return Ok((c.to_string(), escape.len()));
        }
    }
    let mut chars = rest.chars();
    chars.next();
    let next = chars.next();
    if let Some(c @ ('%' | '&' | '#' | '_' | '$' | '{' | '}' | ' ')) = next {
        return Ok((c.to_string(), 1 + c.len_utf8()));
    }
    if let Some(inner) = rest.strip_prefix("\\ensuremath{")
        && let Some(end) = inner.find('}')
        && let Some(c) = math_char(&inner[..end], translation)
    {
        return Ok((c.to_string(), "\\ensuremath{".len() + end + 1));
    }
    let snippet: String = rest.chars().take(40).collect();
    if rest.starts_with("\\(") {
        let end = rest.find("\\)").map_or(snippet.len(), |e| e + 2);
        return Err(Unreadable::Formula {
            found: rest[..end.min(rest.len())].to_owned(),
        });
    }
    let name_len = rest[1..]
        .find(|c: char| !c.is_ascii_alphabetic())
        .map_or(rest.len(), |n| n.max(1) + 1);
    Err(Unreadable::Command {
        found: rest[..name_len.min(rest.len())].to_owned(),
    })
}

/// The character the export wrote as `\ensuremath{command}`: one of the translation's if it
/// has one, else the first the export would write so.
fn math_char(command: &str, translation: &str) -> Option<char> {
    translation
        .chars()
        .chain(
            ('\u{2190}'..='\u{22FF}')
                .chain('\u{25A0}'..='\u{27BF}')
                .chain('\u{2A00}'..='\u{2AFF}'),
        )
        .find(|&c| math_command(c) == Some(command))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::overlay::WrittenPiece;
    use crate::schema::{Placeholder, PlaceholderKind, Source, SourceKind};

    fn doc() -> Document {
        let p = |kind, value: &str| Placeholder {
            kind,
            value: value.to_owned(),
        };
        Document {
            schema_version: crate::schema::SCHEMA_VERSION,
            doc_id: "sha256:x".to_owned(),
            source: Source {
                kind: SourceKind::PdfBasic,
                reference: "p.pdf".to_owned(),
            },
            title: "T".to_owned(),
            authors: Vec::new(),
            sections: Vec::new(),
            placeholders: BTreeMap::from([
                ("C1".to_owned(), p(PlaceholderKind::Citation, "\\cite{3,4}")),
                ("C2".to_owned(), p(PlaceholderKind::Citation, "\\cite{3}")),
                ("M1".to_owned(), p(PlaceholderKind::MathInline, "α + 1")),
                ("F1".to_owned(), p(PlaceholderKind::Format, "bold")),
            ]),
            references: Vec::new(),
        }
    }

    fn written(translation: &str) -> WrittenUnit {
        WrittenUnit {
            id: "s1.b1".to_owned(),
            translation: translation.to_owned(),
            pieces: vec![WrittenPiece {
                id: "s1.b1".to_owned(),
                latex: String::new(),
            }],
        }
    }

    #[test]
    fn the_environments_are_found_by_id() {
        let tex = "% \\begin{pztext}{commented}\n\\begin{document}\n% EN: A.\n\
                   \\begin{pztext}{s1.b1}\nMột \\% đoạn.\n\\end{pztext}\n\
                   \\begin{pzkey}{s1.b2}\nKhóa\n\\end{pzkey}\n\
                   \\begin{pztext}{s1.b2/1}Hai\\end{pztext}\n\\pzpages\n";
        let found = texts(tex).unwrap_or_else(|e| panic!("{e}"));
        let ids: Vec<&str> = found.keys().map(String::as_str).collect();
        assert_eq!(ids, ["s1.b1", "s1.b2/1"]);
        assert_eq!(found["s1.b1"].latex, "\nMột \\% đoạn.\n");
        assert_eq!(found["s1.b1"].line, 4);
        assert_eq!(found["s1.b2/1"].latex, "Hai");
    }

    #[test]
    fn a_unit_twice_or_unclosed_is_an_error() {
        let twice = "\\begin{pztext}{a}x\\end{pztext}\n\\begin{pztext}{a}y\\end{pztext}";
        assert_eq!(
            texts(twice),
            Err(ReadError::Twice {
                id: "a".to_owned(),
                line: 2
            })
        );
        assert!(matches!(
            texts("\\begin{pztext}{a}\nx\n"),
            Err(ReadError::Unclosed { .. })
        ));
    }

    #[test]
    fn placeholders_come_back_from_the_latex_written_for_them() {
        let w = written("Một ⟦F1⟧đoạn⟦/F1⟧ ⟦C1⟧ có ⟦M1⟧ và 100% chữ.");
        let edited = "Một \\textbf{đoạn văn} [3, 4] có\n\\(\\alpha + 1\\) và 100\\% chữ_x \\{y\\}.";
        assert_eq!(
            unrender(&doc(), &w, edited),
            Ok("Một ⟦F1⟧đoạn văn⟦/F1⟧ ⟦C1⟧ có ⟦M1⟧ và 100% chữ_x {y}.".to_owned())
        );
        // A shorter citation that starts the same is still found.
        let w = written("⟦C2⟧ rồi ⟦C1⟧");
        assert_eq!(
            unrender(&doc(), &w, "[3, 4] rồi [3]"),
            Ok("⟦C1⟧ rồi ⟦C2⟧".to_owned())
        );
    }

    #[test]
    fn escapes_are_undone() {
        let w = written("a ∈ b ^ ~ \\");
        assert_eq!(
            unrender(
                &doc(),
                &w,
                "a \\ensuremath{\\in} b \\textasciicircum{} \\textasciitilde{} \\textbackslash{}"
            ),
            Ok("a ∈ b ^ ~ \\".to_owned())
        );
        // White space, comments and non-breaking spaces become single spaces.
        assert_eq!(
            unrender(&doc(), &w, "  Hai~dòng % ghi chú\n\n  nữa  "),
            Ok("Hai dòng nữa".to_owned())
        );
    }

    #[test]
    fn changed_formulas_and_new_commands_are_reported() {
        let w = written("Có ⟦M1⟧.");
        assert_eq!(
            unrender(&doc(), &w, "Có \\(\\alpha+2\\)."),
            Err(Unreadable::Formula {
                found: "\\(\\alpha+2\\)".to_owned()
            })
        );
        assert_eq!(
            unrender(&doc(), &w, "Có \\textit{x}."),
            Err(Unreadable::Command {
                found: "\\textit".to_owned()
            })
        );
        assert_eq!(unrender(&doc(), &w, "Có {x."), Err(Unreadable::Braces));
        assert_eq!(unrender(&doc(), &w, "Có x}."), Err(Unreadable::Braces));
        // A bold the unit never had.
        assert!(unrender(&doc(), &w, "\\textbf{x}").is_err());
    }

    #[test]
    fn a_placeholder_written_twice_comes_back_twice() {
        // The check against the source then reports it.
        let w = written("Có ⟦M1⟧.");
        assert_eq!(
            unrender(&doc(), &w, "Có \\(\\alpha + 1\\) \\(\\alpha + 1\\)."),
            Ok("Có ⟦M1⟧ ⟦M1⟧.".to_owned())
        );
        // One the user took out is simply missing.
        assert_eq!(unrender(&doc(), &w, "Có."), Ok("Có.".to_owned()));
    }
}
