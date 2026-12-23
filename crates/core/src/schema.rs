//! Document schema: the central data contract (architecture.md, section 4).
//!
//! These structs are the single source of truth. `schema/document.schema.json`
//! is generated from them with `cargo run -p xtask -- gen-schema`; never edit it by hand.
//!
//! When changing anything here: bump [`SCHEMA_VERSION`], regenerate the JSON Schema,
//! update the sidecar's pydantic models, and add a migration if stored data is affected.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Current version of the Document schema.
pub const SCHEMA_VERSION: u32 = 4;

/// A parsed paper, normalized from any source (arXiv LaTeX or PDF).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Document {
    /// Version of this schema the document was written with.
    pub schema_version: u32,
    /// Content-addressed ID, e.g. `sha256:<hex>`.
    pub doc_id: String,
    pub source: Source,
    pub title: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub sections: Vec<Section>,
    /// Placeholder ID (e.g. `M1`, `C3`) to the original content it stands for.
    #[serde(default)]
    pub placeholders: BTreeMap<String, Placeholder>,
    #[serde(default)]
    pub references: Vec<Reference>,
}

/// Where the document content came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Source {
    pub kind: SourceKind,
    /// Source reference, e.g. an arXiv ID (`2401.01234v2`) or a file name.
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    ArxivLatex,
    PdfBasic,
    PdfFull,
    /// Full text as JATS XML from PubMed Central or Europe PMC; the reference is the
    /// PMCID (`PMC1234567`).
    Jats,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Section {
    /// Stable section ID, e.g. `s1`.
    pub id: String,
    pub heading: String,
    /// Heading level, 1 for top-level sections.
    pub level: u8,
    #[serde(default)]
    pub blocks: Vec<Block>,
}

impl Section {
    /// ID under which the heading's translation is stored: `<section_id>.h`
    /// (for example `s3.h`). It cannot clash with block IDs (`s3.b1`).
    pub fn heading_id(&self) -> String {
        heading_id(&self.id)
    }

    /// The heading text to translate, or `None` for an untitled section.
    pub fn translatable_heading(&self) -> Option<&str> {
        (!self.heading.trim().is_empty()).then_some(self.heading.as_str())
    }
}

/// The heading translation ID of the section `section_id`, see [`Section::heading_id`].
pub fn heading_id(section_id: &str) -> String {
    format!("{section_id}.h")
}

/// A unit of content. Block IDs are stable (`s{section}.b{block}`); translations,
/// edits and comments attach to them.
///
/// Only `paragraph` text, figure/table captions and figure labels are translated.
/// `equation` and `code` blocks are never sent to an LLM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Paragraph {
        id: String,
        /// Text with placeholders (`⟦M1⟧`) in place of math, citations, refs, URLs and inline code.
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
    },
    Equation {
        id: String,
        latex: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
    },
    Figure {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        /// Asset file name under `papers/<doc_id>/assets/`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asset: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
        /// Words drawn inside the figure, each translated on its own (schema version 3).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<FigureLabel>,
    },
    Table {
        id: String,
        markdown: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
        /// The cells that hold words, each translated on its own, like the labels of a
        /// figure (schema version 4). Only for a paper read from a PDF.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        labels: Vec<FigureLabel>,
    },
    Code {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lang: Option<String>,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
    },
}

impl Block {
    /// The block's stable ID.
    pub fn id(&self) -> &str {
        match self {
            Block::Paragraph { id, .. }
            | Block::Equation { id, .. }
            | Block::Figure { id, .. }
            | Block::Table { id, .. }
            | Block::Code { id, .. } => id,
        }
    }

    /// The text that may be sent for translation, if any.
    /// Returns `None` for `equation` and `code` blocks, which are never translated.
    pub fn translatable_text(&self) -> Option<&str> {
        match self {
            Block::Paragraph { text, .. } => Some(text),
            Block::Figure { caption, .. } | Block::Table { caption, .. } => caption.as_deref(),
            Block::Equation { .. } | Block::Code { .. } => None,
        }
    }

    /// The labels drawn inside a figure, or the cells of a table that hold words; empty for
    /// every other block.
    pub fn labels(&self) -> &[FigureLabel] {
        match self {
            Block::Figure { labels, .. } | Block::Table { labels, .. } => labels,
            _ => &[],
        }
    }
}

/// The ID of label `n` (counted from 1) of the figure or table `figure_id`: `<figure_id>.l<n>`
/// (for example `s2.b4.l1`). It cannot clash with block or heading IDs.
pub fn label_id(figure_id: &str, n: usize) -> String {
    format!("{figure_id}.l{n}")
}

/// A piece of text drawn inside a figure (an axis label, a legend entry, a box of a
/// diagram), a cell of a table or a line of an algorithm. It is a translation unit like a paragraph; only labels that are words
/// are kept, so math, numbers, units and code stay in the figure as they are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FigureLabel {
    /// Stable label ID, see [`label_id`].
    pub id: String,
    /// Text with placeholders, as in a paragraph.
    pub text: String,
    pub kind: LabelKind,
    /// Where the label sits; set for `vector` and `raster` labels.
    #[serde(rename = "box", default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<LabelBox>,
    /// Font size in points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Rotation in degrees, counter-clockwise (an axis label on the left is 90).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<LabelAlign>,
}

/// How a label is drawn, which decides how its translation is put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelKind {
    /// Text in the LaTeX source of a drawing (TikZ, pgfplots, `picture`…); the
    /// translation is written back into the source.
    Tikz,
    /// A text object of a vector figure (an included PDF, or a figure region of a PDF
    /// paper); the translation is set in the same box.
    Vector,
    /// Text read by OCR from a raster image.
    Raster,
}

/// A label's box, in points with the origin at the top left of the page. For a figure
/// region of a PDF paper the page is the paper's; for an included figure file it is the
/// figure's own page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LabelBox {
    /// Counted from 1.
    pub page: u32,
    pub x0: f64,
    pub top: f64,
    pub x1: f64,
    pub bottom: f64,
}

/// Where a label's text sits in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelAlign {
    Left,
    Center,
    Right,
}

/// Original content hidden behind a `⟦<KIND><n>⟧` placeholder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Placeholder {
    pub kind: PlaceholderKind,
    /// The original source text, e.g. `\cite{vaswani2017}`.
    pub value: String,
}

/// Placeholder kind. Each has a fixed ID prefix, see [`PlaceholderKind::prefix`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlaceholderKind {
    /// Inline math, prefix `M`.
    MathInline,
    /// Citation, prefix `C`.
    Citation,
    /// Cross-reference or label, prefix `R`.
    Ref,
    /// URL, prefix `U`.
    Url,
    /// Inline code, prefix `K`.
    CodeInline,
    /// Formatting, prefix `F`: a pair `⟦F1⟧…⟦/F1⟧` around translated text. The value
    /// is the style: `bold`, `italic` or `underline`.
    Format,
}

impl PlaceholderKind {
    /// Every kind, in prefix order.
    pub const ALL: [PlaceholderKind; 6] = [
        PlaceholderKind::Citation,
        PlaceholderKind::CodeInline,
        PlaceholderKind::Format,
        PlaceholderKind::MathInline,
        PlaceholderKind::Ref,
        PlaceholderKind::Url,
    ];

    /// The kind for an ID prefix, if it is one.
    pub fn from_prefix(prefix: char) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.prefix() == prefix)
    }

    /// Whether tokens of this kind come in pairs, `⟦F1⟧…⟦/F1⟧`.
    pub fn is_paired(self) -> bool {
        self == PlaceholderKind::Format
    }

    /// The ID prefix used in `⟦<prefix><n>⟧`.
    pub fn prefix(self) -> char {
        match self {
            PlaceholderKind::MathInline => 'M',
            PlaceholderKind::Citation => 'C',
            PlaceholderKind::Ref => 'R',
            PlaceholderKind::Url => 'U',
            PlaceholderKind::CodeInline => 'K',
            PlaceholderKind::Format => 'F',
        }
    }
}

/// A bibliography entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Reference {
    /// Citation key, e.g. `vaswani2017`.
    pub key: String,
    pub text: String,
}

/// The JSON Schema for [`Document`], as written to `schema/document.schema.json`.
pub fn document_json_schema() -> serde_json::Value {
    serde_json::Value::from(schemars::schema_for!(Document))
}
