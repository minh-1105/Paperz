//! Translating a paper's own LaTeX source in place.
//!
//! The translated paper keeps the paper's class, layout, figures, formulas, citations and
//! links: only the prose changes. Nothing is stored for this. The source is read again,
//! comments are blanked out (keeping every offset), and the document body is cut into the
//! same units the importer makes ([`super::parse_project`]): paragraphs, section headings,
//! captions and footnotes. Each unit is expanded with the paper's macros and converted
//! with the importer's [`Inline`], which also records the TeX behind each placeholder and
//! the commands it drops that must survive (`\label`, `\vspace`…). Units are matched to
//! the Document's units by text, in order, with placeholder numbers ignored.
//!
//! A unit is rewritten only when it matched, has a translation whose placeholders pass
//! [`placeholder::check`], and is not in [`InPlaceOptions::skip`]. Everything else stays
//! exactly as written, so the worst case is text left in English, never a broken source.
//! Formatting inside a translated unit (`\textbf`, `\emph`) is not carried over, and its
//! footnotes move to the end of the unit.
//!
//! The words of a drawing (TikZ, pgfplots, `picture`, forest) are units too: the same spans
//! the importer reads ([`drawing::label_spans`]), matched to the figures' labels by text
//! and replaced by their translations inside the drawing's code. A translation that
//! replaces an unbraced option value (`xlabel=Epoch`) is written in braces, so a comma in
//! it cannot end the value. `symbolic x coords` are also the names `\addplot` uses, so
//! they are matched but never rewritten.
//!
//! An included PDF figure whose words the PDF parser read at import (`vector` labels, with
//! their places in [`InPlaceOptions::figures`]) is shown as a copy without the translated
//! words, with the translations set on top ([`figures`]). The copies are listed in
//! [`InPlace::figures`] for the caller to make.
//!
//! A label's translation that cannot be set in its figure (no room, a figure shown turned
//! or trimmed, a symbolic coordinate), and every one with [`LabelMode::KeyOnly`], goes
//! into a key at the end of the caption's translation ([`Writer::write_keys`]).

mod figures;

pub use self::figures::{FIGURE_DIR, FigureStrip, stripped_path};

use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::Serialize;

use super::files::{self, Masked, SourceFiles};
use super::inline::{Capture, Inline};
use super::macros::Macros;
use super::scan::{
    command_name, env_end, find_unescaped, group, is_escaped, optional, skip_groups,
    skip_optionals, skip_star,
};
use super::{
    CODE, DISPLAY_FULL, DISPLAY_INNER, DRAWINGS, FIGURES, LISTS, LatexError, TABLES, TABULARS,
    blank_line, drawing, drawings_in, graphics_dirs, resolve_graphic, skip_env_args, split_items,
};
use crate::export::latex::{escape, placeholder_latex};
use crate::export::overlay::label_place;
use crate::labels::{KEY_TITLE, LabelMode, is_kept, key_captions};
use crate::layout::Layout;
use crate::library::StoredTranslation;
use crate::placeholder::{self, PlaceholderAllocator};
use crate::schema::{Block, Document, LabelKind, Placeholder};

const MAX_INCLUDE_DEPTH: usize = 16;

/// What to write besides the translations.
#[derive(Debug, Clone, Default)]
pub struct InPlaceOptions {
    /// Inserted at the very start of the main file (after a byte-order mark), so it comes
    /// before anything the preamble uses, `\pdfoutput=1` above `\documentclass` included.
    /// Not written in a main file without `\documentclass`.
    pub at_start: String,
    /// Inserted before `\begin{document}` in the main file.
    pub before_document: String,
    /// Block IDs to leave in the source language.
    pub skip: BTreeSet<String>,
    /// The places of the labels of included PDF figures (the paper's `layout.json`); empty
    /// to leave those figures as they are.
    pub figures: Layout,
    /// Where the translations of figure labels go.
    pub labels: LabelMode,
}

/// What happened to one unit of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnitState {
    /// Replaced by its translation.
    Translated,
    /// Left as written because it was in [`InPlaceOptions::skip`].
    Skipped,
    /// The Document unit has no translation yet.
    NoTranslation,
    /// The translation's placeholders do not fit the source; left as written.
    Rejected,
    /// No Document unit has this text (the importer read it differently); left as written.
    Unmatched,
    /// A figure label whose translation is too long for its place, with no translated
    /// caption to hold a key; left as written.
    NoRoom,
    /// A figure label left as written, its translation in the key after the caption.
    Keyed,
    /// A figure label left as written because the user chose so.
    Kept,
}

/// One unit of the source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct InPlaceUnit {
    /// The Document unit it matched.
    pub block_id: Option<String>,
    /// Relative to the project root, parts joined by `/`.
    pub file: String,
    /// 1-based line in the file as written.
    pub line: u32,
    pub state: UnitState,
}

/// The rewritten source.
#[derive(Debug, Clone, Default)]
pub struct InPlace {
    /// The whole new text of every file that changed, by path.
    pub files: BTreeMap<String, String>,
    /// Every unit found, in document order (a footnote after the unit holding it).
    pub units: Vec<InPlaceUnit>,
    /// The copies of included figures without their translated words that the new source
    /// shows: the caller makes them (`files` refers to them).
    pub figures: Vec<FigureStrip>,
}

impl InPlace {
    /// Block IDs of the units whose translation was written, in order.
    pub fn translated(&self) -> Vec<String> {
        self.units
            .iter()
            .filter(|u| matches!(u.state, UnitState::Translated | UnitState::Keyed))
            .filter_map(|u| u.block_id.clone())
            .collect()
    }
}

/// Rewrites the project whose main file is `main` with the translations of `doc`.
pub fn translate_in_place(
    files: &dyn SourceFiles,
    main: &str,
    doc: &Document,
    translations: &BTreeMap<String, StoredTranslation>,
    options: &InPlaceOptions,
) -> Result<InPlace, LatexError> {
    let missing = || LatexError::MissingMain {
        path: main.to_owned(),
    };
    let main_path = files::normalize("", main).ok_or_else(missing)?;
    let mut warnings = Vec::new();
    let whole = files::expand(files, &main_path, &mut warnings).ok_or_else(missing)?;
    let stripped = files::strip_disabled(&whole);
    let macros =
        Macros::collect(&(files::package_acronyms(files, &main_path, &stripped) + &stripped));

    let mut walker = Walker {
        files,
        base_dir: files::parent(&main_path).to_owned(),
        texts: BTreeMap::new(),
        stack: vec![main_path.clone()],
        units: Vec::new(),
    };
    let main_raw = files.read(&main_path).ok_or_else(missing)?;
    let main_masked = Masked::new(&main_raw);
    let begin = find_command_text(&main_masked.text, "\\begin{document}")
        .ok_or(LatexError::NoDocumentBody)?;
    let body_start = begin + "\\begin{document}".len();
    let body_end = main_masked.text[body_start..]
        .find("\\end{document}")
        .map_or(main_masked.text.len(), |r| body_start + r);
    let class = find_command_text(&main_masked.text, "\\documentclass");
    let main_start = if main_raw.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    walker
        .texts
        .insert(main_path.clone(), (main_raw, main_masked));
    walker.body(&main_path, body_start, body_end);

    let graphics_dirs = graphics_dirs(&main_path, &files::strip_disabled(&whole));
    let mut writer = Writer {
        matcher: Matcher::new(doc),
        translations,
        options,
        macros,
        units: Vec::new(),
        doc,
        files,
        graphics_dirs,
        figure_blocks: figure_blocks(doc, &options.figures),
        strips: Vec::new(),
        key_captions: key_captions(&doc.sections),
        keys: Vec::new(),
    };
    let mut captions: HashMap<String, (String, usize)> = HashMap::new();
    let mut edits: BTreeMap<String, Vec<(usize, usize, String)>> = BTreeMap::new();
    for unit in &walker.units {
        let Some((raw, masked)) = walker.texts.get(&unit.file) else {
            continue;
        };
        let first = writer.units.len();
        if let Some(edit) = writer.unit(unit, raw, masked) {
            let list = edits.entry(unit.file.clone()).or_default();
            // The unit itself is reported first, before its footnotes.
            if unit.kind == Kind::Block
                && let Some(id) = writer.units.get(first).and_then(|u| u.block_id.clone())
            {
                captions.insert(id, (unit.file.clone(), list.len()));
            }
            list.push(edit);
        }
    }
    writer.write_keys(&captions, &mut edits);
    let main_edits = edits.entry(main_path.clone()).or_default();
    if !options.at_start.is_empty() && class.is_some() {
        main_edits.push((main_start, main_start, options.at_start.clone()));
    }
    let mut before_document = options.before_document.clone();
    if !writer.strips.is_empty() {
        before_document.push_str(figures::FIGURE_PREAMBLE);
    }
    if !before_document.is_empty() {
        main_edits.push((begin, begin, before_document));
    }

    let mut out = InPlace {
        files: BTreeMap::new(),
        units: writer.units,
        figures: writer.strips,
    };
    for (file, mut list) in edits {
        if list.is_empty() {
            continue;
        }
        let Some((raw, _)) = walker.texts.get(&file) else {
            continue;
        };
        list.sort_by_key(|(a, b, _)| (*a, *b));
        let mut text = raw.clone();
        for (a, b, new) in list.into_iter().rev() {
            text.replace_range(a..b, &new);
        }
        out.files.insert(file, text);
    }
    Ok(out)
}

/// The first unescaped `needle` (a command, with its backslash) in `s`.
fn find_command_text(s: &str, needle: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(rel) = s[from..].find(needle) {
        let at = from + rel;
        let after = at + needle.len();
        let needs_end = needle.ends_with(|c: char| c.is_ascii_alphabetic());
        let name_ends = !needs_end || !s[after..].starts_with(|c: char| c.is_ascii_alphabetic());
        if !is_escaped(s, at) && name_ends {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

// ---------------------------------------------------------------------------
// Cutting the source into units
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Heading,
    Block,
    /// Words in a drawing; `fixed` ones are matched but never rewritten (see the module
    /// documentation).
    Label {
        fixed: bool,
    },
    /// An `\includegraphics` in a figure.
    Graphic,
}

/// A unit of a source file: a byte range, and the parts inside it that are not text
/// (body-level commands the importer skips, kept as written).
#[derive(Debug, Clone)]
struct RawUnit {
    file: String,
    start: usize,
    end: usize,
    kind: Kind,
    keeps: Vec<(usize, usize)>,
}

#[derive(Default)]
struct Para {
    start: Option<usize>,
    keeps: Vec<(usize, usize)>,
}

impl Para {
    fn open(&mut self, at: usize) {
        self.start.get_or_insert(at);
    }

    fn keep(&mut self, range: (usize, usize)) {
        if self.start.is_some() {
            self.keeps.push(range);
        }
    }
}

struct Walker<'a> {
    files: &'a dyn SourceFiles,
    base_dir: String,
    /// Raw and masked text of every file walked.
    texts: BTreeMap<String, (String, Masked)>,
    stack: Vec<String>,
    units: Vec<RawUnit>,
}

impl Walker<'_> {
    fn masked(&self, file: &str) -> String {
        // Cloned so the walk can borrow `self` mutably; files are walked once.
        self.texts
            .get(file)
            .map(|(_, m)| m.text.clone())
            .unwrap_or_default()
    }

    fn flush(&mut self, file: &str, para: &mut Para, at: usize) {
        if let Some(start) = para.start.take() {
            self.units.push(RawUnit {
                file: file.to_owned(),
                start,
                end: at,
                kind: Kind::Block,
                keeps: std::mem::take(&mut para.keeps),
            });
        }
        para.keeps.clear();
    }

    fn push(&mut self, file: &str, start: usize, end: usize, kind: Kind) {
        self.units.push(RawUnit {
            file: file.to_owned(),
            start,
            end,
            kind,
            keeps: Vec::new(),
        });
    }

    /// Mirrors `Builder::body` over `file[start..end]`.
    fn body(&mut self, file: &str, start: usize, end: usize) {
        let masked = self.masked(file);
        let s = &masked[..end];
        let mut para = Para::default();
        let mut i = start;
        while i < end {
            let rest = &s[i..];
            if rest.starts_with('\\') {
                i = self.command(file, s, i, &mut para);
            } else if rest.starts_with("$$") {
                self.flush(file, &mut para, i);
                i = find_unescaped(s, i + 2, "$$").map_or(end, |stop| stop + 2);
            } else if rest.starts_with('$') {
                para.open(i);
                i = find_unescaped(s, i + 1, "$").map_or(i + 1, |e| e + 1);
            } else if let Some(len) = blank_line(rest) {
                self.flush(file, &mut para, i);
                i += len;
            } else {
                let c = rest.chars().next().unwrap_or(' ');
                if !c.is_whitespace() {
                    para.open(i);
                }
                i += c.len_utf8();
            }
        }
        self.flush(file, &mut para, end);
    }

    fn command(&mut self, file: &str, s: &str, i: usize, para: &mut Para) -> usize {
        let (name, after) = command_name(s, i + 1);
        let heading = matches!(
            name,
            "part"
                | "chapter"
                | "section"
                | "subsection"
                | "subsubsection"
                | "paragraph"
                | "subparagraph"
        );
        if heading {
            let p = skip_optionals(s, skip_star(s, after));
            if let Some(g) = group(s, p) {
                self.flush(file, para, i);
                self.push(file, g.start, g.stop, Kind::Heading);
                return g.end;
            }
        }
        match name {
            "begin" => self.environment(file, s, i, after, para),
            "[" => {
                self.flush(file, para, i);
                s[after..]
                    .find("\\]")
                    .map_or(s.len(), |rel| after + rel + 2)
            }
            "(" => {
                para.open(i);
                s[after..].find("\\)").map_or(after, |r| after + r + 2)
            }
            "verb" => {
                para.open(i);
                let p = skip_star(s, after);
                s[p..]
                    .chars()
                    .next()
                    .and_then(|d| {
                        s[p + d.len_utf8()..]
                            .find(d)
                            .map(|r| p + d.len_utf8() + r + d.len_utf8())
                    })
                    .unwrap_or(p)
            }
            "par" | "item" => {
                self.flush(file, para, i);
                skip_optionals(s, after)
            }
            "bibliography" => {
                self.flush(file, para, i);
                group(s, after).map_or(after, |g| g.end)
            }
            "printbibliography" => {
                self.flush(file, para, i);
                skip_optionals(s, after)
            }
            "title" | "author" | "date" | "thanks" | "label" | "bibliographystyle" => {
                let end = skip_groups(s, skip_optionals(s, skip_star(s, after)), 1);
                para.keep((i, end));
                end
            }
            "pgfplotsset" | "tikzset" | "usetikzlibrary" | "usepgfplotslibrary"
            | "graphicspath" => {
                let end = skip_groups(s, after, 1);
                para.keep((i, end));
                end
            }
            "maketitle" | "appendix" | "newpage" | "clearpage" | "cleardoublepage"
            | "tableofcontents" | "listoffigures" | "listoftables" => {
                self.flush(file, para, i);
                after
            }
            "input" | "include" | "subfile" => {
                self.flush(file, para, i);
                let (arg, end) = match group(s, after) {
                    Some(g) => (g.text(s).trim().to_owned(), g.end),
                    None => {
                        let start = after + s[after..].len() - s[after..].trim_start().len();
                        let len = s[start..]
                            .find(|c: char| c.is_whitespace())
                            .unwrap_or(s.len() - start);
                        (s[start..start + len].to_owned(), start + len)
                    }
                };
                self.include(&arg);
                end
            }
            n => match definition_end(s, n, after) {
                Some(end) => {
                    para.keep((i, end));
                    end
                }
                None => {
                    para.open(i);
                    after
                }
            },
        }
    }

    fn environment(
        &mut self,
        file: &str,
        s: &str,
        i: usize,
        after: usize,
        para: &mut Para,
    ) -> usize {
        let Some(name_group) = group(s, after) else {
            para.open(i);
            return after;
        };
        let name = name_group.text(s).trim().to_owned();
        let inner_start = name_group.end;
        let (inner_end, end) = env_end(s, inner_start, &name).unwrap_or((s.len(), s.len()));
        let base = name.trim_end_matches('*');
        self.flush(file, para, i);
        match base {
            "abstract" => self.body(file, inner_start, inner_end),
            b if DISPLAY_INNER.contains(&b) || DISPLAY_FULL.contains(&b) => {}
            b if FIGURES.contains(&b) => {
                // Captions and drawing words in source order.
                let first = self.units.len();
                self.captions(file, s, inner_start, inner_end);
                for (env, a, b) in drawings_in(&s[inner_start..inner_end]) {
                    self.drawing(file, s, env, inner_start + a, inner_start + b);
                }
                self.graphics(file, s, inner_start, inner_end);
                self.units[first..].sort_by_key(|u| u.start);
            }
            b if TABLES.contains(&b) => self.captions(file, s, inner_start, inner_end),
            b if DRAWINGS.contains(&b) => self.drawing(file, s, base, inner_start, inner_end),
            b if TABULARS.contains(&b) || CODE.contains(&b) => {}
            "thebibliography" | "comment" => {}
            b if LISTS.contains(&b) => {
                let inner = &s[inner_start..inner_end];
                let base_ptr = inner.as_ptr() as usize;
                let items: Vec<(usize, usize)> = split_items(inner)
                    .into_iter()
                    .map(|(_, content)| {
                        let off = content.as_ptr() as usize - base_ptr;
                        (inner_start + off, inner_start + off + content.len())
                    })
                    .collect();
                for (a, b) in items {
                    self.body(file, a, b);
                }
            }
            _ => {
                let inner = &s[inner_start..inner_end];
                let rest = skip_env_args(base, inner);
                let off = inner.len() - rest.len();
                self.body(file, inner_start + off, inner_end);
            }
        }
        end
    }

    /// The captions of a figure or table: `\caption{…}`, `\subfloat[…]`, `\subcaptionbox{…}`.
    fn captions(&mut self, file: &str, s: &str, start: usize, end: usize) {
        let s = &s[..end];
        let mut pos = start;
        while let Some(rel) = s[pos..].find('\\') {
            let at = pos + rel;
            if is_escaped(s, at) {
                pos = at + 1;
                continue;
            }
            let (name, after) = command_name(s, at + 1);
            let found = match name {
                "caption" | "subcaption" | "subcaptionbox" => {
                    group(s, skip_optionals(s, skip_star(s, after))).map(|g| (g.start, g.stop))
                }
                "subfloat" | "subfigure" => optional(s, after).map(|g| (g.start, g.stop)),
                _ => None,
            };
            if let Some((a, b)) = found {
                self.push(file, a, b, Kind::Block);
                pos = b;
            } else {
                pos = after.max(at + 1);
            }
        }
    }

    /// The `\includegraphics` commands in `s[start..end]`, each a unit from its backslash
    /// to its closing brace.
    fn graphics(&mut self, file: &str, s: &str, start: usize, end: usize) {
        let s = &s[..end];
        let mut pos = start;
        while let Some(rel) = s[pos..].find("\\includegraphics") {
            let at = pos + rel;
            pos = at + 1;
            if is_escaped(s, at) {
                continue;
            }
            let (name, after) = command_name(s, at + 1);
            if name != "includegraphics" {
                continue;
            }
            if let Some(g) = group(s, skip_optionals(s, skip_star(s, after))) {
                self.push(file, at, g.end, Kind::Graphic);
                pos = g.end;
            }
        }
    }

    /// The words of the drawing `env` whose body is `s[start..end]`.
    fn drawing(&mut self, file: &str, s: &str, env: &str, start: usize, end: usize) {
        let inner = &s[start..end];
        let fixed = drawing::fixed_spans(inner);
        for (a, b) in drawing::label_spans(env, inner) {
            let kind = Kind::Label {
                fixed: fixed.contains(&(a, b)),
            };
            self.push(file, start + a, start + b, kind);
        }
    }

    fn include(&mut self, arg: &str) {
        if arg.is_empty() || self.stack.len() >= MAX_INCLUDE_DEPTH {
            return;
        }
        let Some(path) = files::normalize(&self.base_dir, arg) else {
            return;
        };
        let candidates = if path.ends_with(".tex") {
            vec![path.clone()]
        } else {
            vec![format!("{path}.tex"), path]
        };
        let Some((found, text)) = candidates
            .into_iter()
            .find_map(|p| self.files.read(&p).map(|t| (p, t)))
        else {
            return;
        };
        if self.stack.contains(&found) || self.texts.contains_key(&found) {
            return;
        }
        let masked = Masked::new(&text);
        let len = text.len();
        self.texts.insert(found.clone(), (text, masked));
        self.stack.push(found.clone());
        self.body(&found, 0, len);
        self.stack.pop();
    }
}

/// The end of a macro definition starting with `\name` (`after` is past the name), or
/// `None` if `name` defines nothing. The importer removes these before reading the text.
fn definition_end(s: &str, name: &str, after: usize) -> Option<usize> {
    match name {
        "newcommand" | "renewcommand" | "providecommand" | "DeclareRobustCommand" => {
            let p = skip_star(s, after);
            let p = match group(s, p) {
                Some(g) => g.end,
                None => {
                    let p = super::scan::skip_arg_space(s, p);
                    if !s[p..].starts_with('\\') {
                        return None;
                    }
                    command_name(s, p + 1).1
                }
            };
            let p = skip_optionals(s, p);
            group(s, p).map(|g| g.end)
        }
        "def" | "gdef" | "edef" | "xdef" => {
            let brace = after + s[after..].find('{')?;
            group(s, brace).map(|g| g.end)
        }
        "DeclareMathOperator" => {
            let p = skip_star(s, after);
            let p = group(s, p).map(|g| g.end).or_else(|| {
                let p = super::scan::skip_arg_space(s, p);
                s[p..].starts_with('\\').then(|| command_name(s, p + 1).1)
            })?;
            group(s, p).map(|g| g.end)
        }
        "newcolumntype" => {
            let p = group(s, after)?.end;
            let p = optional(s, p).map_or(p, |g| g.end);
            group(s, p).map(|g| g.end)
        }
        "definecolor" => {
            let mut p = optional(s, after).map_or(after, |g| g.end);
            for _ in 0..3 {
                p = group(s, p)?.end;
            }
            Some(p)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Matching units to the Document
// ---------------------------------------------------------------------------

struct Entry {
    id: String,
    text: String,
    used: bool,
}

/// The Document's translatable units, findable by normalized text.
struct Matcher {
    entries: Vec<Entry>,
    /// (kind of unit, key) → entries, in document order. Labels are keyed with
    /// `fixed: false` whatever their span.
    by_key: HashMap<(Kind, String), Vec<usize>>,
    /// Sub-figure captions (`(a) text`) by the key of their text without the prefix.
    prefixed: HashMap<String, Vec<usize>>,
}

impl Matcher {
    fn new(doc: &Document) -> Self {
        let mut matcher = Self {
            entries: Vec::new(),
            by_key: HashMap::new(),
            prefixed: HashMap::new(),
        };
        for section in &doc.sections {
            if let Some(text) = section.translatable_heading() {
                matcher.add(Kind::Heading, section.heading_id(), text);
            }
            for block in &section.blocks {
                if let Some(text) = block.translatable_text() {
                    matcher.add(Kind::Block, block.id().to_owned(), text);
                }
                // Labels of figure files are found by their figure, not by text.
                for label in block.labels().iter().filter(|l| l.kind == LabelKind::Tikz) {
                    matcher.add(LABEL, label.id.clone(), &label.text);
                }
            }
        }
        matcher
    }

    fn add(&mut self, kind: Kind, id: String, text: &str) {
        let index = self.entries.len();
        self.by_key
            .entry((kind, normalize(text)))
            .or_default()
            .push(index);
        if kind == Kind::Block
            && let Some(rest) = sub_caption_text(text)
        {
            self.prefixed
                .entry(normalize(rest))
                .or_default()
                .push(index);
        }
        self.entries.push(Entry {
            id,
            text: text.to_owned(),
            used: false,
        });
    }

    /// The first unused unit with this text: its index, and whether it matched without
    /// its `(a)` prefix.
    fn find(&mut self, kind: Kind, text: &str) -> Option<(usize, bool)> {
        let kind = match kind {
            Kind::Label { .. } => LABEL,
            other => other,
        };
        let key = normalize(text);
        let first_unused = |list: Option<&Vec<usize>>, entries: &[Entry]| {
            list.and_then(|l| l.iter().copied().find(|&i| !entries[i].used))
        };
        let found = first_unused(self.by_key.get(&(kind, key.clone())), &self.entries)
            .map(|i| (i, false))
            .or_else(|| {
                (kind == Kind::Block)
                    .then(|| first_unused(self.prefixed.get(&key), &self.entries))
                    .flatten()
                    .map(|i| (i, true))
            })?;
        self.entries[found.0].used = true;
        Some(found)
    }
}

/// The key kind of every label in [`Matcher`].
const LABEL: Kind = Kind::Label { fixed: false };

/// `text` without a sub-figure prefix `(a) `, if it has one.
fn sub_caption_text(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let open = chars.next()? == '(';
    let letter = chars.next()?.is_ascii_lowercase();
    let close = chars.next()? == ')';
    let space = chars.next()? == ' ';
    (open && letter && close && space).then(|| &text[4..])
}

/// Text with every placeholder token reduced to its kind (`⟦M12⟧` → `⟦M⟧`), formatting
/// marks dropped (a paper imported before they existed has none) and spaces collapsed, so
/// the same text from two conversions compares equal.
fn normalize(text: &str) -> String {
    let text = placeholder::without_format(text);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '⟦' {
            let mut token = String::new();
            while let Some(&n) = chars.peek() {
                chars.next();
                if n == '⟧' {
                    break;
                }
                token.push(n);
            }
            out.push('⟦');
            out.extend(token.chars().next());
            out.push('⟧');
        } else if c.is_whitespace() {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

// ---------------------------------------------------------------------------
// Writing translations
// ---------------------------------------------------------------------------

struct Writer<'a> {
    matcher: Matcher,
    translations: &'a BTreeMap<String, StoredTranslation>,
    options: &'a InPlaceOptions,
    macros: Macros,
    units: Vec<InPlaceUnit>,
    doc: &'a Document,
    files: &'a dyn SourceFiles,
    graphics_dirs: Vec<String>,
    /// Figure blocks with labels read from their file, by file, in document order; each
    /// is taken by the first `\includegraphics` of its file.
    figure_blocks: HashMap<String, Vec<String>>,
    strips: Vec<FigureStrip>,
    /// See [`key_captions`].
    key_captions: BTreeMap<String, String>,
    /// Labels to put in a key, in document order.
    keys: Vec<KeyEntry>,
}

/// A label for the key after its figure's caption.
struct KeyEntry {
    /// Its report in [`Writer::units`], which becomes [`UnitState::Keyed`] once written.
    unit: usize,
    /// The original and the translation, as LaTeX.
    text: String,
}

/// Whether a label of this kind was read from the figure's file (not from TikZ code).
fn from_file(kind: LabelKind) -> bool {
    matches!(kind, LabelKind::Vector | LabelKind::Raster)
}

/// The figure blocks of `doc` whose file's labels have a place in `layout`, by file.
fn figure_blocks(doc: &Document, layout: &Layout) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for block in doc.sections.iter().flat_map(|s| &s.blocks) {
        if let Block::Figure {
            id,
            asset: Some(asset),
            labels,
            ..
        } = block
            && labels.iter().any(|l| from_file(l.kind))
            && layout.figure(id).is_some_and(|f| f.asset == *asset)
        {
            out.entry(asset.clone()).or_default().push(id.clone());
        }
    }
    out
}

/// A converted piece of TeX: its text with placeholders, and what conversion kept aside.
struct Converted {
    text: String,
    capture: Capture,
    /// The commands conversion did not know.
    unknown: BTreeSet<String>,
}

fn convert(tex: &str) -> Converted {
    let mut alloc = PlaceholderAllocator::new();
    let mut unknown = BTreeSet::new();
    let (inline, capture) = Inline::new(Some(&mut alloc), &mut unknown)
        .capturing()
        .convert_captured(tex);
    Converted {
        text: inline.text,
        capture,
        unknown,
    }
}

impl Writer<'_> {
    /// Handles one unit; returns the edit to make, if it is translated.
    fn unit(
        &mut self,
        unit: &RawUnit,
        raw: &str,
        masked: &Masked,
    ) -> Option<(usize, usize, String)> {
        let (start, end) = trim_range(&masked.text, unit.start, unit.end);
        if start >= end {
            return None;
        }
        if let Kind::Label { fixed } = unit.kind {
            return self.label(unit, raw, masked, (start, end), fixed);
        }
        if unit.kind == Kind::Graphic {
            return self.graphic(unit, raw, masked);
        }
        let text = masked.visible((start, end), &unit.keeps);
        let expanded = self.macros.expand(&text);
        let converted = convert(&expanded);
        // A unit of only a footnote (`\footnotetext{…}`) has no text of its own.
        let only_notes = converted.text.is_empty();
        if only_notes && converted.capture.footnotes.is_empty() {
            return None;
        }
        let line = line_of(raw, start);
        let mut report = InPlaceUnit {
            block_id: None,
            file: unit.file.clone(),
            line,
            state: UnitState::Unmatched,
        };
        let matched = if only_notes {
            None
        } else {
            self.matcher.find(unit.kind, &converted.text)
        };
        let body = match matched {
            _ if only_notes => Ok(String::new()),
            Some((index, prefixed)) => {
                let id = self.matcher.entries[index].id.clone();
                let source_text = self.matcher.entries[index].text.clone();
                report.block_id = Some(id.clone());
                self.render(&id, &source_text, &converted, prefixed)
            }
            None => Err(UnitState::Unmatched),
        };
        report.state = body
            .as_ref()
            .map_or_else(|state| *state, |_| UnitState::Translated);
        if !only_notes {
            self.units.push(report);
        }

        // Footnotes are units of their own, right after this one. They are matched even
        // when this unit stays as written, to keep the order in step with the Document.
        let mut notes = String::new();
        for (cmd, arg) in &converted.capture.footnotes {
            let note = convert(arg);
            let rendered = self.footnote(&note, &unit.file, line, body.is_ok());
            notes.push_str(cmd);
            notes.push('{');
            notes.push_str(rendered.as_deref().unwrap_or(arg));
            notes.push('}');
        }

        let body = body.ok()?;
        let first_text = first_text_offset(masked, start, end, &unit.keeps);
        let mut before = Vec::new();
        let mut after = Vec::new();
        for &(a, b) in &unit.keeps {
            let piece = raw[a..b].to_owned();
            if a < first_text {
                before.push(piece);
            } else {
                after.push(piece);
            }
        }
        for (leading, piece) in &converted.capture.kept {
            if *leading {
                before.push(piece.clone());
            } else {
                after.push(piece.clone());
            }
        }
        let mut out = String::new();
        for piece in before {
            out.push_str(&piece);
            out.push(' ');
        }
        out.push_str(&body);
        out.push_str(&notes);
        for piece in after {
            out.push(' ');
            out.push_str(&piece);
        }
        Some((start, end, out))
    }

    /// Handles the words of a drawing at `start..end`; returns the edit to make, if it is
    /// translated.
    fn label(
        &mut self,
        unit: &RawUnit,
        raw: &str,
        masked: &Masked,
        (start, end): (usize, usize),
        fixed: bool,
    ) -> Option<(usize, usize, String)> {
        let text = masked.visible((start, end), &[]);
        let expanded = self.macros.expand(&text);
        let converted = convert(&expanded);
        // The importer keeps only words; anything else is no unit on either side.
        if !drawing::is_words(&converted.text)
            || drawing::is_macro_call(&expanded, &converted.unknown)
        {
            return None;
        }
        let found = self.matcher.find(unit.kind, &converted.text);
        let mut report = InPlaceUnit {
            block_id: None,
            file: unit.file.clone(),
            line: line_of(raw, start),
            state: UnitState::Unmatched,
        };
        let body = match found {
            Some((index, _)) => {
                let id = self.matcher.entries[index].id.clone();
                let source_text = self.matcher.entries[index].text.clone();
                report.block_id = Some(id.clone());
                if self.keeps(&id, &source_text) {
                    Err(UnitState::Kept)
                } else if fixed || self.options.labels == LabelMode::KeyOnly {
                    // Coordinate names cannot be rewritten: only a key can hold them.
                    self.key(&id, &source_text).and(Err(UnitState::Kept))
                } else if converted.capture.footnotes.is_empty() {
                    self.render(&id, &source_text, &converted, false)
                } else {
                    // A footnote in a drawing would be lost: keep such a label as written.
                    Err(UnitState::Rejected)
                }
            }
            None => Err(UnitState::Unmatched),
        };
        report.state = body
            .as_ref()
            .map_or_else(|state| *state, |_| UnitState::Translated);
        self.units.push(report);
        let mut body = body.ok()?;
        for (_, piece) in &converted.capture.kept {
            body.push(' ');
            body.push_str(piece);
        }
        let braced = start > 0
            && masked.text.as_bytes()[start - 1] == b'{'
            && group(&masked.text, start - 1).is_some_and(|g| g.stop == end);
        if !braced {
            body = format!("{{{body}}}");
        }
        Some((start, end, body))
    }

    /// Handles an `\includegraphics`: when its file's labels were read, they are units
    /// (reported in order), and the command becomes a [`figures::figure_tex`] if any of
    /// them is translated.
    fn graphic(
        &mut self,
        unit: &RawUnit,
        raw: &str,
        masked: &Masked,
    ) -> Option<(usize, usize, String)> {
        let s = &masked.text;
        let (_, after) = command_name(s, unit.start + 1);
        let p = skip_star(s, after);
        let options = optional(s, p);
        let p = options.as_ref().map_or(p, |g| g.end);
        // `\includegraphics[a][b]{…}` (a bounding box) is not plain scaling.
        let second = optional(s, p).is_some();
        let path = group(s, skip_optionals(s, p))?;
        let asset = resolve_graphic(self.files, &self.graphics_dirs, path.text(s))?;
        let queue = self.figure_blocks.get_mut(&asset)?;
        if queue.is_empty() {
            return None;
        }
        let block_id = queue.remove(0);
        let file = self.options.figures.figure(&block_id)?.clone();
        let options = options.map_or("", |g| &raw[g.start..g.stop]);
        let usable = !second && figures::plain_scaling(options);
        let doc = self.doc;
        let labels = doc
            .sections
            .iter()
            .flat_map(|s| &s.blocks)
            .find(|b| b.id() == block_id)
            .map(Block::labels)
            .unwrap_or_default();
        let line = line_of(raw, unit.start);
        let mut placed = Vec::new();
        for label in labels.iter().filter(|l| from_file(l.kind)) {
            let layout = self.options.figures.unit(&label.id);
            let region = layout.and_then(|u| u.regions.first());
            let mode = self.options.labels;
            let state = match (layout.and_then(|u| u.drawn.as_ref()), region) {
                _ if self.keeps(&label.id, &label.text) => Err(UnitState::Kept),
                _ if mode == LabelMode::KeyOnly || !usable => {
                    let why = if usable {
                        UnitState::Kept
                    } else {
                        UnitState::Unmatched
                    };
                    self.key(&label.id, &label.text).and(Err(why))
                }
                (Some(drawn), Some(region)) => match self.label_text(&label.id, &label.text) {
                    Ok((text, latex)) => match label_place(region, drawn, &text) {
                        Some(place) => Ok((region, place, latex)),
                        None => self.key(&label.id, &label.text).and(Err(UnitState::NoRoom)),
                    },
                    Err(state) => Err(state),
                },
                _ => Err(UnitState::Unmatched),
            };
            self.units.push(InPlaceUnit {
                block_id: Some(label.id.clone()),
                file: unit.file.clone(),
                line,
                state: state
                    .as_ref()
                    .map_or_else(|state| *state, |_| UnitState::Translated),
            });
            if let Ok(piece) = state {
                placed.push(piece);
            }
        }
        if placed.is_empty() {
            return None;
        }
        self.strips.push(FigureStrip {
            asset: file.asset.clone(),
            stripped: stripped_path(&file.asset),
            regions: placed.iter().map(|(r, _, _)| (*r).clone()).collect(),
        });
        Some((
            unit.start,
            unit.end,
            figures::figure_tex(options, &file, &placed),
        ))
    }

    /// Whether label `id` stays as written whatever its translation.
    fn keeps(&self, id: &str, source: &str) -> bool {
        self.options.labels == LabelMode::Keep
            || self
                .translations
                .get(id)
                .is_some_and(|t| is_kept(source, t))
    }

    /// Queues label `id`, the next unit to be reported, for the key; or why it has no
    /// translation to show.
    fn key(&mut self, id: &str, source: &str) -> Result<(), UnitState> {
        let (_, translation) = self.label_text(id, source)?;
        let original =
            placeholder::restore_with(source, &self.doc.placeholders, escape, placeholder_latex)
                .map_err(|_| UnitState::Rejected)?;
        self.keys.push(KeyEntry {
            unit: self.units.len(),
            text: format!("{}: {}", original.trim(), translation.trim()),
        });
        Ok(())
    }

    /// Adds each queued label to the edit of the caption that holds its key (`captions`:
    /// the file and index of each translated block's edit). It follows the caption's text
    /// in the same paragraph, since `\caption` takes only one. Labels whose caption is not
    /// translated keep the state they were reported with.
    fn write_keys(
        &mut self,
        captions: &HashMap<String, (String, usize)>,
        edits: &mut BTreeMap<String, Vec<(usize, usize, String)>>,
    ) {
        let mut keys: BTreeMap<(String, usize), Vec<KeyEntry>> = BTreeMap::new();
        for entry in std::mem::take(&mut self.keys) {
            let caption = self
                .units
                .get(entry.unit)
                .and_then(|u| u.block_id.as_deref()?.rsplit_once(".l"))
                .and_then(|(figure, _)| self.key_captions.get(figure))
                .and_then(|block| captions.get(block));
            if let Some(caption) = caption {
                keys.entry(caption.clone()).or_default().push(entry);
            }
        }
        for ((file, index), entries) in keys {
            let Some((_, _, text)) = edits.get_mut(&file).and_then(|l| l.get_mut(index)) else {
                continue;
            };
            let end = text.trim_end().len();
            text.truncate(end);
            if text.ends_with(char::is_alphanumeric) {
                text.push('.');
            }
            // The same words twice in a figure need one entry.
            let mut texts: Vec<&str> = Vec::new();
            for entry in &entries {
                if !texts.contains(&entry.text.as_str()) {
                    texts.push(&entry.text);
                }
                self.units[entry.unit].state = UnitState::Keyed;
            }
            text.push_str(&format!(" {KEY_TITLE} {}.", texts.join("; ")));
        }
    }

    /// The translation of figure-file label `id` (source text `source`): as text, and as
    /// LaTeX; or why not.
    fn label_text(&self, id: &str, source: &str) -> Result<(String, String), UnitState> {
        if self.options.skip.contains(id) {
            return Err(UnitState::Skipped);
        }
        let translation = self
            .translations
            .get(id)
            .map(|t| t.text.trim())
            .filter(|t| !t.is_empty())
            .ok_or(UnitState::NoTranslation)?;
        if !placeholder::check(source, translation).is_empty() {
            return Err(UnitState::Rejected);
        }
        let latex = placeholder::restore_with(
            translation,
            &self.doc.placeholders,
            escape,
            placeholder_latex,
        )
        .map_err(|_| UnitState::Rejected)?;
        Ok((translation.to_owned(), latex))
    }

    /// A footnote's translation, rendered, or `None` to keep it as written. When the unit
    /// holding it is not `written`, the footnote is only matched and reported.
    fn footnote(
        &mut self,
        note: &Converted,
        file: &str,
        line: u32,
        written: bool,
    ) -> Option<String> {
        if note.text.is_empty() {
            return None;
        }
        let mut report = InPlaceUnit {
            block_id: None,
            file: file.to_owned(),
            line,
            state: UnitState::Unmatched,
        };
        let found = self.matcher.find(Kind::Block, &note.text);
        let Some((index, prefixed)) = found else {
            self.units.push(report);
            return None;
        };
        let id = self.matcher.entries[index].id.clone();
        let source_text = self.matcher.entries[index].text.clone();
        report.block_id = Some(id.clone());
        // A footnote inside a footnote would be lost: keep such a one as written.
        let rendered = if !written {
            Err(UnitState::Skipped)
        } else if note.capture.footnotes.is_empty() {
            self.render(&id, &source_text, note, prefixed)
        } else {
            Err(UnitState::Rejected)
        };
        report.state = rendered
            .as_ref()
            .map_or_else(|s| *s, |_| UnitState::Translated);
        self.units.push(report);
        let mut text = rendered.ok()?;
        for (_, piece) in &note.capture.kept {
            text.push(' ');
            text.push_str(piece);
        }
        Some(text)
    }

    /// The translation of Document unit `id` as TeX for the converted source, or why not.
    fn render(
        &self,
        id: &str,
        source_text: &str,
        converted: &Converted,
        prefixed: bool,
    ) -> Result<String, UnitState> {
        if self.options.skip.contains(id) {
            return Err(UnitState::Skipped);
        }
        let translation = self
            .translations
            .get(id)
            .map(|t| t.text.as_str())
            .filter(|t| !t.trim().is_empty())
            .ok_or(UnitState::NoTranslation)?;
        // The TeX behind each token of the unit as converted now, in order.
        let converted_marks = placeholder::marks(&converted.text);
        if converted_marks.len() != converted.capture.raws.len() {
            return Err(UnitState::Rejected);
        }
        // Formatting is written only when both the stored source and the translation have
        // it: a paper imported, or a unit translated, before the importer kept formatting
        // has none, and is written without the unit's formatting.
        let formatted = |text: &str| {
            placeholder::marks(text)
                .iter()
                .any(|m| m.id.kind.is_paired())
        };
        let (source_text, raws): (String, Vec<&String>) =
            if formatted(source_text) && formatted(translation) {
                (
                    source_text.to_owned(),
                    converted.capture.raws.iter().collect(),
                )
            } else {
                let raws = converted_marks
                    .iter()
                    .zip(&converted.capture.raws)
                    .filter(|(m, _)| !m.id.kind.is_paired())
                    .map(|(_, raw)| raw)
                    .collect();
                (placeholder::without_format(source_text), raws)
            };
        if !placeholder::check(&source_text, translation).is_empty() {
            return Err(UnitState::Rejected);
        }
        let marks = placeholder::marks(&source_text);
        if marks.len() != raws.len() {
            return Err(UnitState::Rejected);
        }
        // Each ID's TeX as first written; a formatting pair's opening (`\textbf{`), whose
        // closing mark is always `}`.
        let mut table: BTreeMap<String, Placeholder> = BTreeMap::new();
        for (mark, raw) in marks.iter().zip(raws) {
            if mark.closing {
                continue;
            }
            table
                .entry(mark.id.to_string())
                .or_insert_with(|| Placeholder {
                    kind: mark.id.kind,
                    value: raw.clone(),
                });
        }
        let translation = if prefixed {
            sub_caption_text(translation).unwrap_or(translation)
        } else {
            translation
        };
        placeholder::restore_with(translation, &table, escape, |p, closing| {
            if closing {
                "}".to_owned()
            } else {
                p.value.clone()
            }
        })
        .map_err(|_| UnitState::Rejected)
    }
}

/// `start..end` without whitespace (including blanked comments) at either end.
fn trim_range(masked: &str, start: usize, end: usize) -> (usize, usize) {
    let slice = &masked[start..end];
    let lead = slice.len() - slice.trim_start().len();
    let trail = slice.len() - slice.trim_end().len();
    (start + lead, (end - trail).max(start + lead))
}

/// The offset of the first text character of a unit (not blank, not in a kept range).
fn first_text_offset(masked: &Masked, start: usize, end: usize, keeps: &[(usize, usize)]) -> usize {
    let mut i = start;
    while i < end {
        if let Some(&(_, b)) = keeps.iter().find(|(a, b)| *a <= i && i < *b) {
            i = b;
            continue;
        }
        let c = masked.text[i..].chars().next().unwrap_or(' ');
        if !c.is_whitespace() {
            return i;
        }
        i += c.len_utf8();
    }
    end
}

fn line_of(raw: &str, offset: usize) -> u32 {
    let n = raw[..offset.min(raw.len())].matches('\n').count() + 1;
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
