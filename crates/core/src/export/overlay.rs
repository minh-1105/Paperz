//! A translated PDF in the paper's own layout, for papers read from a PDF (the rosettex PDF
//! route, architecture.md section 5.4): the `main.tex` of a project that places each page
//! of the original PDF, with the translated units' text taken off (`original.pdf`, made by
//! the sidecar's `strip_text`), and sets each translation into the boxes its original
//! took ([`Layout`]), shrinking the font until it fits.
//!
//! Only units with a translation whose placeholders restore are placed; the others keep
//! their original text on the page and are not stripped. Text is escaped as in the LaTeX
//! export. Citations are written as the paper printed them (`[3, 4]`): there is no
//! bibliography to resolve `\cite` against. A unit set over several regions (a paragraph
//! running into the next column or page) is split between them by the room each has, after
//! dropping its formatting marks, which could not be split.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::last_group;
use super::latex::{escape, placeholder_latex};
use crate::layout::{Layout, Region};
use crate::library::StoredTranslation;
use crate::placeholder;
use crate::schema::{Document, Placeholder, PlaceholderKind};

/// The stripped PDF, in the project.
pub const ORIGINAL_PDF: &str = "original.pdf";

/// The font may shrink to this share of the original size before the text overflows.
const MIN_SCALE: f64 = 0.45;

/// Options for [`overlay`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverlayOptions {
    /// Preamble lines that set up fonts (`fontspec` and the bundled font, for XeLaTeX).
    pub font_preamble: String,
    /// Units to leave as they are on the page, e.g. because their translation broke the
    /// compile.
    pub skip: BTreeSet<String>,
}

/// The generated project text.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    pub main_tex: String,
    /// The units set in Vietnamese, in document order.
    pub placed: Vec<String>,
    /// Where text must be taken off the original pages: the regions of `placed`.
    pub strip: Vec<Region>,
}

/// One region's share of a unit, ready to set.
struct Piece {
    region: Region,
    latex: String,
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
    let mut pages: BTreeMap<u32, Vec<Piece>> = BTreeMap::new();
    for id in unit_ids(doc) {
        if options.skip.contains(&id) {
            continue;
        }
        let (Some(unit), Some(stored)) = (layout.unit(&id), translations.get(&id)) else {
            continue;
        };
        let regions: Vec<&Region> = unit
            .regions
            .iter()
            .filter(|r| r.width() >= 2.0 && r.height() >= 2.0 && page_of(layout, r).is_some())
            .collect();
        if regions.is_empty() || stored.text.trim().is_empty() {
            continue;
        }
        let Some(mut chunks) = pieces(doc, &stored.text, &regions) else {
            continue;
        };
        if let (Some(label), Some(first)) = (&unit.label, chunks.first_mut()) {
            *first = with_label(label, first);
        }
        for (region, latex) in regions.iter().zip(chunks) {
            pages.entry(region.page).or_default().push(Piece {
                region: (*region).clone(),
                latex,
            });
            strip.push((*region).clone());
        }
        placed.push(id);
    }
    Overlay {
        main_tex: main_tex(layout, &pages, &options.font_preamble),
        placed,
        strip,
    }
}

/// Every translatable unit, in document order: each heading, then its blocks.
fn unit_ids(doc: &Document) -> Vec<String> {
    let mut ids = Vec::new();
    for section in &doc.sections {
        if section.translatable_heading().is_some() {
            ids.push(section.heading_id());
        }
        for block in &section.blocks {
            if block.translatable_text().is_some() {
                ids.push(block.id().to_owned());
            }
        }
    }
    ids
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
fn placeholder_overlay(p: &Placeholder, closing: bool) -> String {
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
    if !label.chars().any(char::is_alphanumeric) {
        return format!("\\llap{{{}\\hspace{{0.5em}}}}{text}", escape(label));
    }
    let translated = vietnamese_label(label);
    if translated != label || label.ends_with([':', '.', '|']) {
        return format!("{} {text}", escape(&translated));
    }
    format!("{}\\quad {text}", escape(label))
}

/// `Figure 2:` → `Hình 2:`, `Table IV.` → `Bảng IV.`; other labels stay.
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
    } else {
        return label.to_owned();
    };
    format!("{name}{rest}")
}

const PREAMBLE_HEAD: &str = "% PaperZ: the translation set into the pages of the original PDF.\n\
% Each \\pzfit box holds one unit where its original text was; the font shrinks until it fits.\n\
\\documentclass{article}\n\
\\usepackage{pdfpages}\n\
\\usepackage{amsmath,amssymb}\n\
\\usepackage{url}\n";

const PREAMBLE_TAIL: &str = "\\setlength{\\unitlength}{1bp}\n\
\\newsavebox\\pzbox\n\
\\newdimen\\pzsize\n\
\\newdimen\\pzmin\n\
\\newif\\ifpzshrink\n\
% \\pzfit{width}{height}{font size}{first-line indent}{text}, lengths in bp.\n\
\\newcommand\\pzfit[5]{%\n\
  \\pzsize=#3bp\\relax\n\
  \\pzmin=MINSCALE\\pzsize\n\
  \\loop\n\
    \\sbox\\pzbox{\\parbox[t]{#1bp}{\\fontsize{\\the\\pzsize}{\\the\\dimexpr 1.18\\pzsize\\relax}\\selectfont\n\
      \\sloppy\\emergencystretch=2em\\parindent=0pt\\hspace*{#4bp}#5\\par}}%\n\
    \\pzshrinkfalse\n\
    \\ifdim\\dimexpr\\ht\\pzbox+\\dp\\pzbox\\relax>\\dimexpr #2bp+0.25\\pzsize\\relax\n\
      \\ifdim\\pzsize>\\pzmin \\pzshrinktrue\\fi\n\
    \\fi\n\
  \\ifpzshrink \\pzsize=0.94\\pzsize \\repeat\n\
  \\usebox\\pzbox}\n\
\\newcommand\\pzpage{}\n";

fn main_tex(layout: &Layout, pages: &BTreeMap<u32, Vec<Piece>>, font_preamble: &str) -> String {
    let mut out = String::from(PREAMBLE_HEAD);
    out.push_str(font_preamble);
    out.push_str(&PREAMBLE_TAIL.replace("MINSCALE", &format!("{MIN_SCALE}")));
    out.push_str("\\begin{document}\n");
    for (index, page) in layout.pages.iter().enumerate() {
        let number = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let Some(pieces) = pages.get(&number) else {
            let _ = writeln!(
                out,
                "\\includepdf[pages={number},fitpaper]{{{ORIGINAL_PDF}}}"
            );
            continue;
        };
        // The text goes in a macro, not in the option list, so its commas and `=` are safe.
        out.push_str("\\renewcommand\\pzpage{%\n");
        for piece in pieces {
            let r = &piece.region;
            let text = if r.bold {
                format!("\\bfseries {}", piece.latex)
            } else {
                piece.latex.clone()
            };
            let _ = writeln!(
                out,
                "  \\put({:.2},{:.2}){{\\makebox(0,0)[tl]{{\\pzfit{{{:.2}}}{{{:.2}}}{{{:.2}}}{{{:.2}}}{{{}}}}}}}%",
                r.x0,
                page.height - r.top,
                r.width(),
                r.height(),
                r.size,
                r.indent,
                text.trim(),
            );
        }
        out.push_str("}\n");
        let _ = writeln!(
            out,
            "\\includepdf[pages={number},fitpaper,picturecommand=\\pzpage]{{{ORIGINAL_PDF}}}"
        );
    }
    out.push_str("\\end{document}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{PageSize, UnitLayout};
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
            lines,
            bold: false,
        }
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
            units: vec![
                UnitLayout {
                    id: "s1.h".to_owned(),
                    regions: vec![heading],
                    label: None,
                },
                UnitLayout {
                    id: "s1.b1".to_owned(),
                    regions: vec![region(1, 72.0, 100.0, 4), region(1, 320.0, 72.0, 4)],
                    label: None,
                },
                UnitLayout {
                    id: "s1.b2".to_owned(),
                    regions: vec![region(2, 72.0, 300.0, 1)],
                    label: Some("Figure 1:".to_owned()),
                },
                UnitLayout {
                    id: "s1.b3".to_owned(),
                    regions: vec![region(2, 72.0, 400.0, 2)],
                    label: None,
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
        let tex = &out.main_tex;
        assert!(tex.contains("\\put(72.00,712.00)"), "{tex}");
        assert!(tex.contains("\\bfseries Giới thiệu"), "{tex}");
        assert!(tex.contains("[3, 4]"), "{tex}");
        assert!(tex.contains("\\(\\alpha"), "{tex}");
        assert!(tex.contains("100\\%"), "{tex}");
        assert!(tex.contains("Hình 1: Một biểu đồ."), "{tex}");
        // The untranslated paragraph is neither stripped nor overlaid.
        assert!(!tex.contains("Not translated"));
        assert_eq!(tex.matches("\\includepdf").count(), 2);
        assert!(tex.contains("picturecommand=\\pzpage]{original.pdf}"));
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
        let lines: Vec<&str> = tex
            .lines()
            .filter(|l| l.contains("\\put(") && (l.contains("đoạn") || l.contains("chữ")))
            .collect();
        assert_eq!(lines.len(), 2, "{tex}");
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
        assert_eq!(out.main_tex.matches("\\put(").count(), 2);
        assert!(
            out.main_tex
                .contains("\\includepdf[pages=2,fitpaper]{original.pdf}")
        );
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
        assert_eq!(vietnamese_label("Algorithm 1"), "Algorithm 1");
    }
}
