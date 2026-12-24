//! Export a paper as Markdown (architecture.md, section 10).
//!
//! [`markdown`] renders a [`Document`] with its stored translations:
//! - placeholders are restored for Markdown: math as `$…$`, citations as
//!   `[n]` (the number of the entry in the reference list), cross-references as
//!   `[label]`, URLs as autolinks and inline code in backticks;
//! - paper text is escaped so it cannot turn into Markdown markup;
//! - equations become `$$` blocks and code becomes fenced blocks, untouched.
//!
//! A translation is used only if it is `ok` or written by a person, and its
//! placeholders restore cleanly; otherwise the original text is exported and the
//! unit is listed in [`MarkdownExport::untranslated`].
//!
//! Labels such as "Figure" come from [`ExportLabels`], so the caller can localize them.

pub mod latex;
pub mod overlay;
pub mod overlay_edits;
pub mod xliff;

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::library::StoredTranslation;
use crate::placeholder::{self, RestoreError, style};
use crate::schema::{Block, Document, Placeholder, PlaceholderKind, Section};
use crate::translation::{TranslationOrigin, TranslationStatus};

/// Which text to export.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportLanguage {
    /// The English source only.
    Original,
    /// The translation where there is a usable one, the source elsewhere.
    #[default]
    Translated,
    /// The translation, followed by the source as a quote.
    Bilingual,
}

impl ExportLanguage {
    /// The name used in exported file names.
    pub fn as_str(self) -> &'static str {
        match self {
            ExportLanguage::Original => "original",
            ExportLanguage::Translated => "translated",
            ExportLanguage::Bilingual => "bilingual",
        }
    }
}

/// Words the export adds itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportLabels {
    pub figure: String,
    pub table: String,
    pub references: String,
}

impl Default for ExportLabels {
    fn default() -> Self {
        Self {
            figure: "Figure".into(),
            table: "Table".into(),
            references: "References".into(),
        }
    }
}

/// Options for [`markdown`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportOptions {
    pub language: ExportLanguage,
    pub labels: ExportLabels,
    /// Prepended to figure asset paths, e.g. `assets/` when the Markdown file is
    /// written next to the paper's `assets/` directory.
    pub asset_prefix: String,
}

/// The exported Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MarkdownExport {
    pub markdown: String,
    /// IDs of translatable units (`s3.h`, `s3.b1`) exported in the original
    /// because they have no usable translation. Empty for [`ExportLanguage::Original`].
    pub untranslated: Vec<String>,
}

/// Renders `doc` as Markdown, using `translations` (by unit ID) as `options` say.
pub fn markdown(
    doc: &Document,
    translations: &BTreeMap<String, StoredTranslation>,
    options: &ExportOptions,
) -> MarkdownExport {
    let mut writer = Writer {
        doc,
        translations,
        options,
        citation_numbers: citation_numbers(doc),
        out: String::new(),
        untranslated: Vec::new(),
    };
    writer.document();
    MarkdownExport {
        markdown: writer.out,
        untranslated: writer.untranslated,
    }
}

struct Writer<'a> {
    doc: &'a Document,
    translations: &'a BTreeMap<String, StoredTranslation>,
    options: &'a ExportOptions,
    citation_numbers: BTreeMap<&'a str, usize>,
    out: String,
    untranslated: Vec<String>,
}

/// One translatable text in the languages to export.
struct Rendered {
    original: String,
    /// `None` when only the original is exported.
    translated: Option<String>,
}

impl Writer<'_> {
    fn document(&mut self) {
        self.block(&format!("# {}", escape(self.doc.title.trim())));
        if !self.doc.authors.is_empty() {
            let authors: Vec<String> = self.doc.authors.iter().map(|a| escape(a)).collect();
            self.block(&authors.join(", "));
        }
        for section in &self.doc.sections {
            self.section(section);
        }
        self.references();
    }

    fn block(&mut self, text: &str) {
        if !self.out.is_empty() {
            self.out.push('\n');
        }
        self.out.push_str(text.trim_end());
        self.out.push('\n');
    }

    fn section(&mut self, section: &Section) {
        if let Some(heading) = section.translatable_heading() {
            let rendered = self.render(&section.heading_id(), heading);
            let hashes = "#".repeat(usize::from(section.level.clamp(1, 5)) + 1);
            let text = match rendered.translated {
                Some(t) if t != rendered.original => {
                    if self.options.language == ExportLanguage::Bilingual {
                        format!("{t} ({})", rendered.original)
                    } else {
                        t
                    }
                }
                Some(t) => t,
                None => rendered.original,
            };
            self.block(&format!("{hashes} {}", text.trim()));
        }
        for block in &section.blocks {
            self.content(block);
        }
    }

    fn content(&mut self, block: &Block) {
        match block {
            Block::Paragraph { id, text, .. } => {
                let rendered = self.render(id, text);
                self.paragraph(rendered);
            }
            Block::Equation { latex, .. } => {
                self.block(&format!("$$\n{}\n$$", latex.trim()));
            }
            Block::Code { lang, text, .. } => {
                let fence = fence(text, '`', 3);
                let lang = lang.as_deref().unwrap_or("");
                self.block(&format!("{fence}{lang}\n{}\n{fence}", text.trim_end()));
            }
            Block::Figure {
                id, caption, asset, ..
            } => {
                if let Some(asset) = asset {
                    let path = format!("{}{}", self.options.asset_prefix, asset);
                    let alt = escape(&self.options.labels.figure);
                    let target = link_target(&path);
                    // Markdown viewers show an image; a PDF or EPS would be a broken one.
                    let text = if assets::media_type(asset).starts_with("application/") {
                        let name = asset.rsplit('/').next().unwrap_or(asset);
                        format!("[{alt} ({})]({target})", escape(name))
                    } else {
                        format!("![{alt}]({target})")
                    };
                    self.block(&text);
                }
                if let Some(caption) = caption {
                    let label = self.options.labels.figure.clone();
                    self.caption(id, &label, caption);
                }
            }
            Block::Table {
                id,
                markdown,
                caption,
                ..
            } => {
                if let Some(caption) = caption {
                    let label = self.options.labels.table.clone();
                    self.caption(id, &label, caption);
                }
                // The table is already Markdown: restore its placeholders, escape nothing.
                let table =
                    restore(self, markdown, str::to_owned).unwrap_or_else(|_| markdown.clone());
                self.block(&table);
            }
        }
    }

    fn paragraph(&mut self, rendered: Rendered) {
        match rendered.translated {
            Some(t) if self.options.language == ExportLanguage::Bilingual => {
                self.block(&t);
                self.block(&quote(&rendered.original));
            }
            Some(t) => self.block(&t),
            None => self.block(&rendered.original),
        }
    }

    fn caption(&mut self, id: &str, label: &str, caption: &str) {
        let rendered = self.render(id, caption);
        let label = format!("*{}:*", escape(label));
        let with_label = |text: &str| format!("{label} {text}");
        match rendered.translated {
            Some(t) if self.options.language == ExportLanguage::Bilingual => {
                self.block(&with_label(&t));
                self.block(&quote(&with_label(&rendered.original)));
            }
            Some(t) => self.block(&with_label(&t)),
            None => self.block(&with_label(&rendered.original)),
        }
    }

    fn references(&mut self) {
        if self.doc.references.is_empty() {
            return;
        }
        self.block(&format!("## {}", escape(&self.options.labels.references)));
        let list: Vec<String> = self
            .doc
            .references
            .iter()
            .enumerate()
            .map(|(i, r)| format!("{}. {}", i + 1, escape(r.text.trim())))
            .collect();
        self.block(&list.join("\n"));
    }

    /// The source text and, if wanted and usable, the translation of one unit.
    fn render(&mut self, id: &str, source: &str) -> Rendered {
        // Source text comes from the parser, whose placeholders always restore.
        let original = restore(self, source, escape).unwrap_or_else(|_| escape(source));
        if self.options.language == ExportLanguage::Original {
            return Rendered {
                original,
                translated: None,
            };
        }
        let translated = self
            .translations
            .get(id)
            .filter(|t| t.status == TranslationStatus::Ok || t.origin == TranslationOrigin::Human)
            .and_then(|t| restore(self, &t.text, escape).ok());
        if translated.is_none() {
            self.untranslated.push(id.to_owned());
        }
        Rendered {
            original,
            translated,
        }
    }

    fn placeholder(&self, p: &Placeholder, closing: bool) -> String {
        let value = p.value.trim();
        match p.kind {
            // HTML tags rather than `**`, which Markdown ignores next to a space.
            PlaceholderKind::Format => {
                let tag = match value {
                    style::BOLD => "b",
                    style::UNDERLINE => "u",
                    _ => "i",
                };
                let slash = if closing { "/" } else { "" };
                format!("<{slash}{tag}>")
            }
            PlaceholderKind::MathInline => format!("${value}$"),
            PlaceholderKind::Citation => {
                let labels = citation_labels(value, &self.citation_numbers, escape);
                format!("\\[{}\\]", labels.join(", "))
            }
            PlaceholderKind::Ref => {
                let label = last_group(value).unwrap_or(value).trim();
                format!("\\[{}\\]", escape(label))
            }
            PlaceholderKind::Url => {
                if value.contains(char::is_whitespace) || value.contains(['<', '>']) {
                    escape(value)
                } else {
                    format!("<{value}>")
                }
            }
            PlaceholderKind::CodeInline => {
                let code = unescape_latex(value);
                let ticks = fence(&code, '`', 1);
                let pad = if code.starts_with('`') || code.ends_with('`') {
                    " "
                } else {
                    ""
                };
                format!("{ticks}{pad}{code}{pad}{ticks}")
            }
        }
    }
}

/// Each reference key's number in the reference list, from 1.
pub fn citation_numbers(doc: &Document) -> BTreeMap<&str, usize> {
    doc.references
        .iter()
        .enumerate()
        .map(|(i, r)| (r.key.as_str(), i + 1))
        .collect()
}

/// The labels of a citation's keys: their numbers, or the key itself (through `unknown`) if the
/// reference list does not have it.
fn citation_labels(
    value: &str,
    numbers: &BTreeMap<&str, usize>,
    unknown: impl Fn(&str) -> String,
) -> Vec<String> {
    let keys = last_group(value).unwrap_or(value);
    keys.split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(|k| match numbers.get(k) {
            Some(n) => n.to_string(),
            None => unknown(k),
        })
        .collect()
}

/// How a placeholder reads as plain text, for display: a citation as its numbers in the
/// reference list (`[1, 3]`), a cross-reference as its label (`[sec:intro]`), a URL as written
/// and inline code unescaped. Inline math has no plain form (`None`); it is rendered from its
/// LaTeX. Formatting marks have none either; they style the text between them.
pub fn placeholder_text(p: &Placeholder, numbers: &BTreeMap<&str, usize>) -> Option<String> {
    let value = p.value.trim();
    match p.kind {
        PlaceholderKind::MathInline | PlaceholderKind::Format => None,
        PlaceholderKind::Citation => Some(format!(
            "[{}]",
            citation_labels(value, numbers, str::to_owned).join(", ")
        )),
        PlaceholderKind::Ref => Some(format!("[{}]", last_group(value).unwrap_or(value).trim())),
        PlaceholderKind::Url => Some(value.to_owned()),
        PlaceholderKind::CodeInline => Some(unescape_latex(value)),
    }
}

/// Restores `text`'s placeholders as Markdown, rendering the text around them with `text_fn`.
fn restore(
    writer: &Writer<'_>,
    text: &str,
    text_fn: impl FnMut(&str) -> String,
) -> Result<String, RestoreError> {
    placeholder::restore_with(text, &writer.doc.placeholders, text_fn, |p, closing| {
        writer.placeholder(p, closing)
    })
}

/// The content of the last `{…}` group, e.g. the keys of `\citep[p.~3]{a,b}`.
fn last_group(value: &str) -> Option<&str> {
    let end = value.rfind('}')?;
    let start = value[..end].rfind('{')?;
    Some(&value[start + 1..end])
}

/// Escapes characters that would start Markdown markup.
fn escape(text: &str) -> String {
    text.split('\n')
        .map(escape_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn escape_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    let mut rest = line.trim_start();
    out.push_str(&line[..line.len() - rest.len()]);
    // Block markers only count at the start of a line.
    if rest.starts_with(['#', '+', '-', '=']) {
        out.push('\\');
    } else {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with(['.', ')']) {
            out.push_str(&rest[..digits]);
            out.push('\\');
            rest = &rest[digits..];
        }
    }
    for c in rest.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '$' | '|' | '~'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Prefixes every line with `> `.
fn quote(text: &str) -> String {
    text.lines()
        .map(|l| {
            if l.is_empty() {
                ">".to_owned()
            } else {
                format!("> {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A run of `c` longer than any run of it in `text`, at least `min` long.
fn fence(text: &str, c: char, min: usize) -> String {
    let mut longest = 0;
    let mut run = 0;
    for ch in text.chars() {
        if ch == c {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    c.to_string().repeat((longest + 1).max(min))
}

/// A link destination, in `<…>` when it contains spaces or parentheses.
fn link_target(path: &str) -> String {
    if path.contains([' ', '(', ')']) {
        format!("<{}>", path.replace('<', "%3C").replace('>', "%3E"))
    } else {
        path.to_owned()
    }
}

/// Removes LaTeX escapes from inline code (`fast\_attn` → `fast_attn`).
fn unescape_latex(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&next) = chars.peek() {
                if matches!(next, '_' | '#' | '%' | '&' | '$' | '{' | '}' | '~' | '^') {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}
