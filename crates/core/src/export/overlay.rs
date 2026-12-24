//! A translated PDF in the paper's own layout, for papers read from a PDF (the rosettex PDF
//! route, architecture.md section 5.4): a project that places each page of the original
//! PDF, with the translated units' text taken off (`original.pdf`, made by the sidecar's
//! `strip_text`), and sets each translation into the boxes its original took ([`Layout`]),
//! shrinking the font until it fits.
//!
//! The project has three files, linked by unit ID: [`MAIN_TEX`] holds the translations in
//! reading order for the user to read and edit, [`LAYOUT_TEX`] the generated geometry, and
//! [`STY_FILE`] the fixed macros ([`OVERLAY_STY`]).
//!
//! Only units with a translation whose placeholders restore are placed; the others keep
//! their original text on the page and are not stripped. Text is escaped as in the LaTeX
//! export. Citations are written as the paper printed them (`[3, 4]`): there is no
//! bibliography to resolve `\cite` against. A unit set over several regions (a paragraph
//! running into the next column or page) is split between them by the room each has, after
//! dropping its formatting marks, which could not be split.
//!
//! A figure's labels (an axis title, a legend entry) are set on one line where the original
//! was, with its rotation, shrinking to at most [`LABEL_MIN_SCALE`] and growing into the free
//! room the parser measured beside it. Text inside an included figure cannot be taken off
//! the page, so a white box covers it first. A translation that would not fit, or a label
//! too small to read, goes into a key under the figure's caption (`Chữ trong hình: Epoch:
//! Số vòng`) and the figure keeps its original words.
//!
//! The cells of a table and the lines of an algorithm are labels too, set on the baseline of
//! their line; a cell of a table without room keeps its words, since a key for a whole table
//! would be too long. The lines of a table of contents take the translations of the headings
//! they list ([`ContentsEntry`]).
//!
//! A label read by OCR from a picture has no text to take off: the parser paints it over on
//! a piece of the page ([`Patch`], made by the caller with the sidecar's `raster_patches`),
//! which is set over the page before the translation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::last_group;
use super::latex::{escape, placeholder_latex};
use crate::labels::{KEY_TITLE, LabelMode, is_kept};
use crate::layout::{ContentsEntry, Drawn, DrawnAlign, Layout, Region, UnitLayout};
use crate::library::StoredTranslation;
use crate::placeholder;
use crate::schema::{Block, Document, LabelBox, LabelKind, Placeholder, PlaceholderKind};

/// How far left of a list item its bullet is looked for, in font sizes.
const BULLET_REACH: f64 = 2.0;
/// The stripped PDF, in the project.
pub const ORIGINAL_PDF: &str = "original.pdf";

/// A figure label may shrink to this share of its size, but not below [`LABEL_MIN_SIZE`].
const LABEL_MIN_SCALE: f64 = 0.7;
const LABEL_MIN_SIZE: f64 = 5.0;
/// Labels smaller than this (points) go into the key.
const LABEL_KEY_SIZE: f64 = 4.0;
/// The average width of a Vietnamese character, in font sizes, for guessing whether a
/// label fits.
const CHAR_WIDTH: f64 = 0.5;
/// How full the lines of a label on several lines are taken to be.
const LINE_FILL: f64 = 0.85;
/// How much taller than the original's ink a label on several lines may be, in font sizes:
/// its accents and descenders.
const LINES_ROOM: f64 = 0.45;
/// How far a white cover reaches past the original label, in font sizes: a text object's
/// bounds may stop short of its glyphs' tops.
const COVER_PAD: f64 = 0.18;
/// How far a patch under a label read by OCR reaches past the label, in font sizes.
const PATCH_PAD: f64 = 0.3;
/// How far down a caption with a key may grow, in font sizes: one more line, which the
/// space LaTeX leaves after a figure holds.
const KEY_ROOM: f64 = 1.4;
/// How far under its baseline the parser ends a line's region, in font sizes.
const DESCENT: f64 = 0.25;
/// ...and how far a region begins over the baseline of its first line.
const ASCENT: f64 = 0.8;
/// The project folder of the patches.
pub const PATCH_DIR: &str = "pz-patches";

/// Options for [`overlay`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverlayOptions {
    /// Preamble lines that set up fonts (`fontspec` and the bundled font, for XeLaTeX).
    pub font_preamble: String,
    /// Units to leave as they are on the page, e.g. because their translation broke the
    /// compile.
    pub skip: BTreeSet<String>,
    pub labels: LabelMode,
}

/// The project's text, for the user: the translations in reading order.
pub const MAIN_TEX: &str = "main.tex";
/// The generated geometry: where each unit of [`MAIN_TEX`] goes.
pub const LAYOUT_TEX: &str = "paperz-layout.tex";
/// The fixed macros, as [`OVERLAY_STY`].
pub const STY_FILE: &str = "paperz-overlay.sty";
/// The macros the project uses.
pub const OVERLAY_STY: &str = include_str!("paperz-overlay.sty");
/// The format of the files, named in their headers.
pub const FORMAT: u32 = 2;

/// The generated project text.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    /// [`MAIN_TEX`]: one `pztext` environment per piece, in reading order.
    pub main_tex: String,
    /// [`LAYOUT_TEX`]: where each piece goes.
    pub layout_tex: String,
    /// What `main.tex` says for each placed unit, to read the user's edits back.
    pub written: Vec<WrittenUnit>,
    /// The units set in Vietnamese, in document order.
    pub placed: Vec<String>,
    /// Where text must be taken off the original pages: the regions of `placed`.
    pub strip: Vec<Region>,
    /// The pieces of pages under placed labels read by OCR, to paint over.
    pub patches: Vec<Patch>,
}

/// A piece of a page around a label read by OCR, as the sidecar's `raster_patches` takes
/// it: the label painted over, written as `<PATCH_DIR>/<name>.png`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Patch {
    pub name: String,
    pub page: u32,
    pub x0: f64,
    pub top: f64,
    pub x1: f64,
    pub bottom: f64,
    /// The label's box.
    pub label: LabelBox,
    pub size: f64,
}

impl Patch {
    fn around(id: &str, r: &Region) -> Self {
        let pad = PATCH_PAD * r.size;
        Self {
            // One dot only, before the extension, for `\includegraphics`.
            name: id.replace('.', "-"),
            page: r.page,
            x0: r.x0 - pad,
            top: r.top - pad,
            x1: r.x1 + pad,
            bottom: r.bottom + pad,
            label: LabelBox {
                page: r.page,
                x0: r.x0,
                top: r.top,
                x1: r.x1,
                bottom: r.bottom,
            },
            size: r.size,
        }
    }

    /// The patch's file, in the project.
    pub fn path(&self) -> String {
        format!("{PATCH_DIR}/{}.png", self.name)
    }
}

/// A unit as `main.tex` gives it, to tell later what the user changed there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WrittenUnit {
    /// The unit's ID (a heading, a block or a label).
    pub id: String,
    /// The stored translation it was written from, with its placeholders.
    pub translation: String,
    /// Its pieces in order: their IDs in `main.tex` and the LaTeX written there.
    pub pieces: Vec<WrittenPiece>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WrittenPiece {
    pub id: String,
    pub latex: String,
}

/// One region's share of a unit, ready to set.
struct Piece {
    /// Its ID in `main.tex`: the unit's, with `/<n>` after it when the unit is split.
    id: String,
    region: Region,
    /// The translation, as LaTeX, without what goes before it (`lead`) or after (`key`).
    latex: String,
    /// What goes before the text: a heading's number, a bullet, a caption's label.
    lead: Option<String>,
    /// The key of a figure's words, after its caption.
    key: Option<String>,
    /// The original text, for the comment above it.
    english: Option<String>,
    /// Set for a figure label: drawn centred on its original, not in a paragraph box.
    label: Option<LabelPlace>,
    /// Set for a label read by OCR: the painted-over picture set under it.
    patch: Option<Patch>,
}

/// Where and how a figure label's translation is set.
pub(crate) struct LabelPlace {
    pub(crate) rotation: u32,
    pub(crate) align: DrawnAlign,
    /// The longest a line may be (points).
    pub(crate) room: f64,
    /// For a label written on several lines, the height they may take (points).
    pub(crate) height: Option<f64>,
    /// The smallest font size (points).
    pub(crate) min_size: f64,
    pub(crate) cover: bool,
    /// Set on the original's baseline instead of centred on it.
    pub(crate) in_line: bool,
}

/// Renders the overlay of `doc`'s translations over its pages.
pub fn overlay(
    doc: &Document,
    translations: &BTreeMap<String, StoredTranslation>,
    layout: &Layout,
    options: &OverlayOptions,
) -> Overlay {
    let mut placed = Vec::new();
    let mut strip = Vec::new();
    let mut patches = Vec::new();
    let mut pages: BTreeMap<u32, Vec<Piece>> = BTreeMap::new();
    // The last piece of each placed caption, which a key may follow.
    let mut captions: BTreeMap<String, (u32, usize)> = BTreeMap::new();
    let mut keys: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut written = Vec::new();
    let ids = unit_ids(doc);
    for (id, figure) in &ids {
        let id = id.clone();
        if options.skip.contains(&id) {
            continue;
        }
        let (Some(unit), Some(stored)) = (layout.unit(&id), translations.get(&id)) else {
            continue;
        };
        if let Some(figure) = figure {
            if options.labels == LabelMode::Keep {
                continue;
            }
            let Some(source) = original_label(doc, &id) else {
                continue;
            };
            if is_kept(&source.text, stored) {
                continue;
            }
            let in_table = is_table(doc, figure);
            // The setting is about figures; a table has no key.
            let mode = if in_table {
                LabelMode::Place
            } else {
                options.labels
            };
            match label_piece(doc, unit, &stored.text, mode) {
                Some(Label::Key(..)) if in_table => {}
                Some(Label::Place(mut piece)) => {
                    match &piece.patch {
                        Some(patch) => patches.push(patch.clone()),
                        None => strip.push(piece.region.clone()),
                    }
                    piece.english = Some(one_line(&source.text));
                    written.push(WrittenUnit {
                        id: id.clone(),
                        translation: stored.text.clone(),
                        pieces: vec![WrittenPiece {
                            id: piece.id.clone(),
                            latex: piece.latex.trim().to_owned(),
                        }],
                    });
                    pages.entry(piece.region.page).or_default().push(*piece);
                    placed.push(id);
                }
                Some(Label::Key(original, translation)) => {
                    keys.entry(figure.clone())
                        .or_default()
                        .push((id, format!("{original}: {translation}")));
                }
                None => {}
            }
            continue;
        }
        let regions: Vec<&Region> = unit
            .regions
            .iter()
            .filter(|r| r.width() >= 2.0 && r.height() >= 2.0 && page_of(layout, r).is_some())
            .collect();
        if regions.is_empty() || stored.text.trim().is_empty() {
            continue;
        }
        let Some(chunks) = pieces(doc, &stored.text, &regions) else {
            continue;
        };
        let split = chunks.len() > 1;
        let mut unit_pieces = Vec::with_capacity(chunks.len());
        for (n, (region, latex)) in regions.iter().zip(chunks).enumerate() {
            let piece_id = if split {
                format!("{id}/{}", n + 1)
            } else {
                id.clone()
            };
            let first = n == 0;
            unit_pieces.push(WrittenPiece {
                id: piece_id.clone(),
                latex: latex.trim().to_owned(),
            });
            let page = pages.entry(region.page).or_default();
            page.push(Piece {
                id: piece_id,
                region: (*region).clone(),
                latex,
                lead: unit
                    .label
                    .as_deref()
                    .filter(|_| first)
                    .map(|l| with_label(l, "")),
                key: None,
                english: first.then(|| english(doc, &id)).flatten(),
                label: None,
                patch: None,
            });
            captions.insert(id.clone(), (region.page, page.len() - 1));
            strip.push((*region).clone());
        }
        written.push(WrittenUnit {
            id: id.clone(),
            translation: stored.text.clone(),
            pieces: unit_pieces,
        });
        // The lead writes the bullet again.
        if let (Some(label), Some(first)) = (&unit.label, regions.first())
            && is_bullet(label)
        {
            strip.push(bullet_region(first));
        }
        placed.push(id);
    }
    let listed = contents(doc, translations, layout, &options.skip);
    for (n, (region, latex, english)) in listed.into_iter().enumerate() {
        strip.push(region.clone());
        pages.entry(region.page).or_default().push(Piece {
            id: format!("toc.{}", n + 1),
            region,
            latex,
            lead: None,
            key: None,
            english: Some(english),
            label: None,
            patch: None,
        });
    }
    // Keys follow their figure's caption; without a placed caption the labels stay.
    for (figure, entries) in keys {
        let Some(piece) = captions
            .get(&figure)
            .and_then(|(page, index)| pages.get_mut(page)?.get_mut(*index))
        else {
            continue;
        };
        let (label_ids, mut texts): (Vec<String>, Vec<String>) = entries.into_iter().unzip();
        // The same words twice in a figure need one entry.
        let mut seen = BTreeSet::new();
        texts.retain(|t| seen.insert(t.clone()));
        piece.region = key_room(layout, &figure, &piece.region);
        piece.key = Some(format!("{KEY_TITLE} {}.", texts.join("; ")));
        placed.extend(label_ids);
    }
    let order: BTreeMap<&str, usize> = ids
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (id.as_str(), i))
        .collect();
    placed.sort_by_key(|id| order.get(id.as_str()).copied().unwrap_or(usize::MAX));
    written.sort_by_key(|w| order.get(w.id.as_str()).copied().unwrap_or(usize::MAX));
    Overlay {
        main_tex: main_tex(&pages, &options.font_preamble),
        layout_tex: layout_tex(layout, &pages),
        written,
        placed,
        strip,
        patches,
    }
}

/// The original text of unit `id` (a heading or a block) on one line, its placeholders
/// restored.
fn english(doc: &Document, id: &str) -> Option<String> {
    let text = doc.sections.iter().find_map(|s| {
        if s.heading_id() == id {
            return s.translatable_heading();
        }
        s.blocks
            .iter()
            .find(|b| b.id() == id)
            .and_then(Block::translatable_text)
    })?;
    let restored =
        placeholder::restore(text, &doc.placeholders).unwrap_or_else(|_| text.to_owned());
    Some(one_line(&restored))
}

/// `text` with its runs of white space made one space each.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The lines of the table of contents whose section (or figure) is translated, with their
/// LaTeX, and the table's title if there are any.
fn contents(
    doc: &Document,
    translations: &BTreeMap<String, StoredTranslation>,
    layout: &Layout,
    skip: &BTreeSet<String>,
) -> Vec<(Region, String, String)> {
    let set = |entry: &ContentsEntry| {
        let r = &entry.region;
        if page_of(layout, r).is_none() || r.width() < 2.0 || r.height() < 2.0 {
            return None;
        }
        let text = if entry.title {
            contents_title(&entry.text)?.to_owned()
        } else {
            let unit = entry.unit.as_ref().filter(|u| !skip.contains(*u))?;
            render(doc, &translations.get(unit)?.text)?
        };
        let number = match &entry.number {
            Some(n) if entry.start > 0.0 => {
                format!("\\makebox[{:.2}bp][l]{{{}}}", entry.start, escape(n))
            }
            Some(n) => format!("{} ", escape(n)),
            None => String::new(),
        };
        let page = match &entry.page {
            Some(page) if entry.dots => format!("\\ \\dotfill\\ {}", escape(page)),
            Some(page) => format!("\\hspace*{{\\fill}}{}", escape(page)),
            None => String::new(),
        };
        let latex = format!("{number}{}{page}", text.trim());
        Some((r.clone(), latex, one_line(&entry.text)))
    };
    if !layout.contents.iter().any(|e| !e.title && set(e).is_some()) {
        return Vec::new();
    }
    layout.contents.iter().filter_map(set).collect()
}

fn contents_title(title: &str) -> Option<&'static str> {
    match title.trim().to_lowercase().as_str() {
        "contents" | "table of contents" => Some("Mục lục"),
        "list of figures" => Some("Danh sách hình"),
        "list of tables" => Some("Danh sách bảng"),
        "list of algorithms" => Some("Danh sách thuật toán"),
        _ => None,
    }
}

fn is_table(doc: &Document, id: &str) -> bool {
    doc.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .any(|b| b.id() == id && matches!(b, Block::Table { .. }))
}

/// Whether a unit's label is a list item's bullet, not a number or a caption's label.
fn is_bullet(label: &str) -> bool {
    !label.trim().is_empty() && !label.chars().any(char::is_alphanumeric)
}

/// Where the bullet of a list item stands: left of its first line.
fn bullet_region(item: &Region) -> Region {
    Region {
        x0: (item.x0 - BULLET_REACH * item.size).max(0.0),
        x1: item.x0,
        bottom: item.top + item.size,
        indent: 0.0,
        lines: 1,
        ..item.clone()
    }
}

/// `RRGGBB`, as `xcolor` reads it.
fn is_color(text: &str) -> bool {
    text.len() == 6
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// The region of caption `id` with room for a key: as wide as the column (the narrowest
/// text of several lines around it on the page) and up to a line taller, but never into
/// another unit. Without it a key would shrink a one-line caption past reading.
fn key_room(layout: &Layout, id: &str, caption: &Region) -> Region {
    let others = || {
        layout
            .units
            .iter()
            .filter(|u| u.id != id)
            .flat_map(|u| u.regions.iter().map(move |r| (r, u.drawn.is_some())))
            .filter(|(r, _)| r.page == caption.page)
    };
    let beside = |r: &Region, x0: f64, x1: f64| r.x0 < x1 && r.x1 > x0;
    let mut out = caption.clone();
    let column = others()
        .filter(|(r, label)| {
            !label && r.lines > 1 && r.x0 <= caption.x0 + 1.0 && r.x1 >= caption.x1 - 1.0
        })
        .map(|(r, _)| r)
        .min_by(|a, b| a.width().total_cmp(&b.width()));
    if let Some(column) = column {
        let (x0, x1) = (column.x0.min(caption.x0), column.x1.max(caption.x1));
        let bottom = caption.bottom + KEY_ROOM * caption.size;
        let free = !others().any(|(r, _)| {
            beside(r, x0, x1) && r.top < bottom && r.bottom > caption.top
                // What is above or below the caption itself only limits its height.
                && !beside(r, caption.x0, caption.x1)
        });
        if free {
            (out.x0, out.x1) = (x0, x1);
        }
    }
    let below = others()
        .filter(|(r, _)| beside(r, out.x0, out.x1) && r.top >= caption.bottom - 1.0)
        .map(|(r, _)| r.top - 0.3 * caption.size)
        .fold(f64::INFINITY, f64::min);
    out.bottom = (caption.bottom + KEY_ROOM * caption.size)
        .min(below)
        .max(caption.bottom);
    out
}

/// Every translatable unit, in document order: each heading, then its blocks, a figure's
/// labels after it (with the figure's ID).
fn unit_ids(doc: &Document) -> Vec<(String, Option<String>)> {
    let mut ids = Vec::new();
    for section in &doc.sections {
        if section.translatable_heading().is_some() {
            ids.push((section.heading_id(), None));
        }
        for block in &section.blocks {
            if block.translatable_text().is_some() {
                ids.push((block.id().to_owned(), None));
            }
            for label in block.labels() {
                ids.push((label.id.clone(), Some(block.id().to_owned())));
            }
        }
    }
    ids
}

enum Label {
    Place(Box<Piece>),
    /// The original and the translation, as LaTeX, for the key.
    Key(String, String),
}

/// A figure label's translation set in the figure, or for the key if it would not fit;
/// `None` if it does not restore or the label has no layout.
fn label_piece(doc: &Document, unit: &UnitLayout, text: &str, mode: LabelMode) -> Option<Label> {
    let drawn = unit.drawn.as_ref()?;
    let region = unit.regions.first()?;
    if text.trim().is_empty() || region.size <= 0.0 {
        return None;
    }
    let source = original_label(doc, &unit.id)?;
    let latex = render(doc, text)?;
    let original = render(doc, &source.text)?;
    let patch = (source.kind == LabelKind::Raster).then(|| Patch::around(&unit.id, region));
    match label_place(region, drawn, text) {
        Some(place) if mode != LabelMode::KeyOnly => Some(Label::Place(Box::new(Piece {
            id: unit.id.clone(),
            region: region.clone(),
            latex,
            lead: None,
            key: None,
            english: None,
            label: Some(place),
            patch,
        }))),
        _ => Some(Label::Key(original, latex.trim().to_owned())),
    }
}

/// How the translation `text` of a label at `region` is set in the figure, or `None` if
/// it would not fit (or the label is too small to read).
pub(crate) fn label_place(region: &Region, drawn: &Drawn, text: &str) -> Option<LabelPlace> {
    let along = if drawn.rotation % 180 == 90 {
        region.height()
    } else {
        region.width()
    };
    let room = match drawn.align {
        DrawnAlign::Left => along + drawn.after.max(0.0),
        DrawnAlign::Center => along + 2.0 * drawn.before.min(drawn.after).max(0.0),
    };
    let min_size = (region.size * LABEL_MIN_SCALE)
        .max(LABEL_MIN_SIZE)
        .min(region.size);
    let plain = placeholder::without_format(text);
    let width = |text: &str| {
        #[allow(clippy::cast_precision_loss)] // Label lengths are far below 2^52.
        let chars = text.trim().chars().count() as f64;
        chars * CHAR_WIDTH * min_size
    };
    let several = region.lines > 1;
    let longest = if several {
        // The words break where they do, so no line is quite full.
        let words = plain.split_whitespace().map(width).fold(0.0, f64::max);
        words.max(width(&plain) / (f64::from(region.lines) * LINE_FILL))
    } else {
        width(&plain)
    };
    let fits = region.size >= LABEL_KEY_SIZE && longest <= room;
    fits.then_some(LabelPlace {
        rotation: drawn.rotation % 360,
        align: drawn.align,
        room,
        height: several.then(|| region.height() + LINES_ROOM * region.size),
        min_size,
        cover: drawn.in_form,
        in_line: drawn.in_line && !several && drawn.rotation == 0,
    })
}

/// Label `id` of the Document.
fn original_label<'a>(doc: &'a Document, id: &str) -> Option<&'a crate::schema::FigureLabel> {
    doc.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .flat_map(|b| b.labels())
        .find(|l| l.id == id)
}

fn page_of<'a>(layout: &'a Layout, region: &Region) -> Option<&'a crate::layout::PageSize> {
    let index = usize::try_from(region.page).ok()?.checked_sub(1)?;
    layout.pages.get(index)
}

/// The LaTeX for each region, or `None` if the translation does not restore.
fn pieces(doc: &Document, text: &str, regions: &[&Region]) -> Option<Vec<String>> {
    if regions.len() == 1 {
        return Some(vec![render(doc, text)?]);
    }
    let plain = placeholder::without_format(text);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let room: Vec<f64> = regions
        .iter()
        .map(|r| r.width() * f64::from(r.lines.max(1)))
        .collect();
    let total_room: f64 = room.iter().sum();
    let total_chars: usize = words.iter().map(|w| w.chars().count() + 1).sum();
    let mut chunks = Vec::with_capacity(regions.len());
    let mut next = 0;
    let mut used = 0.0;
    for (i, share) in room.iter().enumerate() {
        used += share;
        let last = i + 1 == regions.len();
        let goal = if total_room > 0.0 {
            used / total_room
        } else {
            1.0
        };
        let mut chunk = Vec::new();
        while next < words.len() {
            let done: usize = words[..next].iter().map(|w| w.chars().count() + 1).sum();
            #[allow(clippy::cast_precision_loss)] // Text lengths are far below 2^52.
            let reached = done as f64 / total_chars.max(1) as f64;
            if !last && reached >= goal && !chunk.is_empty() {
                break;
            }
            chunk.push(words[next]);
            next += 1;
        }
        chunks.push(render(doc, &chunk.join(" "))?);
    }
    Some(chunks)
}

/// A translation as LaTeX: escaped, placeholders restored.
fn render(doc: &Document, text: &str) -> Option<String> {
    placeholder::restore_with(text, &doc.placeholders, escape, placeholder_overlay).ok()
}

/// As in the LaTeX export, except citations, which keep the paper's own numbers.
pub(crate) fn placeholder_overlay(p: &Placeholder, closing: bool) -> String {
    if p.kind != PlaceholderKind::Citation {
        return placeholder_latex(p, closing);
    }
    let value = p.value.trim();
    let keys: Vec<&str> = last_group(value)
        .unwrap_or(value)
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect();
    format!("[{}]", escape(&keys.join(", ")))
}

/// The unit's text after its label: a bullet hangs left of the text, a heading number is
/// followed by a wider space, a caption's label is translated.
fn with_label(label: &str, text: &str) -> String {
    let label = label.trim();
    if is_bullet(label) {
        return format!("\\llap{{{}\\hspace{{0.5em}}}}{text}", escape(label));
    }
    let translated = vietnamese_label(label);
    if translated != label || label.ends_with([':', '.', '|']) {
        return format!("{} {text}", escape(&translated));
    }
    format!("{}\\quad {text}", escape(label))
}

/// `Figure 2:` → `Hình 2:`, `Table IV.` → `Bảng IV.`, `Algorithm 1` → `Thuật toán 1`; other labels stay.
fn vietnamese_label(label: &str) -> String {
    let word_end = label
        .find(|c: char| !(c.is_alphabetic() || c == '.'))
        .unwrap_or(label.len());
    let (word, rest) = label.split_at(word_end);
    let lower = word.to_lowercase();
    let name = if lower.starts_with("fig") {
        "Hình"
    } else if lower.starts_with("tab") {
        "Bảng"
    } else if lower == "algorithm" {
        "Thuật toán"
    } else {
        return label.to_owned();
    };
    format!("{name}{rest}")
}

const MAIN_HEAD: &str = "% PaperZ overlay project, format FORMAT: the translation set into the pages of the\n\
% original PDF. Each pztext environment below holds one unit, in reading order, under the\n\
% page it is on; the \"% EN:\" line above it is the original. Edit the text between\n\
% \\begin{pztext}{...} and \\end{pztext}, and keep the IDs: paperz-layout.tex says where\n\
% each one goes, and paperz-overlay.sty sets it there, shrinking the font until it fits.\n\
\\documentclass{article}\n\
\\usepackage{amsmath,amssymb}\n\
\\usepackage{url}\n\
\\usepackage{paperz-overlay}\n";

const LAYOUT_HEAD: &str = "% paperz-layout.tex, format FORMAT: where each unit of main.tex goes on the pages of\n\
% original.pdf. PaperZ writes this file again with each project: edit main.tex instead.\n\
% Lengths are in PostScript points (bp), from the lower-left corner of the page, y upwards;\n\
% turns are in degrees counter-clockwise. A \\pzbox's (x, y) is where its first baseline\n\
% starts; a \\pzlabelbox hangs from (x, y) on its `side' (centred when none is given).\n";

fn main_tex(pages: &BTreeMap<u32, Vec<Piece>>, font_preamble: &str) -> String {
    let mut out = MAIN_HEAD.replace("FORMAT", &FORMAT.to_string());
    out.push_str(font_preamble);
    let _ = writeln!(out, "\\input{{{}}}", LAYOUT_TEX.trim_end_matches(".tex"));
    out.push_str("\\begin{document}\n");
    for (number, pieces) in pages {
        let _ = writeln!(out, "\n% ===== Trang {number} =====");
        for piece in pieces {
            out.push('\n');
            if let Some(english) = &piece.english {
                let _ = writeln!(out, "% EN: {english}");
            }
            if let Some(key) = &piece.key {
                let _ = writeln!(
                    out,
                    "% The key of the figure's words, after its caption: edit them in PaperZ.\n\
                     \\begin{{pzkey}}{{{}}}\n{key}\n\\end{{pzkey}}",
                    piece.id
                );
            }
            let _ = writeln!(
                out,
                "\\begin{{pztext}}{{{}}}\n{}\n\\end{{pztext}}",
                piece.id,
                piece.latex.trim()
            );
        }
    }
    out.push_str("\n\\pzpages\n\\end{document}\n");
    out
}

fn layout_tex(layout: &Layout, pages: &BTreeMap<u32, Vec<Piece>>) -> String {
    let mut out = LAYOUT_HEAD.replace("FORMAT", &FORMAT.to_string());
    for (index, page) in layout.pages.iter().enumerate() {
        let _ = writeln!(
            out,
            "\\pzpagesize{{{}}}{{{:.2}}}{{{:.2}}}",
            index + 1,
            page.width,
            page.height
        );
    }
    for (index, page) in layout.pages.iter().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let Some(pieces) = pages.get(&number) else {
            continue;
        };
        let _ = writeln!(out, "% ===== Trang {number} =====");
        // Covers first, so no label's cover hides another's translation.
        for piece in pieces {
            if let Some(patch) = &piece.patch {
                let _ = writeln!(
                    out,
                    "\\pzpatch{{page={number}, x={:.2}, y={:.2}, w={:.2}, h={:.2}, file={}}}",
                    patch.x0,
                    page.height - patch.bottom,
                    patch.x1 - patch.x0,
                    patch.bottom - patch.top,
                    patch.path(),
                );
            } else if piece.label.as_ref().is_some_and(|l| l.cover) {
                let c = cover(&piece.region, page.height);
                let _ = writeln!(
                    out,
                    "\\pzcover{{page={number}, x={:.2}, y={:.2}, w={:.2}, h={:.2}}}",
                    c.0, c.1, c.2, c.3
                );
            }
        }
        for piece in pieces {
            let r = &piece.region;
            if let Some(label) = &piece.label {
                let (x, y, side) = label_anchor(r, page.height, label);
                let _ = write!(
                    out,
                    "\\pzlabelbox{{{}}}{{page={number}, x={x:.2}, y={y:.2}, room={:.2}, size={:.2}, min={:.2}",
                    piece.id, label.room, r.size, label.min_size,
                );
                if label.rotation != 0 && !label.in_line {
                    let _ = write!(out, ", turn={}", label.rotation);
                }
                if !side.is_empty() {
                    let _ = write!(out, ", side={side}");
                }
                if label.in_line {
                    out.push_str(", inline");
                }
                if let Some(height) = label.height {
                    let align = match label.align {
                        DrawnAlign::Left => "left",
                        DrawnAlign::Center => "center",
                    };
                    let _ = write!(out, ", lines={height:.2}, align={align}");
                }
                out.push_str("}\n");
                continue;
            }
            let _ = write!(
                out,
                "\\pzbox{{{}}}{{page={number}, x={:.2}, y={:.2}, w={:.2}, h={:.2}, size={:.2}, indent={:.2}",
                piece.id,
                r.x0,
                // The first line stands on the baseline of the original's.
                page.height - r.top - ASCENT * r.size,
                r.width(),
                r.height(),
                r.size,
                r.indent,
            );
            if r.bold {
                out.push_str(", bold");
            }
            if let Some(color) = r.color.as_deref().filter(|c| is_color(c)) {
                let _ = write!(out, ", color={color}");
            }
            out.push_str("}\n");
            if let Some(lead) = &piece.lead {
                let _ = writeln!(out, "\\pzlead{{{}}}{{{lead}}}", piece.id);
            }
        }
    }
    out
}

/// The white box over the label at `r`: its lower-left corner, width and height.
fn cover(r: &Region, page_height: f64) -> (f64, f64, f64, f64) {
    let pad = COVER_PAD * r.size;
    (
        r.x0 - pad,
        page_height - r.bottom - pad,
        r.width() + 2.0 * pad,
        r.height() + 2.0 * pad,
    )
}

/// A `\put` of a white box over the label at `r`, a little larger than its bounds (which
/// may stop short of its glyphs' tops); `unit` is what the picture's lengths count in.
pub(crate) fn cover_tex(r: &Region, page_height: f64, unit: &str) -> String {
    let (x, y, w, h) = cover(r, page_height);
    format!(
        "  \\put({x:.2},{y:.2}){{\\textcolor{{white}}{{\\rule{{{w:.2}{unit}}}{{{h:.2}{unit}}}}}}}%\n"
    )
}

/// A `\put` that sets a figure label with `command` (`\pzlabel`, taking the room, the
/// size and the smallest size; `\pzlabels` for one on several lines, which also takes the
/// height and the alignment): centred on the original (or starting where it started, if
/// left-aligned), turned as it was.
pub(crate) fn label_tex(
    r: &Region,
    page_height: f64,
    label: &LabelPlace,
    latex: &str,
    command: &str,
) -> String {
    let mut text = format!(
        "{command}{}{{{:.2}}}{{{:.2}}}{{{:.2}}}",
        if label.height.is_some() { "s" } else { "" },
        label.room,
        r.size,
        label.min_size,
    );
    if let Some(height) = label.height {
        let align = match label.align {
            DrawnAlign::Left => "\\raggedright",
            DrawnAlign::Center => "\\centering",
        };
        let _ = write!(text, "{{{height:.2}}}{{{align}}}");
    }
    let _ = write!(text, "{{{}}}", latex.trim());
    let (x, y, side) = label_anchor(r, page_height, label);
    let side = if side.is_empty() {
        String::new()
    } else {
        format!("[{side}]")
    };
    if label.in_line {
        return format!("  \\put({x:.2},{y:.2}){{\\makebox(0,0){side}{{\\smash{{{text}}}}}}}%\n");
    }
    let boxed = format!("\\makebox(0,0){side}{{{text}}}");
    let turned = if label.rotation == 0 {
        boxed
    } else {
        format!("\\rotatebox{{{}}}{{{boxed}}}", label.rotation)
    };
    format!("  \\put({x:.2},{y:.2}){{{turned}}}%\n")
}

/// The point a label's translation hangs from, and which side of it the text goes
/// (`makebox` positions; empty for centred): on the original's baseline for a label in a
/// line, else centred on the original, or from where it started if it is left-aligned.
fn label_anchor(r: &Region, page_height: f64, label: &LabelPlace) -> (f64, f64, &'static str) {
    let cx = (r.x0 + r.x1) / 2.0;
    let cy = page_height - (r.top + r.bottom) / 2.0;
    if label.in_line {
        let baseline = page_height - (r.bottom - DESCENT * r.size);
        return match label.align {
            DrawnAlign::Left => (r.x0, baseline, "bl"),
            DrawnAlign::Center => (cx, baseline, "b"),
        };
    }
    match (label.align, label.rotation) {
        (DrawnAlign::Center, _) => (cx, cy, ""),
        (DrawnAlign::Left, 90) => (cx, page_height - r.bottom, "l"),
        (DrawnAlign::Left, 180) => (r.x1, cy, "l"),
        (DrawnAlign::Left, 270) => (cx, page_height - r.top, "l"),
        (DrawnAlign::Left, _) => (r.x0, cy, "l"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Drawn, PageSize};
    use crate::schema::{Block, Section, Source, SourceKind};
    use crate::translation::{TranslationMode, TranslationOrigin, TranslationStatus};

    fn region(page: u32, x0: f64, top: f64, lines: u32) -> Region {
        Region {
            page,
            x0,
            top,
            x1: x0 + 200.0,
            bottom: top + 12.0 * f64::from(lines),
            size: 10.0,
            indent: 0.0,
            color: None,
            lines,
            bold: false,
        }
    }

    /// The overlay of `doc()` with its first paragraph in one region, changed by `change`.
    fn one_paragraph(change: impl FnOnce(&mut UnitLayout)) -> Overlay {
        let mut unit = UnitLayout {
            id: "s1.b1".to_owned(),
            regions: vec![region(1, 72.0, 100.0, 2)],
            label: None,
            drawn: None,
        };
        change(&mut unit);
        let layout = Layout {
            pages: vec![PageSize {
                width: 595.0,
                height: 842.0,
            }],
            units: vec![unit],
            figures: Vec::new(),
            contents: Vec::new(),
        };
        let translations = BTreeMap::from([("s1.b1".to_owned(), stored("Một ý."))]);
        overlay(&doc(), &translations, &layout, &OverlayOptions::default())
    }

    #[test]
    fn a_bullet_written_again_is_taken_off_the_page() {
        let out = one_paragraph(|unit| unit.label = Some("•".to_owned()));
        assert_eq!(out.strip.len(), 2);
        let bullet = &out.strip[1];
        assert!((bullet.x0, bullet.x1, bullet.bottom) == (52.0, 72.0, 110.0));
        // A number stands inside the text's own region.
        let out = one_paragraph(|unit| unit.label = Some("2.1".to_owned()));
        assert_eq!(out.strip.len(), 1);
    }

    #[test]
    fn text_that_is_not_black_keeps_its_colour() {
        let out = one_paragraph(|unit| unit.regions[0].color = Some("FFFFFF".to_owned()));
        assert!(
            out.layout_tex.contains(", color=FFFFFF}"),
            "{}",
            out.layout_tex
        );
        let out = one_paragraph(|unit| unit.regions[0].color = Some("}\\bad".to_owned()));
        assert!(!out.layout_tex.contains("bad"));
    }

    fn stored(text: &str) -> StoredTranslation {
        StoredTranslation {
            text: text.to_owned(),
            origin: TranslationOrigin::Machine,
            model: None,
            prompt_version: None,
            mode: Some(TranslationMode::Draft),
            status: TranslationStatus::Ok,
        }
    }

    fn doc() -> Document {
        let mut placeholders = BTreeMap::new();
        placeholders.insert(
            "C1".to_owned(),
            Placeholder {
                kind: PlaceholderKind::Citation,
                value: "\\cite{3,4}".to_owned(),
            },
        );
        placeholders.insert(
            "M1".to_owned(),
            Placeholder {
                kind: PlaceholderKind::MathInline,
                value: "α + 1".to_owned(),
            },
        );
        Document {
            schema_version: crate::schema::SCHEMA_VERSION,
            doc_id: "sha256:x".to_owned(),
            source: Source {
                kind: SourceKind::PdfBasic,
                reference: "p.pdf".to_owned(),
            },
            title: "T".to_owned(),
            authors: Vec::new(),
            sections: vec![Section {
                id: "s1".to_owned(),
                heading: "Introduction".to_owned(),
                level: 1,
                blocks: vec![
                    Block::Paragraph {
                        id: "s1.b1".to_owned(),
                        text: "Long text ⟦C1⟧ with ⟦M1⟧.".to_owned(),
                        page: Some(1),
                    },
                    Block::Figure {
                        id: "s1.b2".to_owned(),
                        caption: Some("A plot.".to_owned()),
                        asset: None,
                        page: Some(2),
                        labels: Vec::new(),
                    },
                    Block::Paragraph {
                        id: "s1.b3".to_owned(),
                        text: "Not translated.".to_owned(),
                        page: Some(2),
                    },
                ],
            }],
            placeholders,
            references: Vec::new(),
        }
    }

    fn layout() -> Layout {
        let mut heading = region(1, 72.0, 80.0, 1);
        heading.bold = true;
        Layout {
            pages: vec![
                PageSize {
                    width: 612.0,
                    height: 792.0,
                },
                PageSize {
                    width: 612.0,
                    height: 792.0,
                },
            ],
            figures: Vec::new(),
            contents: Vec::new(),
            units: vec![
                UnitLayout {
                    id: "s1.h".to_owned(),
                    regions: vec![heading],
                    label: None,
                    drawn: None,
                },
                UnitLayout {
                    id: "s1.b1".to_owned(),
                    regions: vec![region(1, 72.0, 100.0, 4), region(1, 320.0, 72.0, 4)],
                    label: None,
                    drawn: None,
                },
                UnitLayout {
                    id: "s1.b2".to_owned(),
                    regions: vec![region(2, 72.0, 300.0, 1)],
                    label: Some("Figure 1:".to_owned()),
                    drawn: None,
                },
                UnitLayout {
                    id: "s1.b3".to_owned(),
                    regions: vec![region(2, 72.0, 400.0, 2)],
                    label: None,
                    drawn: None,
                },
            ],
        }
    }

    fn translations() -> BTreeMap<String, StoredTranslation> {
        BTreeMap::from([
            ("s1.h".to_owned(), stored("Giới thiệu")),
            (
                "s1.b1".to_owned(),
                stored("Một đoạn văn bản dài ⟦C1⟧ có ⟦M1⟧ và 100% chữ."),
            ),
            ("s1.b2".to_owned(), stored("Một biểu đồ.")),
        ])
    }

    #[test]
    fn translated_units_are_placed_where_their_text_was() {
        let out = overlay(
            &doc(),
            &translations(),
            &layout(),
            &OverlayOptions::default(),
        );
        assert_eq!(out.placed, ["s1.h", "s1.b1", "s1.b2"]);
        // Two regions for the paragraph: each is stripped and gets part of the text.
        assert_eq!(out.strip.len(), 4);
        let (tex, layout) = (&out.main_tex, &out.layout_tex);
        // The first line stands on the baseline of the original's.
        assert!(
            layout.contains("\\pzbox{s1.h}{page=1, x=72.00, y=704.00, w=200.00, h=12.00, size=10.00, indent=0.00, bold}\n"),
            "{layout}"
        );
        assert!(
            tex.contains("% EN: Introduction\n\\begin{pztext}{s1.h}\nGiới thiệu\n\\end{pztext}\n"),
            "{tex}"
        );
        assert!(
            tex.contains("% EN: Long text \\cite{3,4} with α + 1.\n"),
            "{tex}"
        );
        assert!(tex.contains("[3, 4]"), "{tex}");
        assert!(tex.contains("\\(\\alpha"), "{tex}");
        assert!(tex.contains("100\\%"), "{tex}");
        assert!(
            tex.contains("\\begin{pztext}{s1.b2}\nMột biểu đồ.\n"),
            "{tex}"
        );
        assert!(layout.contains("\\pzlead{s1.b2}{Hình 1: }\n"), "{layout}");
        // The untranslated paragraph is neither stripped nor overlaid.
        assert!(!tex.contains("Not translated"));
        assert!(
            layout.contains("\\pzpagesize{2}{612.00}{792.00}\n"),
            "{layout}"
        );
        assert!(tex.contains("\\input{paperz-layout}\n\\begin{document}\n"));
        assert!(tex.ends_with("\\pzpages\n\\end{document}\n"));
        // What main.tex holds, to read edits back.
        let written: Vec<(&str, Vec<&str>)> = out
            .written
            .iter()
            .map(|w| {
                (
                    w.id.as_str(),
                    w.pieces.iter().map(|p| p.id.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            written,
            [
                ("s1.h", vec!["s1.h"]),
                ("s1.b1", vec!["s1.b1/1", "s1.b1/2"]),
                ("s1.b2", vec!["s1.b2"])
            ]
        );
        assert_eq!(out.written[2].pieces[0].latex, "Một biểu đồ.");
        assert_eq!(out.written[2].translation, "Một biểu đồ.");
    }

    #[test]
    fn a_split_unit_keeps_every_word_in_order() {
        let out = overlay(
            &doc(),
            &translations(),
            &layout(),
            &OverlayOptions::default(),
        );
        let tex = &out.main_tex;
        let first = tex.find("Một đoạn").unwrap_or(usize::MAX);
        let last = tex.find("chữ.").unwrap_or(0);
        assert!(first < last, "{tex}");
        let first_piece = tex.find("\\begin{pztext}{s1.b1/1}\nMột đoạn");
        let second_piece = tex.find("\\begin{pztext}{s1.b1/2}\n");
        assert!(first_piece.is_some() && first_piece < second_piece, "{tex}");
        // The original goes above the first piece only.
        assert_eq!(tex.matches("% EN: Long text").count(), 1, "{tex}");
    }

    #[test]
    fn skipped_and_broken_units_stay_as_they_are() {
        let mut t = translations();
        t.insert("s1.b2".to_owned(), stored("Mất ⟦M9⟧ rồi."));
        let options = OverlayOptions {
            skip: BTreeSet::from(["s1.h".to_owned()]),
            ..OverlayOptions::default()
        };
        let out = overlay(&doc(), &t, &layout(), &options);
        assert_eq!(out.placed, ["s1.b1"]);
        assert_eq!(out.layout_tex.matches("\n\\pzbox{").count(), 2);
        assert_eq!(out.main_tex.matches("\n\\begin{pztext}").count(), 2);
        // Nothing is set over page 2.
        assert!(!out.layout_tex.contains("Trang 2"), "{}", out.layout_tex);
    }

    fn label(id: &str, text: &str) -> crate::schema::FigureLabel {
        crate::schema::FigureLabel {
            id: id.to_owned(),
            text: text.to_owned(),
            kind: crate::schema::LabelKind::Vector,
            bbox: None,
            size: None,
            rotation: None,
            align: None,
        }
    }

    fn label_unit(id: &str, x0: f64, top: f64, width: f64, drawn: Drawn) -> UnitLayout {
        let (w, h) = if drawn.rotation % 180 == 90 {
            (8.0, width)
        } else {
            (width, 8.0)
        };
        UnitLayout {
            id: id.to_owned(),
            regions: vec![Region {
                page: 2,
                x0,
                top,
                x1: x0 + w,
                bottom: top + h,
                size: 9.0,
                indent: 0.0,
                color: None,
                lines: 1,
                bold: false,
            }],
            label: None,
            drawn: Some(drawn),
        }
    }

    fn drawn(rotation: u32, before: f64, after: f64) -> Drawn {
        Drawn {
            rotation,
            align: DrawnAlign::Center,
            before,
            after,
            in_form: true,
            in_line: false,
        }
    }

    /// The plot of `doc()` with an x label, a y label and a legend entry with no room.
    fn with_labels() -> (Document, Layout, BTreeMap<String, StoredTranslation>) {
        let mut d = doc();
        if let Block::Figure { labels, .. } = &mut d.sections[0].blocks[1] {
            *labels = vec![
                label("s1.b2.l1", "Epoch"),
                label("s1.b2.l2", "Loss value"),
                label("s1.b2.l3", "Our method"),
            ];
        }
        let mut l = layout();
        l.units.push(label_unit(
            "s1.b2.l1",
            150.0,
            280.0,
            27.0,
            drawn(0, 60.0, 60.0),
        ));
        l.units.push(label_unit(
            "s1.b2.l2",
            60.0,
            200.0,
            44.0,
            drawn(90, 40.0, 40.0),
        ));
        let mut legend = drawn(0, 0.0, 1.5);
        legend.align = DrawnAlign::Left;
        l.units
            .push(label_unit("s1.b2.l3", 200.0, 150.0, 50.0, legend));
        let mut t = translations();
        t.insert("s1.b2.l1".to_owned(), stored("Số vòng huấn luyện"));
        t.insert("s1.b2.l2".to_owned(), stored("Giá trị mất mát"));
        t.insert("s1.b2.l3".to_owned(), stored("Phương pháp của chúng tôi"));
        (d, l, t)
    }

    #[test]
    fn figure_labels_are_set_in_the_figure_where_they_fit() {
        let (d, l, t) = with_labels();
        let out = overlay(&d, &t, &l, &OverlayOptions::default());
        assert_eq!(
            out.placed,
            ["s1.h", "s1.b1", "s1.b2", "s1.b2.l1", "s1.b2.l2", "s1.b2.l3"]
        );
        let (tex, layout) = (&out.main_tex, &out.layout_tex);
        // Centred on the original x label, with the room beside it.
        assert!(
            layout.contains("\\pzlabelbox{s1.b2.l1}{page=2, x=163.50, y=508.00, room=147.00, size=9.00, min=6.30}\n"),
            "{layout}"
        );
        assert!(
            layout.contains("\\pzlabelbox{s1.b2.l2}{page=2, x=64.00, y=570.00, room=124.00, size=9.00, min=6.30, turn=90}\n"),
            "{layout}"
        );
        assert!(
            tex.contains(
                "% EN: Epoch\n\\begin{pztext}{s1.b2.l1}\nSố vòng huấn luyện\n\\end{pztext}"
            ),
            "{tex}"
        );
        // The text is inside an included figure: a white box covers it first.
        let cover = layout.find("\\pzcover{page=2, x=148.38, y=502.38, w=30.24, h=11.24}\n");
        let label = layout.find("\\pzlabelbox{s1.b2.l1}");
        assert!(cover.is_some() && cover < label, "{layout}");
        // Placed labels are stripped too; the keyed one keeps its original words.
        assert_eq!(out.strip.len(), 4 + 2);
        // The legend entry has no room: it goes into the key under the caption.
        let key = tex.find(
            "\\begin{pzkey}{s1.b2}\nChữ trong hình: Our method: Phương pháp của chúng tôi.\n\\end{pzkey}\n",
        );
        let caption = tex.find("\\begin{pztext}{s1.b2}\nMột biểu đồ.\n");
        assert!(key.is_some() && key < caption, "{tex}");
        // A keyed label is not a unit of main.tex.
        assert!(!tex.contains("{s1.b2.l3}"), "{tex}");
    }

    #[test]
    fn labels_read_from_a_picture_are_painted_over_not_stripped() {
        let (mut d, l, t) = with_labels();
        if let Block::Figure { labels, .. } = &mut d.sections[0].blocks[1] {
            for label in labels.iter_mut() {
                label.kind = LabelKind::Raster;
            }
        }
        let out = overlay(&d, &t, &l, &OverlayOptions::default());
        // Only the paragraphs are stripped; each placed label has a patch.
        assert_eq!(out.strip.len(), 4);
        let names: Vec<_> = out.patches.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["s1-b2-l1", "s1-b2-l2"]);
        let p = &out.patches[0];
        assert_eq!((p.x0, p.top, p.x1, p.bottom), (147.3, 277.3, 179.7, 290.7));
        assert_eq!((p.label.x0, p.label.bottom), (150.0, 288.0));
        let layout = &out.layout_tex;
        let patch = layout.find(
            "\\pzpatch{page=2, x=147.30, y=501.30, w=32.40, h=13.40, file=pz-patches/s1-b2-l1.png}\n",
        );
        let label = layout.find("\\pzlabelbox{s1.b2.l1}");
        assert!(patch.is_some() && patch < label, "{layout}");
        assert!(!layout.contains("\\pzcover"), "{layout}");
    }

    #[test]
    fn a_caption_with_a_key_takes_the_free_room_of_its_column() {
        let at = |x0: f64, x1: f64, top: f64, lines: u32| Region {
            x1,
            ..region(1, x0, top, lines)
        };
        let unit = |id: &str, region: Region| UnitLayout {
            id: id.into(),
            regions: vec![region],
            label: None,
            drawn: None,
        };
        let caption = at(150.0, 250.0, 300.0, 1);
        let mut l = Layout {
            units: vec![
                unit("c", caption.clone()),
                unit("text", at(100.0, 300.0, 400.0, 3)),
                unit("title", at(50.0, 560.0, 50.0, 2)),
            ],
            ..Layout::default()
        };
        let room = key_room(&l, "c", &caption);
        assert_eq!((room.x0, room.x1), (100.0, 300.0));
        assert_eq!(room.bottom, caption.bottom + KEY_ROOM * caption.size);

        // Text right below stops it; a caption beside it keeps it as narrow as it was.
        l.units
            .push(unit("near", at(100.0, 300.0, caption.bottom + 5.0, 1)));
        let room = key_room(&l, "c", &caption);
        assert_eq!(room.bottom, caption.bottom + 5.0 - 0.3 * caption.size);
        l.units.push(unit("side", at(260.0, 300.0, 300.0, 1)));
        let room = key_room(&l, "c", &caption);
        assert_eq!((room.x0, room.x1), (150.0, 250.0));
    }

    #[test]
    fn small_labels_go_into_the_key() {
        let (d, mut l, t) = with_labels();
        for unit in l.units.iter_mut().filter(|u| u.drawn.is_some()) {
            unit.regions[0].size = 3.5;
        }
        let out = overlay(&d, &t, &l, &OverlayOptions::default());
        assert!(
            !out.layout_tex.contains("\n\\pzlabelbox"),
            "{}",
            out.layout_tex
        );
        assert!(out.main_tex.contains(
            "Chữ trong hình: Epoch: Số vòng huấn luyện; Loss value: Giá trị mất mát; Our method:"
        ));
        assert_eq!(out.strip.len(), 4);
    }

    #[test]
    fn label_modes() {
        let (d, l, t) = with_labels();
        let key_only = OverlayOptions {
            labels: LabelMode::KeyOnly,
            ..OverlayOptions::default()
        };
        let out = overlay(&d, &t, &l, &key_only);
        assert!(!out.layout_tex.contains("\n\\pzlabelbox"));
        assert!(out.main_tex.contains("Chữ trong hình: Epoch:"));
        assert_eq!(out.placed.len(), 6);
        let keep = OverlayOptions {
            labels: LabelMode::Keep,
            ..OverlayOptions::default()
        };
        let out = overlay(&d, &t, &l, &keep);
        assert_eq!(out.placed, ["s1.h", "s1.b1", "s1.b2"]);
        assert!(!out.main_tex.contains("Chữ trong hình"));
    }

    #[test]
    fn a_label_you_keep_is_left_alone() {
        let (d, l, mut t) = with_labels();
        let mut own = stored("Epoch");
        own.origin = crate::translation::TranslationOrigin::Human;
        t.insert("s1.b2.l1".to_owned(), own);
        for labels in [LabelMode::Place, LabelMode::KeyOnly] {
            let options = OverlayOptions {
                labels,
                ..OverlayOptions::default()
            };
            let out = overlay(&d, &t, &l, &options);
            assert!(!out.placed.contains(&"s1.b2.l1".to_owned()));
            assert!(!out.main_tex.contains("Epoch"), "{}", out.main_tex);
        }
    }

    #[test]
    fn without_a_placed_caption_keyed_labels_stay() {
        let (d, l, mut t) = with_labels();
        t.remove("s1.b2");
        let out = overlay(&d, &t, &l, &OverlayOptions::default());
        assert_eq!(out.placed, ["s1.h", "s1.b1", "s1.b2.l1", "s1.b2.l2"]);
        assert!(!out.main_tex.contains("Chữ trong hình"));
    }

    #[test]
    fn a_label_whose_placeholders_break_is_not_placed() {
        let (d, l, mut t) = with_labels();
        t.insert("s1.b2.l1".to_owned(), stored("Mất ⟦M9⟧"));
        let out = overlay(&d, &t, &l, &OverlayOptions::default());
        assert!(!out.placed.contains(&"s1.b2.l1".to_owned()));
        assert!(!out.main_tex.contains("Mất"));
    }

    #[test]
    fn left_aligned_and_turned_labels_hang_from_their_start() {
        let place = LabelPlace {
            rotation: 90,
            align: DrawnAlign::Left,
            room: 50.0,
            height: None,
            min_size: 6.3,
            cover: false,
            in_line: false,
        };
        let r = region(1, 100.0, 200.0, 1);
        let tex = label_tex(&r, 792.0, &place, "Chữ", "\\pzlabel");
        assert_eq!(
            tex,
            "  \\put(200.00,580.00){\\rotatebox{90}{\\makebox(0,0)[l]{\\pzlabel{50.00}{10.00}{6.30}{Chữ}}}}%\n"
        );
    }

    #[test]
    fn a_label_on_several_lines_is_set_on_several() {
        let drawn = Drawn {
            rotation: 0,
            align: DrawnAlign::Center,
            before: 0.0,
            after: 0.0,
            in_form: false,
            in_line: false,
        };
        // 40 points wide: 5.7 characters a line at the smallest size of 7 points.
        let mut r = region(1, 100.0, 200.0, 2);
        r.x1 = 140.0;
        let text = "Chú ý đa đầu";
        let place = label_place(&r, &drawn, text);
        let tex = place.map(|p| label_tex(&r, 792.0, &p, text, "\\pzlabel"));
        assert_eq!(
            tex.as_deref(),
            Some(
                "  \\put(120.00,580.00){\\makebox(0,0){\\pzlabels{40.00}{10.00}{7.00}{28.50}{\\centering}{Chú ý đa đầu}}}%\n"
            )
        );
        // Neither on one line, nor with a word too long for the box.
        assert!(label_place(&with_lines(&r, 1), &drawn, text).is_none());
        assert!(label_place(&r, &drawn, "Embeddingsssss a").is_none());
    }

    fn with_lines(r: &Region, lines: u32) -> Region {
        Region { lines, ..r.clone() }
    }

    #[test]
    fn labels_go_before_the_text() {
        assert_eq!(with_label("•", "Một ý."), "\\llap{•\\hspace{0.5em}}Một ý.");
        assert_eq!(with_label("2.1", "Phương pháp"), "2.1\\quad Phương pháp");
        assert_eq!(with_label("IV", "Kết quả"), "IV\\quad Kết quả");
        assert_eq!(with_label("Figure 3:", "Biểu đồ."), "Hình 3: Biểu đồ.");
        assert_eq!(with_label("TABLE II", "Số liệu."), "Bảng II Số liệu.");
    }

    #[test]
    fn caption_labels_are_translated() {
        assert_eq!(vietnamese_label("Figure 2:"), "Hình 2:");
        assert_eq!(vietnamese_label("Fig. 3."), "Hình 3.");
        assert_eq!(vietnamese_label("TABLE IV"), "Bảng IV");
        assert_eq!(vietnamese_label("Algorithm 1"), "Thuật toán 1");
        assert_eq!(vietnamese_label("Listing 1"), "Listing 1");
    }

    #[test]
    fn a_table_cell_is_set_on_the_line_of_its_row() {
        let mut d = doc();
        d.sections[0].blocks.push(Block::Table {
            id: "s1.b9".to_owned(),
            markdown: "| Model |".to_owned(),
            caption: None,
            page: Some(1),
            labels: vec![label("s1.b9.l1", "Model"), label("s1.b9.l2", "Size")],
        });
        let cell = |after: f64| Drawn {
            align: DrawnAlign::Left,
            in_form: false,
            in_line: true,
            ..drawn(0, 0.0, after)
        };
        let mut l = layout();
        l.units
            .push(label_unit("s1.b9.l1", 100.0, 300.0, 30.0, cell(40.0)));
        l.units
            .push(label_unit("s1.b9.l2", 180.0, 300.0, 20.0, cell(0.0)));
        let t = BTreeMap::from([
            ("s1.b9.l1".to_owned(), stored("Mô hình")),
            ("s1.b9.l2".to_owned(), stored("Kích thước của mô hình")),
        ]);
        let options = |labels| OverlayOptions {
            labels,
            ..OverlayOptions::default()
        };
        // The setting for figures does not move a table's words into a key.
        for mode in [LabelMode::Place, LabelMode::KeyOnly] {
            let out = overlay(&d, &t, &l, &options(mode));
            assert_eq!(out.placed, ["s1.b9.l1"], "the long one keeps its words");
            assert!(
                out.layout_tex.contains(
                    "\\pzlabelbox{s1.b9.l1}{page=2, x=100.00, y=486.25, room=70.00, size=9.00, min=6.30, side=bl, inline}\n"
                ),
                "{}",
                out.layout_tex
            );
            assert!(!out.main_tex.contains(KEY_TITLE));
        }
        assert!(
            overlay(&d, &t, &l, &options(LabelMode::Keep))
                .placed
                .is_empty()
        );
    }

    #[test]
    fn the_table_of_contents_takes_the_translated_headings() {
        let entry = |unit: Option<&str>, text: &str, top: f64| ContentsEntry {
            region: region(1, 100.0, top, 1),
            text: text.to_owned(),
            unit: unit.map(str::to_owned),
            number: unit.map(|_| "2.1".to_owned()),
            start: 20.0,
            page: unit.map(|_| "7".to_owned()),
            dots: true,
            title: unit.is_none(),
        };
        let mut l = layout();
        l.contents = vec![
            entry(None, "Contents", 100.0),
            entry(Some("s1.h"), "Method", 120.0),
            entry(Some("s9.h"), "Not translated", 140.0),
        ];
        let t = BTreeMap::from([("s1.h".to_owned(), stored("Phương pháp"))]);
        let out = overlay(&doc(), &t, &l, &OverlayOptions::default());
        assert!(
            out.main_tex
                .contains("% EN: Contents\n\\begin{pztext}{toc.1}\nMục lục\n"),
            "{}",
            out.main_tex
        );
        assert!(
            out.main_tex.contains(
                "\\begin{pztext}{toc.2}\n\\makebox[20.00bp][l]{2.1}Phương pháp\\ \\dotfill\\ 7\n"
            ),
            "{}",
            out.main_tex
        );
        // The table of contents is not a unit to read back.
        assert!(out.written.iter().all(|w| !w.id.starts_with("toc.")));
        let tops: Vec<f64> = out.strip.iter().map(|r| r.top).collect();
        assert!(tops.contains(&120.0) && !tops.contains(&140.0));
        // Without a translated entry the title stays English too.
        let none = overlay(&doc(), &BTreeMap::new(), &l, &OverlayOptions::default());
        assert!(none.strip.is_empty() && !none.main_tex.contains("Mục lục"));
    }

    #[test]
    fn the_macros_know_every_command_the_files_use() {
        for name in [
            "\\NewDocumentCommand \\pzpagesize",
            "\\NewDocumentCommand \\pzbox",
            "\\NewDocumentCommand \\pzlabelbox",
            "\\NewDocumentCommand \\pzlead",
            "\\NewDocumentCommand \\pzcover",
            "\\NewDocumentCommand \\pzpatch",
            "\\NewDocumentCommand \\pzpages",
            "\\NewDocumentEnvironment { pztext }",
            "\\NewDocumentEnvironment { pzkey }",
        ] {
            assert!(OVERLAY_STY.contains(name), "{name}");
        }
        // The layout's baselines are where the macros set the first line.
        assert!(OVERLAY_STY.contains(&format!("\\def\\pz@ascent{{{ASCENT}}}")));
        assert!(!OVERLAY_STY.contains('\r'));
        // The pages are not included with pdfpages, whose full-page box would win every
        // SyncTeX click; the page image is built with SyncTeX off.
        assert!(!OVERLAY_STY.contains("\\includepdf"));
        assert!(OVERLAY_STY.contains("\\int_set:Nn \\synctex { 0 }"));
    }
}
