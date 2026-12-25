//! LaTeX source → [`Document`] (architecture.md, section 5.1).
//!
//! A pragmatic parser for arXiv-style papers, not a TeX engine:
//! - `\input`/`\include` are expanded (paths confined to the project), comments,
//!   `\iffalse…\fi` and `comment` environments removed.
//! - Sections (`\section` … `\paragraph`), the abstract, paragraphs, figures, tables,
//!   display math, code listings, lists and the bibliography (inline or `.bbl`) become
//!   sections and blocks with stable IDs.
//! - Inline math, citations, refs, URLs and inline code become placeholders.
//! - Formatting is dropped; footnotes become paragraphs after the paragraph citing them.
//! - User macros (`\newcommand`, `\def`, `\DeclareMathOperator`, with or without
//!   arguments) are expanded over the whole source first, in text and in math.
//!
//! Anything that cannot be handled is reported as a [`LatexWarning`], never silently lost.

mod acronyms;
mod drawing;
mod files;
mod inline;
pub(crate) use inline::tidy;
pub mod inplace;
mod macros;
mod names;
mod scan;

use std::collections::{BTreeSet, HashMap};
use std::fmt;

pub(crate) use files::normalize;
pub use files::{DirSource, SourceFiles, strip_comments};

use self::inline::Inline;
use self::scan::{
    command_name, env_end, find_unescaped, group, optional, remove_command, skip_groups,
    skip_optionals, skip_star, split_top,
};
use crate::placeholder::PlaceholderAllocator;
use crate::schema::{
    Block, Document, FigureLabel, LabelKind, Reference, SCHEMA_VERSION, Section, Source,
    SourceKind, label_id,
};

/// Name of this parser in `parse_cache`.
pub const PARSER_NAME: &str = "latex";

/// Version of this parser's output, part of the `parse_cache` key.
///
/// Bump it in any change that alters the Document or the warnings produced for
/// the same source, so cached results of the old parser are not reused.
pub const PARSER_VERSION: &str = "8";

/// Identity of the document being imported.
#[derive(Debug, Clone)]
pub struct LatexMeta {
    /// Content-addressed document ID (`sha256:…`), computed by the caller.
    pub doc_id: String,
    /// Source reference, e.g. the arXiv ID.
    pub source_ref: String,
}

/// A parsed document and everything the parser could not handle.
#[derive(Debug, Clone)]
pub struct LatexImport {
    pub document: Document,
    pub warnings: Vec<LatexWarning>,
}

/// Fatal import errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LatexError {
    #[error("main file {path:?} not found")]
    MissingMain { path: String },
    #[error("no \\begin{{document}} found")]
    NoDocumentBody,
}

/// Non-fatal problems, shown to the user after import.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LatexWarning {
    MissingInput {
        path: String,
    },
    UnsafePath {
        path: String,
    },
    IncludeCycle {
        path: String,
    },
    IncludeTooDeep {
        path: String,
    },
    UnclosedEnvironment {
        name: String,
    },
    UnclosedMath,
    MissingTitle,
    MissingBibliography,
    /// An `\includegraphics` file that is not in the source; the block keeps the
    /// path as written.
    MissingGraphic {
        path: String,
    },
    /// Pictures drawn in LaTeX (TikZ, pgfplots…), which cannot be rendered. A figure
    /// keeps its caption, without an image.
    DrawingsSkipped {
        count: usize,
    },
    /// Commands the parser does not know; they were dropped (their `{…}` text kept).
    UnknownCommands {
        names: Vec<String>,
    },
    /// Macro expansion hit its depth, count or size limit (e.g. a self-referencing
    /// macro); later uses were left unexpanded.
    MacroExpansionLimit {
        name: String,
    },
    /// Macro definitions that cannot be expanded (delimited `\def` parameters); dropped.
    UnsupportedMacros {
        names: Vec<String>,
    },
}

impl fmt::Display for LatexWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingInput { path } => write!(f, "included file {path:?} not found"),
            Self::UnsafePath { path } => write!(f, "refused include path {path:?}"),
            Self::IncludeCycle { path } => write!(f, "include cycle at {path:?}"),
            Self::IncludeTooDeep { path } => write!(f, "includes nested too deep at {path:?}"),
            Self::UnclosedEnvironment { name } => write!(f, "environment {name:?} is not closed"),
            Self::UnclosedMath => write!(f, "display math is not closed"),
            Self::MissingTitle => write!(f, "no \\title found"),
            Self::MissingBibliography => write!(f, "bibliography (.bbl) not found"),
            Self::MissingGraphic { path } => write!(f, "figure file {path:?} not found"),
            Self::DrawingsSkipped { count } => {
                write!(f, "{count} drawing(s) made in LaTeX were not rendered")
            }
            Self::MacroExpansionLimit { name } => {
                write!(f, "macro expansion stopped at \\{name} (limit reached)")
            }
            Self::UnsupportedMacros { names } => {
                write!(f, "macro definitions not supported: {}", names.join(", "))
            }
            Self::UnknownCommands { names } => {
                write!(f, "unknown commands dropped: {}", names.join(", "))
            }
        }
    }
}

/// Parses the project whose main file is `main` (e.g. `main.tex`).
pub fn parse_project(
    files: &dyn SourceFiles,
    main: &str,
    meta: LatexMeta,
) -> Result<LatexImport, LatexError> {
    let mut warnings = Vec::new();
    let main_path = files::normalize("", main).ok_or_else(|| LatexError::MissingMain {
        path: main.to_owned(),
    })?;
    let source =
        files::expand(files, &main_path, &mut warnings).ok_or_else(|| LatexError::MissingMain {
            path: main.to_owned(),
        })?;
    let source = files::strip_disabled(&source);
    // Acronyms the paper defines in its own `.sty` files, read before the source.
    let source = files::package_acronyms(files, &main_path, &source) + &source;
    let expanded = macros::expand(&source);
    warnings.extend(expanded.warnings);
    let source = expanded.text;

    let begin = source
        .find("\\begin{document}")
        .ok_or(LatexError::NoDocumentBody)?;
    let body_start = begin + "\\begin{document}".len();
    let body_end = source[body_start..]
        .find("\\end{document}")
        .map_or(source.len(), |r| body_start + r);

    let stem = main_path
        .strip_suffix(".tex")
        .unwrap_or(&main_path)
        .to_owned();

    let mut builder = Builder {
        files,
        bbl_stem: stem,
        graphics_dirs: graphics_dirs(&main_path, &source),
        drawings: 0,
        alloc: PlaceholderAllocator::new(),
        sections: Vec::new(),
        current: None,
        references: Vec::new(),
        bibliography_requested: false,
        warnings,
        unknown: BTreeSet::new(),
    };

    let title = builder.title(&source);
    let authors = builder.authors(&source);
    builder.body(&source[body_start..body_end]);
    if builder.bibliography_requested && builder.references.is_empty() {
        builder.warnings.push(LatexWarning::MissingBibliography);
    }

    let mut warnings = builder.warnings;
    if title.is_empty() {
        warnings.push(LatexWarning::MissingTitle);
    }
    if builder.drawings > 0 {
        warnings.push(LatexWarning::DrawingsSkipped {
            count: builder.drawings,
        });
    }
    if !builder.unknown.is_empty() {
        warnings.push(LatexWarning::UnknownCommands {
            names: builder.unknown.into_iter().collect(),
        });
    }

    Ok(LatexImport {
        document: Document {
            schema_version: SCHEMA_VERSION,
            doc_id: meta.doc_id,
            source: Source {
                kind: SourceKind::ArxivLatex,
                reference: meta.source_ref,
            },
            title,
            authors,
            sections: builder.sections,
            placeholders: builder.alloc.into_placeholders(),
            references: builder.references,
        },
        warnings,
    })
}

/// Parses a single self-contained `.tex` text.
pub fn parse_str(tex: &str, meta: LatexMeta) -> Result<LatexImport, LatexError> {
    let mut files = HashMap::new();
    files.insert("main.tex".to_owned(), tex.to_owned());
    parse_project(&files, "main.tex", meta)
}

const DISPLAY_INNER: &[&str] = &["equation", "displaymath", "math"];
const DISPLAY_FULL: &[&str] = &[
    "align", "gather", "multline", "eqnarray", "flalign", "alignat", "dmath",
];
const FIGURES: &[&str] = &["figure", "wrapfigure", "SCfigure", "subfigure"];
const TABLES: &[&str] = &["table", "wraptable"];
const TABULARS: &[&str] = &["tabular", "tabularx", "tabulary", "longtable", "tabu"];
/// Environments that draw a picture; their content is code, not text.
const DRAWINGS: &[&str] = &[
    "tikzpicture",
    "pgfpicture",
    "picture",
    "tikzcd",
    "circuitikz",
    "forest",
];
/// Extensions tried for an `\includegraphics` path without one, in pdfTeX's order.
const GRAPHICS_EXTENSIONS: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "PDF", "PNG", "JPG", "JPEG", "eps", "ps", "svg",
];
const CODE: &[&str] = &[
    "verbatim",
    "Verbatim",
    "lstlisting",
    "minted",
    "algorithm",
    "algorithmic",
    "algorithm2e",
];
const LISTS: &[&str] = &[
    "itemize",
    "enumerate",
    "description",
    "compactitem",
    "compactenum",
];

struct Builder<'a> {
    files: &'a dyn SourceFiles,
    bbl_stem: String,
    /// Directories searched for figure files, in order.
    graphics_dirs: Vec<String>,
    /// Drawings found so far; see [`LatexWarning::DrawingsSkipped`].
    drawings: usize,
    alloc: PlaceholderAllocator,
    sections: Vec<Section>,
    current: Option<usize>,
    references: Vec<Reference>,
    bibliography_requested: bool,
    warnings: Vec<LatexWarning>,
    unknown: BTreeSet<String>,
}

impl Builder<'_> {
    // ----- conversion helpers -----

    fn text(&mut self, s: &str) -> inline::InlineText {
        Inline::new(Some(&mut self.alloc), &mut self.unknown).convert(s)
    }

    fn plain(&mut self, s: &str) -> String {
        Inline::new(None, &mut self.unknown).convert(s).text
    }

    // ----- front matter -----

    fn title(&mut self, source: &str) -> String {
        find_command(source, "title")
            .map(|t| self.plain(&remove_command(&t, "thanks")))
            .unwrap_or_default()
    }

    /// Author names from every `\author{…}`.
    ///
    /// Groups are separated by `\and`/`\And`/`\AND`. In each group the first line
    /// (up to `\\`) holds names; a following line holds more names only if it uses
    /// a name separator (`\quad`, `\qquad`, `\hspace`, `~ ~`), otherwise it is an
    /// affiliation or e-mail and ends the group. Names on one line are split at
    /// those separators, and at commas and "and" (see [`names::split_names`]); a
    /// list of names that ends with a comma goes on in the next line. Footnote
    /// marks and math (`Shen$^*$`) are removed.
    fn authors(&mut self, source: &str) -> Vec<String> {
        const GROUP_SEPS: &[&str] = &["and", "And", "AND"];
        const NAME_SEPS: &[&str] = &["quad", "qquad", "hspace"];
        let mut authors = Vec::new();
        let mut pos = 0;
        while let Some((arg, end)) = find_command_from(source, "author", pos) {
            pos = end;
            let arg = [
                "thanks",
                "footnote",
                "footnotemark",
                "inst",
                "affiliation",
                "email",
                "orcid",
                "textsuperscript",
            ]
            .iter()
            .fold(arg, |acc, cmd| remove_command(&acc, cmd));
            let arg = scan::tilde_runs_to_quad(&arg);
            for group in scan::split_at_commands(&arg, GROUP_SEPS, false) {
                // The line before was a comma-separated list that is not finished.
                let mut unfinished = false;
                for (index, line) in split_top(group, true).into_iter().enumerate() {
                    // Names may sit inside a formatting group: `\textbf{A \quad B}`.
                    let parts: Vec<String> = scan::split_at_commands(line, NAME_SEPS, true)
                        .into_iter()
                        .map(|raw| self.plain(&scan::strip_dollar_math(raw)))
                        .collect();
                    let text = parts.join(" ");
                    let continues = unfinished && names::only_names(&text);
                    if index > 0 && parts.len() < 2 && !continues {
                        break;
                    }
                    let found: Vec<String> =
                        parts.iter().flat_map(|p| names::split_names(p)).collect();
                    unfinished = names::is_unfinished(&text) && (continues || found.len() > 1);
                    authors.extend(found);
                }
            }
        }
        authors
    }

    // ----- sections and blocks -----

    fn start_section(&mut self, heading: String, level: u8) {
        let id = format!("s{}", self.sections.len() + 1);
        self.sections.push(Section {
            id,
            heading,
            level,
            blocks: Vec::new(),
        });
        self.current = Some(self.sections.len() - 1);
    }

    /// Adds a block, creating an untitled section if none is open. Returns its ID.
    fn push_block(&mut self, make: impl FnOnce(String) -> Block) -> String {
        if self.current.is_none() {
            self.start_section(String::new(), 1);
        }
        let index = self.current.unwrap_or(0);
        let section = &mut self.sections[index];
        let id = format!("{}.b{}", section.id, section.blocks.len() + 1);
        section.blocks.push(make(id.clone()));
        id
    }

    fn paragraph(&mut self, raw: &str) {
        if raw.trim().is_empty() {
            return;
        }
        let converted = self.text(raw);
        if !converted.text.is_empty() {
            let text = converted.text;
            self.push_block(|id| Block::Paragraph {
                id,
                text,
                page: None,
            });
        }
        for note in converted.footnotes {
            self.paragraph(&note);
        }
    }

    fn flush(&mut self, buf: &mut String) {
        let raw = std::mem::take(buf);
        self.paragraph(&raw);
    }

    /// Walks body text, emitting sections and blocks.
    fn body(&mut self, s: &str) {
        let mut buf = String::new();
        let mut i = 0;
        while i < s.len() {
            let rest = &s[i..];
            if rest.starts_with('\\') {
                i = self.body_command(s, i, &mut buf);
            } else if rest.starts_with("$$") {
                self.flush(&mut buf);
                match find_unescaped(s, i + 2, "$$") {
                    Some(stop) => {
                        self.equation(s[i + 2..stop].to_owned());
                        i = stop + 2;
                    }
                    None => {
                        self.warnings.push(LatexWarning::UnclosedMath);
                        i = s.len();
                    }
                }
            } else if rest.starts_with('$') {
                // Copy inline math through untouched so its content is not read as structure.
                let end = find_unescaped(s, i + 1, "$").map_or(i + 1, |e| e + 1);
                buf.push_str(&s[i..end]);
                i = end;
            } else if let Some(len) = blank_line(rest) {
                self.flush(&mut buf);
                i += len;
            } else {
                let c = rest.chars().next().unwrap_or(' ');
                buf.push(c);
                i += c.len_utf8();
            }
        }
        self.flush(&mut buf);
    }

    fn body_command(&mut self, s: &str, i: usize, buf: &mut String) -> usize {
        let (name, after) = command_name(s, i + 1);
        let level = match name {
            "part" | "chapter" | "section" => Some(1),
            "subsection" => Some(2),
            "subsubsection" => Some(3),
            "paragraph" | "subparagraph" => Some(4),
            _ => None,
        };
        if let Some(level) = level {
            let p = skip_optionals(s, skip_star(s, after));
            if let Some(g) = group(s, p) {
                self.flush(buf);
                let heading = self.text(g.text(s)).text;
                self.start_section(heading, level);
                return g.end;
            }
        }
        match name {
            "begin" => self.environment(s, i, after, buf),
            "[" => {
                self.flush(buf);
                match s[after..].find("\\]") {
                    Some(rel) => {
                        self.equation(s[after..after + rel].to_owned());
                        after + rel + 2
                    }
                    None => {
                        self.warnings.push(LatexWarning::UnclosedMath);
                        s.len()
                    }
                }
            }
            "(" => {
                let end = s[after..].find("\\)").map_or(after, |r| after + r + 2);
                buf.push_str(&s[i..end]);
                end
            }
            "verb" => {
                // Copy `\verb|…|` through untouched.
                let p = skip_star(s, after);
                let end = s[p..]
                    .chars()
                    .next()
                    .and_then(|d| {
                        s[p + d.len_utf8()..]
                            .find(d)
                            .map(|r| p + d.len_utf8() + r + d.len_utf8())
                    })
                    .unwrap_or(p);
                buf.push_str(&s[i..end]);
                end
            }
            "par" | "item" => {
                self.flush(buf);
                skip_optionals(s, after)
            }
            "bibliography" => {
                self.flush(buf);
                let end = group(s, after).map_or(after, |g| g.end);
                let args = group(s, after)
                    .map(|g| g.text(s).to_owned())
                    .unwrap_or_default();
                self.load_bbl(&args);
                end
            }
            "printbibliography" => {
                self.flush(buf);
                self.load_bbl("");
                skip_optionals(s, after)
            }
            "title" | "author" | "date" | "thanks" | "label" | "bibliographystyle" => {
                skip_groups(s, skip_optionals(s, skip_star(s, after)), 1)
            }
            "pgfplotsset" | "tikzset" | "usetikzlibrary" | "usepgfplotslibrary"
            | "graphicspath" => skip_groups(s, after, 1),
            "maketitle" | "appendix" | "newpage" | "clearpage" | "cleardoublepage"
            | "tableofcontents" | "listoffigures" | "listoftables" => {
                self.flush(buf);
                after
            }
            _ => {
                buf.push_str(&s[i..after]);
                after
            }
        }
    }

    fn environment(&mut self, s: &str, i: usize, after: usize, buf: &mut String) -> usize {
        let Some(name_group) = group(s, after) else {
            buf.push_str(&s[i..after]);
            return after;
        };
        let name = name_group.text(s).trim().to_owned();
        let inner_start = name_group.end;
        let (inner_end, end) = match env_end(s, inner_start, &name) {
            Some(found) => found,
            None => {
                self.warnings
                    .push(LatexWarning::UnclosedEnvironment { name: name.clone() });
                (s.len(), s.len())
            }
        };
        let inner = &s[inner_start..inner_end];
        let base = name.trim_end_matches('*');

        self.flush(buf);
        match base {
            "abstract" => {
                self.start_section("Abstract".to_owned(), 1);
                self.body(inner);
                self.current = None;
            }
            b if DISPLAY_INNER.contains(&b) => self.equation(inner.to_owned()),
            b if DISPLAY_FULL.contains(&b) => {
                self.equation(format!("\\begin{{{name}}}{inner}\\end{{{name}}}"))
            }
            b if FIGURES.contains(&b) => self.figure(skip_env_args(base, inner)),
            b if TABLES.contains(&b) => self.table(skip_env_args(base, inner)),
            b if TABULARS.contains(&b) => {
                let markdown = tabular_markdown(self, &s[i..end]).unwrap_or_default();
                self.push_block(|id| Block::Table {
                    id,
                    markdown,
                    caption: None,
                    page: None,
                    labels: Vec::new(),
                });
            }
            b if CODE.contains(&b) => self.code(base, inner),
            b if DRAWINGS.contains(&b) => {
                self.drawings += 1;
                // A drawing outside a figure becomes a figure of its own if it has words.
                let texts = self.drawing_labels(base, inner);
                if !texts.is_empty() {
                    self.push_block(|id| Block::Figure {
                        labels: figure_labels(&id, texts),
                        id,
                        caption: None,
                        asset: None,
                        page: None,
                    });
                }
            }
            b if LISTS.contains(&b) => self.list(base, inner),
            "thebibliography" => self.bibliography(inner),
            "comment" => {}
            _ => {
                // Transparent environments: center, minipage, quote, theorem, proof…
                self.body(skip_env_args(base, inner));
            }
        }
        end
    }

    fn equation(&mut self, latex: String) {
        let latex = remove_command(&latex, "label").trim().to_owned();
        if latex.is_empty() {
            return;
        }
        self.push_block(|id| Block::Equation {
            id,
            latex,
            page: None,
        });
    }

    fn caption(&mut self, inner: &str) -> Option<String> {
        let raw = find_command(inner, "caption")?;
        let converted = self.text(&raw);
        Some(converted.text).filter(|c| !c.is_empty())
    }

    /// A figure becomes one `figure` block per image, in source order.
    ///
    /// A sub-figure's own caption (`subfigure`/`minipage` with `\caption`,
    /// `\subfloat[…]`, `\subcaptionbox{…}`) goes on its last image, prefixed
    /// `(a)`, `(b)`… A sub-figure without an image, such as a drawing, becomes a
    /// block with only its caption. The figure's caption goes on the last image if it has no
    /// caption yet, otherwise on an extra block without an asset.
    ///
    /// The words of a drawing (see [`drawing`]) become the labels of its sub-figure's last
    /// block; a drawing outside any sub-figure is a unit of its own, kept only when it has
    /// labels.
    fn figure(&mut self, inner: &str) {
        self.drawings += count_drawings(inner);
        let parts = figure_parts(inner);
        let main = self.caption(&parts.rest);
        let mut figures: Vec<(Option<String>, Option<String>, Vec<String>)> = Vec::new();
        let mut letter = b'a';
        for unit in parts.units {
            let labels = self.labels_in(&unit.body);
            let caption = unit.caption.and_then(|raw| {
                let text = self.text(&raw).text;
                (!text.is_empty()).then(|| {
                    let label = char::from(letter);
                    letter = letter.saturating_add(1).min(b'z');
                    format!("({label}) {text}")
                })
            });
            if unit.images.is_empty() {
                if caption.is_some() || !labels.is_empty() {
                    figures.push((None, caption, labels));
                }
                continue;
            }
            let count = unit.images.len();
            let mut labels = Some(labels);
            for (index, image) in unit.images.into_iter().enumerate() {
                let last = index + 1 == count;
                figures.push((
                    Some(self.graphic(&image)),
                    if last { caption.clone() } else { None },
                    if last {
                        labels.take().unwrap_or_default()
                    } else {
                        Vec::new()
                    },
                ));
            }
        }
        match figures.last_mut() {
            Some((_, caption @ None, _)) => *caption = main,
            Some(_) if main.is_some() => figures.push((None, main, Vec::new())),
            Some(_) => {}
            None => figures.push((None, main, Vec::new())),
        }
        for (asset, caption, texts) in figures {
            self.push_block(|id| Block::Figure {
                labels: figure_labels(&id, texts),
                id,
                caption,
                asset,
                page: None,
            });
        }
    }

    /// The labels of every drawing in `s`, converted like paragraphs.
    fn labels_in(&mut self, s: &str) -> Vec<String> {
        drawings_in(s)
            .into_iter()
            .flat_map(|(env, start, end)| self.drawing_labels(env, &s[start..end]))
            .collect()
    }

    /// The labels of one drawing, `inner` being its body: the texts that are words
    /// ([`drawing::is_words`]), with placeholders.
    fn drawing_labels(&mut self, env: &str, inner: &str) -> Vec<String> {
        let mut texts = Vec::new();
        for (start, end) in drawing::label_spans(env, inner) {
            let raw = &inner[start..end];
            // A first pass on its own allocator, so labels that are not words leave no
            // placeholders (or unknown commands) behind.
            let mut probe_alloc = PlaceholderAllocator::new();
            let mut probe_unknown = BTreeSet::new();
            let probe = Inline::new(Some(&mut probe_alloc), &mut probe_unknown).convert(raw);
            if !drawing::is_words(&probe.text) || drawing::is_macro_call(raw, &probe_unknown) {
                continue;
            }
            let text = self.text(raw).text;
            if !text.is_empty() {
                texts.push(text);
            }
        }
        texts
    }

    /// Finds the file of an `\includegraphics` path, adding the extension LaTeX would.
    /// Returns its path relative to the project root, or the path as written (with
    /// a warning) if there is no such file.
    fn graphic(&mut self, written: &str) -> String {
        let found = resolve_graphic(self.files, &self.graphics_dirs, written);
        found.unwrap_or_else(|| {
            let warning = LatexWarning::MissingGraphic {
                path: written.to_owned(),
            };
            if !self.warnings.contains(&warning) {
                self.warnings.push(warning);
            }
            written.to_owned()
        })
    }

    fn table(&mut self, inner: &str) {
        let caption = self.caption(inner);
        let markdown = tabular_markdown(self, inner).unwrap_or_default();
        self.push_block(|id| Block::Table {
            id,
            markdown,
            caption,
            page: None,
            labels: Vec::new(),
        });
    }

    fn code(&mut self, base: &str, inner: &str) {
        let (lang, body) = match base {
            "lstlisting" => match optional(inner, 0) {
                Some(g) => (listing_language(g.text(inner)), &inner[g.end..]),
                None => (None, inner),
            },
            "minted" => {
                let p = skip_optionals(inner, 0);
                match group(inner, p) {
                    Some(g) => (Some(g.text(inner).trim().to_lowercase()), &inner[g.end..]),
                    None => (None, inner),
                }
            }
            _ => (None, inner),
        };
        let text = body
            .trim_start_matches([' ', '\t', '\r'])
            .trim_start_matches('\n')
            .trim_end()
            .to_owned();
        self.push_block(|id| Block::Code {
            id,
            lang,
            text,
            page: None,
        });
    }

    fn list(&mut self, base: &str, inner: &str) {
        for (label, content) in split_items(inner) {
            match label.filter(|_| base == "description") {
                Some(label) => self.body(&format!("{label}: {content}")),
                None => self.body(content),
            }
        }
    }

    fn bibliography(&mut self, inner: &str) {
        // (start of `\bibitem`, key, start of entry text)
        let mut items: Vec<(usize, String, usize)> = Vec::new();
        let mut pos = 0;
        while let Some((at, after)) = next_command(inner, pos, "bibitem") {
            let p = skip_optionals(inner, after);
            match group(inner, p) {
                Some(g) => {
                    items.push((at, g.text(inner).trim().to_owned(), g.end));
                    pos = g.end;
                }
                None => pos = after,
            }
        }
        let ends: Vec<usize> = items
            .iter()
            .skip(1)
            .map(|(at, _, _)| *at)
            .chain([inner.len()])
            .collect();
        for ((_, key, start), end) in items.into_iter().zip(ends) {
            let raw = inner[start..end].replace("\\newblock", " ");
            let text = self.plain(&raw);
            self.references.push(Reference { key, text });
        }
    }

    fn load_bbl(&mut self, args: &str) {
        self.bibliography_requested = true;
        if !self.references.is_empty() {
            return;
        }
        let mut candidates = vec![format!("{}.bbl", self.bbl_stem)];
        candidates.extend(
            args.split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(|a| format!("{a}.bbl")),
        );
        let found = candidates
            .iter()
            .find_map(|c| files::normalize("", c).and_then(|p| self.files.read(&p)));
        let Some(bbl) = found else { return };
        let bbl = files::strip_comments(&bbl);
        if let Some(start) = bbl.find("\\begin{thebibliography}") {
            let p = skip_groups(&bbl, start + "\\begin{thebibliography}".len(), 1);
            let stop = env_end(&bbl, p, "thebibliography").map_or(bbl.len(), |(s, _)| s);
            self.bibliography(&bbl[p..stop]);
        }
    }
}

/// Length of a blank line (line break + whitespace-only line) at the start of `s`.
fn blank_line(s: &str) -> Option<usize> {
    let first = s.strip_prefix('\n').or_else(|| s.strip_prefix("\r\n"))?;
    let mut len = s.len() - first.len();
    let rest = first.trim_start_matches([' ', '\t', '\r']);
    let skipped = first.len() - rest.len();
    if !rest.starts_with('\n') {
        return None;
    }
    len += skipped;
    // Swallow the whole run of blank lines.
    let tail = rest.trim_start_matches(|c: char| c.is_whitespace());
    len += rest.len() - tail.len();
    Some(len)
}

/// Skips arguments that some environments take right after `\begin{name}`.
fn skip_env_args<'s>(base: &str, inner: &'s str) -> &'s str {
    let p = match base {
        "minipage" => skip_groups(inner, skip_optionals(inner, 0), 1),
        "wrapfigure" | "wraptable" => skip_groups(inner, skip_optionals(inner, 0), 2),
        "subfigure" | "multicols" => skip_groups(inner, skip_optionals(inner, 0), 1),
        _ => skip_optionals(inner, 0),
    };
    &inner[p..]
}

/// The file of an `\includegraphics` path, relative to the project root: tried in each
/// of `dirs`, as written and with the extensions LaTeX would add.
fn resolve_graphic(files: &dyn SourceFiles, dirs: &[String], written: &str) -> Option<String> {
    // `{fig/v1.2}.png` and `"a b".png` protect dots and spaces.
    let path = written.trim().replace(['{', '}', '"'], "");
    dirs.iter().find_map(|dir| {
        let path = files::normalize(dir, &path)?;
        std::iter::once(path.clone())
            .chain(
                GRAPHICS_EXTENSIONS
                    .iter()
                    .map(|ext| format!("{path}.{ext}")),
            )
            .find(|candidate| files.exists(candidate))
    })
}

/// The main file's directory, then its `\graphicspath` directories.
fn graphics_dirs(main_path: &str, source: &str) -> Vec<String> {
    let base = files::parent(main_path);
    let mut dirs = vec![base.to_owned()];
    if let Some(list) = find_command(source, "graphicspath") {
        let mut pos = 0;
        while let Some(g) = group(&list, pos) {
            dirs.extend(files::normalize(base, g.text(&list)));
            pos = g.end;
        }
    }
    dirs
}

/// Number of drawing environments in `s`, not counting nested ones.
fn count_drawings(s: &str) -> usize {
    drawings_in(s).len()
}

/// The drawing environments in `s`, not counting nested ones: the name and the byte range
/// of the body (without `\begin{…}`/`\end{…}`).
fn drawings_in(s: &str) -> Vec<(&str, usize, usize)> {
    let mut found = Vec::new();
    let mut pos = 0;
    while let Some((_, after)) = next_command(s, pos, "begin") {
        pos = after;
        let Some(g) = group(s, after) else { continue };
        let name = g.text(s).trim();
        if DRAWINGS.contains(&name.trim_end_matches('*')) {
            let (inner_end, end) = env_end(s, g.end, name).unwrap_or((s.len(), s.len()));
            found.push((name, g.end, inner_end));
            pos = end;
        }
    }
    found
}

/// Labels of the figure `figure_id` from their texts, numbered from 1.
fn figure_labels(figure_id: &str, texts: Vec<String>) -> Vec<FigureLabel> {
    texts
        .into_iter()
        .enumerate()
        .map(|(index, text)| FigureLabel {
            id: label_id(figure_id, index + 1),
            text,
            kind: LabelKind::Tikz,
            bbox: None,
            size: None,
            rotation: None,
            align: None,
        })
        .collect()
}

fn listing_language(options: &str) -> Option<String> {
    options.split(',').find_map(|opt| {
        let (key, value) = opt.split_once('=')?;
        (key.trim() == "language").then(|| value.trim().trim_matches(['{', '}']).to_lowercase())
    })
}

/// Position of the next `\name` command (exact name) at or after `pos`.
fn next_command(s: &str, pos: usize, name: &str) -> Option<(usize, usize)> {
    let needle = format!("\\{name}");
    let mut from = pos;
    while let Some(rel) = s[from..].find(&needle) {
        let at = from + rel;
        let (found, after) = command_name(s, at + 1);
        if found == name && !scan::is_escaped(s, at) {
            return Some((at, after));
        }
        from = after.max(at + 1);
    }
    None
}

/// First `{…}` argument of `\name` (after optional args) at or after `pos`.
fn find_command_from(s: &str, name: &str, pos: usize) -> Option<(String, usize)> {
    let mut from = pos;
    while let Some((_, after)) = next_command(s, from, name) {
        let p = skip_optionals(s, skip_star(s, after));
        if let Some(g) = group(s, p) {
            return Some((g.text(s).to_owned(), g.end));
        }
        from = after;
    }
    None
}

fn find_command(s: &str, name: &str) -> Option<String> {
    find_command_from(s, name, 0).map(|(arg, _)| arg)
}

fn find_all_commands(s: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some((arg, end)) = find_command_from(s, name, pos) {
        out.push(arg);
        pos = end;
    }
    out
}

/// Images of a figure, grouped by sub-figure.
struct FigureUnit {
    /// Raw LaTeX of the sub-figure's caption, if it has one.
    caption: Option<String>,
    images: Vec<String>,
    /// Raw LaTeX of the unit, searched for drawings.
    body: String,
}

struct FigureParts {
    /// Sub-figures and loose images, in source order.
    units: Vec<FigureUnit>,
    /// The figure without its sub-figures (and their captions).
    rest: String,
}

/// Splits a figure body into sub-figures, loose `\includegraphics` and the rest.
fn figure_parts(s: &str) -> FigureParts {
    const SUB_ENVS: &[&str] = &["subfigure", "subfigure*", "minipage"];
    let mut units = Vec::new();
    let mut rest = String::new();
    let mut copied = 0;
    let mut pos = 0;
    while let Some(rel) = s[pos..].find('\\') {
        let at = pos + rel;
        if scan::is_escaped(s, at) {
            pos = at + 1;
            continue;
        }
        let (name, after) = command_name(s, at + 1);
        let found: Option<(FigureUnit, usize)> = match name {
            "begin" => group(s, after).and_then(|g| {
                let env = g.text(s).trim();
                if DRAWINGS.contains(&env.trim_end_matches('*')) {
                    // A drawing outside any sub-figure: a unit of its own.
                    let end = env_end(s, g.end, env).map_or(s.len(), |(_, end)| end);
                    let unit = FigureUnit {
                        caption: None,
                        images: Vec::new(),
                        body: s[at..end].to_owned(),
                    };
                    return Some((unit, end));
                }
                if !SUB_ENVS.contains(&env) {
                    return None;
                }
                let (inner_end, end) = env_end(s, g.end, env)?;
                let inner = &s[g.end..inner_end];
                let images = image_paths(inner);
                // A minipage may also hold several sub-figures, or only the
                // caption of the whole figure: then it is no sub-figure itself.
                let is_unit = env != "minipage"
                    || (!has_subfigures(inner)
                        && (!images.is_empty() || count_drawings(inner) > 0));
                is_unit.then(|| {
                    let caption = find_command(inner, "caption");
                    let body = inner.to_owned();
                    (
                        FigureUnit {
                            caption,
                            images,
                            body,
                        },
                        end,
                    )
                })
            }),
            "subfloat" | "subfigure" => {
                let caption = optional(s, after).map(|g| g.text(s).to_owned());
                let body_start = skip_optionals(s, after);
                group(s, body_start).map(|body| {
                    let unit = FigureUnit {
                        caption: caption.filter(|c| !c.trim().is_empty()),
                        images: image_paths(body.text(s)),
                        body: body.text(s).to_owned(),
                    };
                    (unit, body.end)
                })
            }
            "subcaptionbox" => {
                let start = skip_optionals(s, skip_star(s, after));
                group(s, start).and_then(|caption| {
                    let body_start = skip_optionals(s, caption.end);
                    group(s, body_start).map(|body| {
                        let unit = FigureUnit {
                            caption: Some(caption.text(s).to_owned()),
                            images: image_paths(body.text(s)),
                            body: body.text(s).to_owned(),
                        };
                        (unit, body.end)
                    })
                })
            }
            "includegraphics" => {
                let start = skip_optionals(s, skip_star(s, after));
                group(s, start).map(|g| {
                    let unit = FigureUnit {
                        caption: None,
                        images: vec![g.text(s).trim().to_owned()],
                        body: String::new(),
                    };
                    (unit, g.end)
                })
            }
            _ => None,
        };
        match found {
            Some((unit, end)) => {
                rest.push_str(&s[copied..at]);
                copied = end;
                pos = end;
                if !unit.images.is_empty() || unit.caption.is_some() || !unit.body.is_empty() {
                    units.push(unit);
                }
            }
            None => pos = after.max(at + 1),
        }
    }
    rest.push_str(&s[copied..]);
    FigureParts { units, rest }
}

fn has_subfigures(s: &str) -> bool {
    [
        "\\begin{subfigure",
        "\\subfigure",
        "\\subfloat",
        "\\subcaptionbox",
    ]
    .iter()
    .any(|start| s.contains(start))
}

fn image_paths(s: &str) -> Vec<String> {
    find_all_commands(s, "includegraphics")
        .into_iter()
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Splits list content at top-level `\item`s. Returns (optional label, content).
fn split_items(s: &str) -> Vec<(Option<&str>, &str)> {
    let mut starts = Vec::new();
    let mut depth = 0usize;
    let mut pos = 0;
    while let Some(rel) = s[pos..].find('\\') {
        let at = pos + rel;
        let (name, after) = command_name(s, at + 1);
        match name {
            "begin" => depth += 1,
            "end" => depth = depth.saturating_sub(1),
            "item" if depth == 0 => starts.push((at, after)),
            _ => {}
        }
        pos = after.max(at + 1);
    }
    let mut items = Vec::new();
    for (k, &(_, after)) in starts.iter().enumerate() {
        let stop = starts.get(k + 1).map_or(s.len(), |&(at, _)| at);
        let (label, content_start) = match optional(s, after) {
            Some(g) => (Some(g.text(s)), g.end),
            None => (None, after),
        };
        items.push((label, &s[content_start..stop.max(content_start)]));
    }
    items
}

/// Converts the first tabular environment in `s` to a Markdown table.
fn tabular_markdown(builder: &mut Builder<'_>, s: &str) -> Option<String> {
    let (start, name) = TABULARS
        .iter()
        .flat_map(|t| [format!("{t}*"), (*t).to_owned()])
        .filter_map(|t| s.find(&format!("\\begin{{{t}}}")).map(|p| (p, t)))
        .min_by_key(|(p, _)| *p)?;
    let mut p = start + format!("\\begin{{{name}}}").len();
    p = skip_optionals(s, p);
    let spec_groups = if matches!(name.as_str(), "tabularx" | "tabulary" | "tabular*") {
        2
    } else {
        1
    };
    p = skip_groups(s, p, spec_groups);
    let stop = env_end(s, p, &name).map_or(s.len(), |(stop, _)| stop);

    let mut rows: Vec<Vec<String>> = Vec::new();
    for row in split_top(&s[p..stop], true) {
        let cells: Vec<String> = split_top(row, false)
            .into_iter()
            .map(|cell| builder.plain(cell).replace('|', "\\|"))
            .collect();
        if cells.iter().any(|c| !c.is_empty()) {
            rows.push(cells);
        }
    }
    let width = rows.iter().map(Vec::len).max()?;
    let line = |cells: &[String]| {
        let mut padded: Vec<&str> = cells.iter().map(String::as_str).collect();
        padded.resize(width, "");
        format!("| {} |", padded.join(" | "))
    };
    let mut out = vec![line(&rows[0]), format!("|{}", "---|".repeat(width))];
    out.extend(rows[1..].iter().map(|r| line(r)));
    Some(tidy_table(&out.join("\n")))
}

fn tidy_table(s: &str) -> String {
    s.lines()
        .map(|l| l.trim_end().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}
