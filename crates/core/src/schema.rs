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
pub const SCHEMA_VERSION: u32 = 2;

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
/// Only `paragraph` text and figure/table captions are translated.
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
    },
    Table {
        id: String,
        markdown: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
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
