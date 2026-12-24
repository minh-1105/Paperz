//! Export a paper as the `main.tex` of a LaTeX project (spec 2026-12-15-workspace-and-latex,
//! section 6): an `article` with the paper's sections, its equations as they were, figures
//! from `figures/`, tables in `booktabs` and the references as `thebibliography`, so no
//! BibTeX run is needed.
//!
//! Paper text is untrusted and always escaped. Placeholder values are written raw only for
//! math, which came from the paper's own LaTeX (or the PDF parser's escaped LaTeX);
//! citations are rebuilt as `\cite{keys}`, cross-references become their label in brackets
//! (the generated paper has no labels), URLs go through `\url` only when every character is
//! safe there, and inline code is escaped into `\texttt`.
//!
//! Translations are used as in the Markdown export, plus `needs_review` ones, which are
//! marked `% CẦN XEM LẠI`; a unit without a usable translation keeps its English text,
//! marked `% CHƯA DỊCH`.

use std::collections::BTreeMap;

use super::{ExportLanguage, last_group, unescape_latex};
use crate::library::StoredTranslation;
use crate::placeholder::{self, RestoreError, style};
use crate::schema::{Block, Document, Placeholder, PlaceholderKind, Section, SourceKind};
use crate::translation::{TranslationOrigin, TranslationStatus};

/// Before a unit kept in English in a translated project.
pub const UNTRANSLATED_MARK: &str = "% CHƯA DỊCH";
/// Before a translation the automatic checks flagged.
pub const REVIEW_MARK: &str = "% CẦN XEM LẠI";

/// The names LaTeX prints itself, when not English.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatexNames {
    pub abstract_name: String,
    pub references: String,
    pub figure: String,
    pub table: String,
}

impl LatexNames {
    pub fn vietnamese() -> Self {
        Self {
            abstract_name: "Tóm tắt".into(),
            references: "Tài liệu tham khảo".into(),
            figure: "Hình".into(),
            table: "Bảng".into(),
        }
    }
}

/// Options for [`latex`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LatexOptions {
    pub language: ExportLanguage,
    /// Preamble lines that set up fonts (`fontspec` for XeLaTeX, `fontenc` for pdfLaTeX).
    pub font_preamble: String,
    /// `None` keeps LaTeX's English names.
    pub names: Option<LatexNames>,
}

/// A figure file the project needs: the paper's asset, copied to `file`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureFile {
    /// The path in the figure block (relative to the paper's `assets/`).
    pub asset: String,
    /// Relative to the project folder, e.g. `figures/plot.png`.
    pub file: String,
}

/// The generated project text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LatexExport {
    pub main_tex: String,
    pub figures: Vec<FigureFile>,
    /// Units kept in English because they have no usable translation (empty for
    /// [`ExportLanguage::Original`]).
    pub untranslated: Vec<String>,
}

/// Folder of the copied figures, in the project.
pub const FIGURES_DIR: &str = "figures";

/// Figure formats both pdfLaTeX and XeLaTeX include without converting.
const INCLUDABLE: [&str; 4] = ["pdf", "png", "jpg", "jpeg"];

/// Renders `doc` as `main.tex`. `has_asset` says whether a figure's file exists, so a
/// missing one becomes a note instead of a compile error.
pub fn latex(
    doc: &Document,
    translations: &BTreeMap<String, StoredTranslation>,
    options: &LatexOptions,
    has_asset: impl Fn(&str) -> bool,
) -> LatexExport {
    let mut writer = Writer {
        doc,
        translations,
        options,
        has_asset: &has_asset,
        out: String::new(),
        figures: Vec::new(),
        untranslated: Vec::new(),
    };
    writer.document();
    LatexExport {
        main_tex: writer.out,
        figures: writer.figures,
        untranslated: writer.untranslated,
    }
}

/// Whether pdfLaTeX (UTF-8 input, T1 fonts) can typeset every character of `text`: ASCII,
/// Latin-1, Latin Extended-A and common punctuation. Anything else needs XeLaTeX.
pub fn pdflatex_can_typeset(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_ascii()
            || ('\u{a0}'..='\u{17f}').contains(&c)
            || matches!(
                c,
                '–' | '—'
                    | '‘'
                    | '’'
                    | '‚'
                    | '“'
                    | '”'
                    | '„'
                    | '…'
                    | '•'
                    | '†'
                    | '‡'
                    | '€'
                    | '™'
            )
    })
}

/// Escapes text so LaTeX prints it as it is.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '$' | '&' | '#' | '_' | '%' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\textasciicircum{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            // Text fonts often lack them.
            '\u{2190}'..='\u{22FF}' | '\u{25A0}'..='\u{27BF}' | '\u{2A00}'..='\u{2AFF}'
                if c != '−' =>
            {
                match math_command(c) {
                    Some(command) => {
                        out.push_str("\\ensuremath{");
                        out.push_str(command);
                        out.push('}');
                    }
                    None => out.push(c),
                }
            }
            c => out.push(c),
        }
    }
    out
}

struct Writer<'a, F: Fn(&str) -> bool> {
    doc: &'a Document,
    translations: &'a BTreeMap<String, StoredTranslation>,
    options: &'a LatexOptions,
    has_asset: &'a F,
    out: String,
    figures: Vec<FigureFile>,
    untranslated: Vec<String>,
}

/// One translatable text in the languages to write.
struct Unit {
    original: String,
    translated: Option<String>,
    /// The translation was flagged by the automatic checks.
    review: bool,
}

impl<F: Fn(&str) -> bool> Writer<'_, F> {
    fn document(&mut self) {
        self.preamble();
        self.out.push_str("\\begin{document}\n\\maketitle\n");
        for section in &self.doc.sections {
            self.section(section);
        }
        self.references();
        self.out.push_str("\n\\end{document}\n");
    }

    fn preamble(&mut self) {
        let fonts = self.options.font_preamble.trim_end();
        self.out.push_str("\\documentclass[11pt]{article}\n");
        if !fonts.is_empty() {
            self.out.push_str(fonts);
            self.out.push('\n');
        }
        self.out.push_str(
            "\\usepackage{amsmath}\n\\usepackage{amssymb}\n\\usepackage{graphicx}\n\
             \\usepackage{booktabs}\n\\usepackage{hyperref}\n\\hypersetup{hidelinks}\n",
        );
        if let Some(names) = &self.options.names {
            for (command, name) in [
                ("abstractname", &names.abstract_name),
                ("refname", &names.references),
                ("figurename", &names.figure),
                ("tablename", &names.table),
            ] {
                self.out.push_str(&format!(
                    "\\renewcommand{{\\{command}}}{{{}}}\n",
                    escape(name)
                ));
            }
        }
        let authors: Vec<String> = self
            .doc
            .authors
            .iter()
            .map(|a| escape(a.trim()))
            .filter(|a| !a.is_empty())
            .collect();
        self.out.push_str(&format!(
            "\n\\title{{{}}}\n\\author{{{}}}\n\\date{{}}\n\n",
            escape(self.doc.title.trim()),
            authors.join(" \\and ")
        ));
    }

    /// Starts a new paragraph-level item, a blank line after the last one.
    fn item(&mut self, text: &str) {
        self.out.push('\n');
        self.out.push_str(text.trim_end());
        self.out.push('\n');
    }

    fn section(&mut self, section: &Section) {
        let is_abstract =
            section.level <= 1 && section.heading.trim().eq_ignore_ascii_case("abstract");
        if is_abstract {
            self.item("\\begin{abstract}");
        } else if let Some(heading) = section.translatable_heading() {
            let unit = self.unit(&section.heading_id(), heading);
            let command = match section.level {
                0 | 1 => "section",
                2 => "subsection",
                3 => "subsubsection",
                _ => "paragraph",
            };
            let (mark, text) = self.chosen(&unit);
            let mut text = one_line(&text);
            // PDF headings keep their printed number; LaTeX numbers sections itself.
            if matches!(
                self.doc.source.kind,
                SourceKind::PdfBasic | SourceKind::PdfFull
            ) {
                text = strip_number(&text).to_owned();
            }
            let mut lines = mark.map(|m| format!("{m}\n")).unwrap_or_default();
            lines.push_str(&format!("\\{command}{{{text}}}"));
            if let Some(original) = self.original_below(&unit) {
                lines.push('\n');
                lines.push_str(&original);
            }
            self.item(&lines);
        }
        for block in &section.blocks {
            self.block(block);
        }
        if is_abstract {
            self.item("\\end{abstract}");
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Paragraph { id, text, .. } => {
                let unit = self.unit(id, text);
                let (mark, chosen) = self.chosen(&unit);
                let mut lines = mark.map(|m| format!("{m}\n")).unwrap_or_default();
                lines.push_str(chosen.trim());
                if let Some(original) = self.original_below(&unit) {
                    lines.push_str("\n\n");
                    lines.push_str(&original);
                }
                self.item(&lines);
            }
            Block::Equation { latex, .. } => {
                let latex = latex.trim();
                if latex.is_empty() {
                    return;
                }
                // `align` and its kind are stored with their environment.
                if latex.starts_with("\\begin{") {
                    self.item(latex);
                } else {
                    self.item(&format!("\\[\n{latex}\n\\]"));
                }
            }
            Block::Code { text, .. } => {
                let text = text
                    .trim_end()
                    .replace("\\end{verbatim}", "\\end {verbatim}");
                self.item(&format!("\\begin{{verbatim}}\n{text}\n\\end{{verbatim}}"));
            }
            Block::Figure {
                id, caption, asset, ..
            } => {
                let mut lines = String::from("\\begin{figure}[htbp]\n\\centering\n");
                lines.push_str(&self.picture(asset.as_deref()));
                lines.push('\n');
                if let Some(caption) = caption {
                    lines.push_str(&self.caption(id, caption));
                }
                lines.push_str("\\end{figure}");
                self.item(&lines);
            }
            Block::Table {
                id,
                markdown,
                caption,
                ..
            } => {
                let mut lines = String::from("\\begin{table}[htbp]\n\\centering\n");
                if let Some(caption) = caption {
                    lines.push_str(&self.caption(id, caption));
                }
                lines.push_str(&self.table(markdown));
                lines.push_str("\n\\end{table}");
                self.item(&lines);
            }
        }
    }

    /// `\includegraphics` of the figure's copy, or a framed note when it cannot be included.
    fn picture(&mut self, asset: Option<&str>) -> String {
        let Some(asset) = asset else {
            return String::new();
        };
        let ext = extension(asset);
        if !INCLUDABLE.contains(&ext.as_str()) || !(self.has_asset)(asset) {
            let name = asset.rsplit('/').next().unwrap_or(asset);
            return format!("\\fbox{{\\small {}}}", escape(name));
        }
        let file = match self.figures.iter().find(|f| f.asset == asset) {
            Some(f) => f.file.clone(),
            None => {
                let file = self.figure_name(asset, &ext);
                self.figures.push(FigureFile {
                    asset: asset.to_owned(),
                    file: file.clone(),
                });
                file
            }
        };
        format!(
            "\\includegraphics[width=\\linewidth,height=0.45\\textheight,keepaspectratio]{{{file}}}"
        )
    }

    /// `figures/<name>.<ext>`: the asset's file name with only safe characters, numbered when
    /// another figure has it.
    fn figure_name(&self, asset: &str, ext: &str) -> String {
        let name = asset.rsplit('/').next().unwrap_or(asset);
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let mut stem: String = stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        if stem.trim_matches('-').is_empty() {
            stem = "figure".into();
        }
        let mut n = 1;
        loop {
            let file = if n == 1 {
                format!("{FIGURES_DIR}/{stem}.{ext}")
            } else {
                format!("{FIGURES_DIR}/{stem}-{n}.{ext}")
            };
            if !self.figures.iter().any(|f| f.file == file) {
                return file;
            }
            n += 1;
        }
    }

    fn caption(&mut self, id: &str, caption: &str) -> String {
        let unit = self.unit(id, caption);
        let (mark, text) = self.chosen(&unit);
        let mut lines = mark.map(|m| format!("{m}\n")).unwrap_or_default();
        lines.push_str(&format!("\\caption{{{}}}\n", one_line(&text)));
        if let Some(original) = self.original_below(&unit) {
            lines.push_str(&original);
            lines.push('\n');
        }
        lines
    }

    /// A Markdown pipe table as `tabular` with `booktabs` rules, shrunk to the line width
    /// when wider; verbatim when it is not a pipe table.
    fn table(&self, markdown: &str) -> String {
        let rows: Vec<Vec<String>> = markdown
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with('|'))
            .map(split_row)
            .collect();
        let Some(rule) = rows.iter().position(|r| r.iter().all(|c| is_rule_cell(c))) else {
            if rows.is_empty() {
                let text = markdown.replace("\\end{verbatim}", "\\end {verbatim}");
                return format!(
                    "\\begin{{verbatim}}\n{}\n\\end{{verbatim}}",
                    text.trim_end()
                );
            }
            return self.tabular(&[], &rows);
        };
        self.tabular(&rows[..rule], &rows[rule + 1..])
    }

    fn tabular(&self, head: &[Vec<String>], body: &[Vec<String>]) -> String {
        let columns = head
            .iter()
            .chain(body)
            .map(Vec::len)
            .max()
            .unwrap_or(1)
            .max(1);
        let row = |cells: &Vec<String>| {
            let mut out: Vec<String> = cells.iter().map(|c| self.cell(c)).collect();
            out.resize(columns, String::new());
            format!("{} \\\\\n", out.join(" & "))
        };
        let mut out = format!(
            "\\resizebox{{\\ifdim\\width>\\linewidth\\linewidth\\else\\width\\fi}}{{!}}{{%\n\
             \\begin{{tabular}}{{{}}}\n\\toprule\n",
            "l".repeat(columns)
        );
        for r in head {
            out.push_str(&row(r));
        }
        if !head.is_empty() {
            out.push_str("\\midrule\n");
        }
        for r in body {
            out.push_str(&row(r));
        }
        out.push_str("\\bottomrule\n\\end{tabular}}");
        out
    }

    /// A table cell: escaped, placeholders restored, Markdown's `\|` read as `|`.
    fn cell(&self, cell: &str) -> String {
        let cell = cell.replace("\\|", "|");
        self.restore(&cell).unwrap_or_else(|_| escape(&cell))
    }

    fn references(&mut self) {
        if self.doc.references.is_empty() {
            return;
        }
        let width = if self.doc.references.len() < 100 {
            "99"
        } else {
            "999"
        };
        let mut lines = format!("\\begin{{thebibliography}}{{{width}}}\n");
        for (i, r) in self.doc.references.iter().enumerate() {
            let key = cite_key(&r.key).unwrap_or_else(|| format!("ref-{}", i + 1));
            lines.push_str(&format!(
                "\\bibitem{{{key}}} {}\n",
                one_line(&escape(r.text.trim()))
            ));
        }
        lines.push_str("\\end{thebibliography}");
        self.item(&lines);
    }

    /// The source text and, if wanted, the translation of one unit.
    fn unit(&mut self, id: &str, source: &str) -> Unit {
        // Source text comes from the parser, whose placeholders always restore.
        let original = self.restore(source).unwrap_or_else(|_| escape(source));
        if self.options.language == ExportLanguage::Original {
            return Unit {
                original,
                translated: None,
                review: false,
            };
        }
        let stored = self.translations.get(id);
        let translated = stored.and_then(|t| self.restore(&t.text).ok());
        let review = stored.is_some_and(|t| {
            t.status == TranslationStatus::NeedsReview && t.origin != TranslationOrigin::Human
        });
        if translated.is_none() {
            self.untranslated.push(id.to_owned());
        }
        Unit {
            original,
            translated,
            review,
        }
    }

    /// The text to write for a unit, and the comment line to put before it.
    fn chosen(&self, unit: &Unit) -> (Option<&'static str>, String) {
        match (&unit.translated, self.options.language) {
            (_, ExportLanguage::Original) => (None, unit.original.clone()),
            (Some(t), _) => (unit.review.then_some(REVIEW_MARK), t.clone()),
            (None, _) => (Some(UNTRANSLATED_MARK), unit.original.clone()),
        }
    }

    /// In a bilingual project, the original under its translation, in small italics.
    fn original_below(&self, unit: &Unit) -> Option<String> {
        (self.options.language == ExportLanguage::Bilingual && unit.translated.is_some())
            .then(|| format!("{{\\small\\itshape {}\\par}}", unit.original.trim()))
    }

    fn restore(&self, text: &str) -> Result<String, RestoreError> {
        placeholder::restore_with(text, &self.doc.placeholders, escape, placeholder_latex)
    }
}

/// How a placeholder is written back (see the module docs).
pub(crate) fn placeholder_latex(p: &Placeholder, closing: bool) -> String {
    let value = p.value.trim();
    match p.kind {
        PlaceholderKind::Format if closing => "}".to_owned(),
        PlaceholderKind::Format => match value {
            style::BOLD => "\\textbf{",
            style::UNDERLINE => "\\underline{",
            _ => "\\emph{",
        }
        .to_owned(),
        PlaceholderKind::MathInline => format!("\\({}\\)", math_symbols(value)),
        PlaceholderKind::Citation => {
            let keys: Vec<String> = last_group(value)
                .unwrap_or(value)
                .split(',')
                .filter_map(cite_key)
                .collect();
            if keys.is_empty() {
                "[?]".to_owned()
            } else {
                format!("\\cite{{{}}}", keys.join(","))
            }
        }
        PlaceholderKind::Ref => format!("[{}]", escape(last_group(value).unwrap_or(value).trim())),
        PlaceholderKind::Url => {
            let safe = !value.is_empty()
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ":/.-?=+@,;!*'()".contains(c));
            if safe {
                format!("\\url{{{value}}}")
            } else {
                format!("\\texttt{{{}}}", escape(value))
            }
        }
        PlaceholderKind::CodeInline => format!("\\texttt{{{}}}", escape(&unescape_latex(value))),
    }
}

/// A citation key as LaTeX can read it, or `None` when it has characters that would break
/// `\cite` or `\bibitem`.
fn cite_key(key: &str) -> Option<String> {
    let key = key.trim();
    let bad = key.is_empty()
        || key
            .chars()
            .any(|c| c.is_whitespace() || "{}%#\\,~".contains(c) || c.is_control());
    (!bad).then(|| key.to_owned())
}

/// The cells of a Markdown table row (`| a | b |`), split on `|` but not on `\|`.
fn split_row(line: &str) -> Vec<String> {
    let inner = line.strip_prefix('|').unwrap_or(line);
    let inner = match inner.strip_suffix('|') {
        Some(rest) if !rest.ends_with('\\') => rest,
        _ => inner,
    };
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cell.push_str("\\|");
                chars.next();
            }
            '|' => cells.push(std::mem::take(&mut cell).trim().to_owned()),
            c => cell.push(c),
        }
    }
    cells.push(cell.trim().to_owned());
    cells
}

/// A cell of a table's rule row: `---`, `:--`, `--:` or `:-:`.
fn is_rule_cell(cell: &str) -> bool {
    let inner = cell.trim().trim_start_matches(':').trim_end_matches(':');
    !inner.is_empty() && inner.chars().all(|c| c == '-')
}

/// The lowercase extension of a path.
fn extension(path: &str) -> String {
    path.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Text inside a command's argument: no blank lines (a paragraph break there is an error).
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` without a leading section number (`3`, `2.1.`, `A.2`, `IV.`).
fn strip_number(text: &str) -> &str {
    let Some((first, rest)) = text.split_once(' ') else {
        return text;
    };
    let parts: Vec<&str> = first.trim_end_matches('.').split('.').collect();
    let numbered = parts.iter().enumerate().all(|(i, p)| {
        !p.is_empty()
            && (p.chars().all(|c| c.is_ascii_digit())
                || (i == 0 && p.len() == 1 && p.chars().all(|c| c.is_ascii_uppercase()))
                || (i == 0 && p.chars().all(|c| "IVX".contains(c))))
    });
    let rest = rest.trim_start();
    if numbered && !rest.is_empty() {
        rest
    } else {
        text
    }
}

/// Unicode math symbols (as the PDF parser writes them) as LaTeX commands, so the math fonts
/// of any engine have them.
fn math_symbols(math: &str) -> String {
    let mut out = String::with_capacity(math.len());
    for c in math.chars() {
        match math_command(c) {
            Some(command) => {
                out.push_str(command);
                // `\alpha x`, not `\alphax`.
                if command.ends_with(|c: char| c.is_ascii_alphabetic()) {
                    out.push(' ');
                }
            }
            None => out.push(c),
        }
    }
    out
}

pub(crate) fn math_command(c: char) -> Option<&'static str> {
    Some(match c {
        'α' => "\\alpha",
        'β' => "\\beta",
        'γ' => "\\gamma",
        'δ' => "\\delta",
        'ε' | 'ϵ' => "\\epsilon",
        'ζ' => "\\zeta",
        'η' => "\\eta",
        'θ' => "\\theta",
        'ϑ' => "\\vartheta",
        'ι' => "\\iota",
        'κ' => "\\kappa",
        'λ' => "\\lambda",
        'μ' | 'µ' => "\\mu",
        'ν' => "\\nu",
        'ξ' => "\\xi",
        'π' => "\\pi",
        'ρ' => "\\rho",
        'σ' => "\\sigma",
        'ς' => "\\varsigma",
        'τ' => "\\tau",
        'υ' => "\\upsilon",
        'φ' => "\\phi",
        'ϕ' => "\\phi",
        'χ' => "\\chi",
        'ψ' => "\\psi",
        'ω' => "\\omega",
        'Γ' => "\\Gamma",
        'Δ' | '∆' => "\\Delta",
        'Θ' => "\\Theta",
        'Λ' => "\\Lambda",
        'Ξ' => "\\Xi",
        'Π' => "\\Pi",
        'Σ' => "\\Sigma",
        'Φ' => "\\Phi",
        'Ψ' => "\\Psi",
        'Ω' | '\u{2126}' => "\\Omega",
        '≤' => "\\leq",
        '≥' => "\\geq",
        '≠' => "\\neq",
        '≈' => "\\approx",
        '≡' => "\\equiv",
        '∼' => "\\sim",
        '≃' => "\\simeq",
        '∝' => "\\propto",
        '≪' => "\\ll",
        '≫' => "\\gg",
        '±' => "\\pm",
        '∓' => "\\mp",
        '×' => "\\times",
        '·' | '⋅' => "\\cdot",
        '÷' => "\\div",
        '∗' => "\\ast",
        '∘' => "\\circ",
        '⊕' => "\\oplus",
        '⊗' => "\\otimes",
        '⊖' => "\\ominus",
        '⊘' => "\\oslash",
        '⊙' => "\\odot",
        '⨀' => "\\bigodot",
        '⨁' => "\\bigoplus",
        '⨂' => "\\bigotimes",
        '⋃' => "\\bigcup",
        '⋂' => "\\bigcap",
        '⋄' => "\\diamond",
        '⊥' => "\\perp",
        '∥' => "\\parallel",
        '≍' => "\\asymp",
        '≺' => "\\prec",
        '≻' => "\\succ",
        '⪯' => "\\preceq",
        '⪰' => "\\succeq",
        '⌈' => "\\lceil",
        '⌉' => "\\rceil",
        '⌊' => "\\lfloor",
        '⌋' => "\\rfloor",
        '†' => "\\dagger",
        '‡' => "\\ddagger",
        '•' => "\\bullet",
        '−' => "-",
        '∞' => "\\infty",
        '∂' => "\\partial",
        '∇' => "\\nabla",
        '∑' => "\\sum",
        '∏' => "\\prod",
        '∫' => "\\int",
        '√' => "\\surd",
        '∈' => "\\in",
        '∉' => "\\notin",
        '∋' => "\\ni",
        '⊂' => "\\subset",
        '⊆' => "\\subseteq",
        '⊃' => "\\supset",
        '⊇' => "\\supseteq",
        '∪' => "\\cup",
        '∩' => "\\cap",
        '∅' => "\\emptyset",
        '∀' => "\\forall",
        '∃' => "\\exists",
        '¬' => "\\neg",
        '∧' => "\\wedge",
        '∨' => "\\vee",
        '→' => "\\to",
        '←' => "\\leftarrow",
        '↔' => "\\leftrightarrow",
        '⇒' => "\\Rightarrow",
        '⇐' => "\\Leftarrow",
        '⇔' => "\\Leftrightarrow",
        '↦' => "\\mapsto",
        '⟨' => "\\langle",
        '⟩' => "\\rangle",
        '‖' => "\\|",
        '…' => "\\ldots",
        '⋯' => "\\cdots",
        '′' => "'",
        'ℓ' => "\\ell",
        'ℝ' => "\\mathbb{R}",
        'ℕ' => "\\mathbb{N}",
        'ℤ' => "\\mathbb{Z}",
        'ℚ' => "\\mathbb{Q}",
        'ℂ' => "\\mathbb{C}",
        '□' => "\\square",
        '■' => "\\blacksquare",
        '△' => "\\triangle",
        '▲' => "\\blacktriangle",
        '⋆' => "\\star",
        '★' => "\\bigstar",
        '✓' => "\\checkmark",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_that_text_fonts_lack_are_set_as_math() {
        assert_eq!(escape("a ≤ b"), "a \\ensuremath{\\leq} b");
        assert_eq!(escape("★"), "\\ensuremath{\\bigstar}");
        // Text fonts have these.
        assert_eq!(escape("−5 – ế"), "−5 – ế");
        assert_eq!(escape("50%"), "50\\%");
    }
}
