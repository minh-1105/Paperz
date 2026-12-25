//! The paper library: the app data directory ([`Library`]) and reads and writes
//! of library rows: papers, blocks, translations, revisions and LLM usage
//! (architecture.md, section 9).
//!
//! A section heading is translated like a block: it has a row in `blocks` with
//! type `heading` and ID [`Section::heading_id`] (`s3.h`), stored before the
//! section's blocks.
//!
//! Translations written here are machine translations. A translation with
//! `origin = human` is never replaced unless the caller passes the user's
//! explicit confirmation.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};

use crate::assets::{self, AssetFile};
use crate::carry_over::{self, CarryOver, Revision};
use crate::checks::{self, CheckIssue};
use crate::export::{self, ExportLanguage, ExportOptions, MarkdownExport};
use crate::labels::{self, LabelPlacement};
use crate::layout::Layout;
use crate::paths::{InvalidDocId, LibraryPaths};
use crate::placeholder;
use crate::schema::{Block, Document, Placeholder, Section, SourceKind};
use crate::store::{Store, StoreError};
use crate::translation::{TranslationMode, TranslationOrigin, TranslationStatus};

/// Errors from library reads and writes.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("invalid value {value:?} in column {column}")]
    InvalidValue { column: &'static str, value: String },
    #[error(transparent)]
    InvalidDocId(#[from] InvalidDocId),
    #[error("paper {0:?} is not in the library")]
    PaperNotFound(String),
    #[error("section {section_id:?} is not in paper {doc_id:?}")]
    SectionNotFound { doc_id: String, section_id: String },
    #[error("block {block_id:?} is not in paper {doc_id:?}")]
    BlockNotFound { doc_id: String, block_id: String },
    #[error("block {block_id:?} of paper {doc_id:?} has no text to translate")]
    NotTranslatable { doc_id: String, block_id: String },
    #[error("set-aside translation {id} is not in paper {doc_id:?}")]
    SetAsideNotFound { doc_id: String, id: i64 },
    #[error("figure file {asset:?} is not in paper {doc_id:?}")]
    AssetNotFound { doc_id: String, asset: String },
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: invalid document JSON: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// Where a paper's files are on their way out, in the data directory.
const REMOVING_DIR: &str = "removing-paper";

/// Deletes the folder `dir` if there is one.
fn clear(dir: &Path) -> Result<(), LibraryError> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io_error(dir)(e)),
        _ => Ok(()),
    }
}

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> LibraryError + '_ {
    move |source| LibraryError::Io {
        path: path.to_owned(),
        source,
    }
}

/// The app data directory: the database plus one directory per paper.
///
/// The app and `mcp-server` open the same directory; SQLite WAL mode keeps them consistent.
#[derive(Debug, Clone)]
pub struct Library {
    paths: LibraryPaths,
    store: Store,
}

impl Library {
    /// Opens the library at `root`, creating the directory and database if needed.
    pub async fn open(root: impl Into<PathBuf>) -> Result<Self, LibraryError> {
        let paths = LibraryPaths::new(root);
        let papers = paths.papers();
        std::fs::create_dir_all(&papers).map_err(io_error(&papers))?;
        let store = Store::open(&paths.database()).await?;
        Ok(Self { paths, store })
    }

    pub fn paths(&self) -> &LibraryPaths {
        &self.paths
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Writes `document.json` and the paper and block rows. Re-importing a paper
    /// replaces its Document; its translations follow their text to its new block
    /// ID, or are set aside if that text is gone (see [`crate::carry_over`]).
    pub async fn save_document(&self, doc: &Document) -> Result<CarryOver, LibraryError> {
        let path = self.paths.document(&doc.doc_id)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io_error(dir))?;
        }
        let json = serde_json::to_vec_pretty(doc).map_err(|source| LibraryError::Json {
            path: path.clone(),
            source,
        })?;
        // Write then rename, so readers never see a half-written file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(io_error(&tmp))?;
        // Take the write lock first: no other import or translation may come between
        // reading the old Document and replacing it.
        let mut tx = self.store.pool().begin_with("BEGIN IMMEDIATE").await?;
        let old_placeholders = match self.load_document(&doc.doc_id).await {
            Ok(old) => old.placeholders,
            // Without the old table, assume the numbers still mean the same.
            Err(LibraryError::PaperNotFound(_)) => doc.placeholders.clone(),
            Err(LibraryError::Json { path, source }) => {
                tracing::warn!(path = %path.display(), %source, "replacing unreadable document");
                doc.placeholders.clone()
            }
            Err(e) => return Err(e),
        };
        let carried = write_rows(&mut tx, doc, &old_placeholders).await?;
        // The rows and the file must change together: the next import reads both.
        std::fs::rename(&tmp, &path).map_err(io_error(&path))?;
        tx.commit().await?;
        if carried != CarryOver::default() {
            tracing::info!(
                doc_id = %doc.doc_id,
                moved = carried.moved,
                outdated = carried.outdated,
                "translations carried over"
            );
        }
        Ok(carried)
    }

    /// Reads a paper's Document.
    pub async fn load_document(&self, doc_id: &str) -> Result<Document, LibraryError> {
        let path = self.paths.document(doc_id)?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(LibraryError::PaperNotFound(doc_id.to_owned()));
            }
            Err(e) => return Err(io_error(&path)(e)),
        };
        serde_json::from_slice(&bytes).map_err(|source| LibraryError::Json { path, source })
    }

    /// Gives a paper another title, until it is imported again. An empty one changes nothing.
    pub async fn rename_paper(&self, doc_id: &str, title: &str) -> Result<(), LibraryError> {
        let mut doc = self.load_document(doc_id).await?;
        let title = title.trim();
        if !title.is_empty() && title != doc.title {
            doc.title = title.to_owned();
            self.save_document(&doc).await?;
        }
        Ok(())
    }

    /// Deletes a paper: its files, translations with their history, and set-aside
    /// translations. Glossary terms, usage records, caches and LaTeX projects stay.
    pub async fn remove_paper(&self, doc_id: &str) -> Result<(), LibraryError> {
        let dir = self.paths.paper_dir(doc_id)?;
        let mut tx = self.store.pool().begin_with("BEGIN IMMEDIATE").await?;
        let deleted = sqlx::query("DELETE FROM papers WHERE doc_id = ?1")
            .bind(doc_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if deleted == 0 {
            return Err(LibraryError::PaperNotFound(doc_id.to_owned()));
        }
        // Moved aside first: a rename is all or nothing, so a file still in use fails here
        // and the paper stays whole.
        let gone = self.paths.root().join(REMOVING_DIR);
        let moved = dir.is_dir();
        if moved {
            clear(&gone)?;
            std::fs::rename(&dir, &gone).map_err(io_error(&dir))?;
        }
        if let Err(e) = tx.commit().await {
            if moved && let Err(back) = std::fs::rename(&gone, &dir) {
                tracing::error!(error = %back, "could not put a paper's files back");
            }
            return Err(e.into());
        }
        if let Err(error) = clear(&gone) {
            // Tried again when the next paper is deleted.
            tracing::warn!(%error, "could not delete a removed paper's files");
        }
        Ok(())
    }

    /// A paper's metadata and table of contents with per-section progress.
    pub async fn paper_overview(&self, doc_id: &str) -> Result<PaperOverview, LibraryError> {
        let doc = self.load_document(doc_id).await?;
        let translations = translations_for_doc(&self.store, doc_id).await?;
        let sections = doc
            .sections
            .iter()
            .map(|section| {
                let ids = translatable_ids(section);
                let stored: Vec<&StoredTranslation> =
                    ids.iter().filter_map(|id| translations.get(id)).collect();
                SectionSummary {
                    id: section.id.clone(),
                    heading: section.heading.clone(),
                    heading_translation: translations
                        .get(&section.heading_id())
                        .map(|t| t.text.clone()),
                    level: section.level,
                    translatable_blocks: ids.len(),
                    translated_blocks: stored.len(),
                    needs_review: stored
                        .iter()
                        .filter(|t| t.status == TranslationStatus::NeedsReview)
                        .count(),
                }
            })
            .collect();
        Ok(PaperOverview {
            doc_id: doc.doc_id,
            title: doc.title,
            authors: doc.authors,
            source: doc.source,
            sections,
            references: doc.references.len(),
        })
    }

    /// The paper as Markdown with its current translations (see [`crate::export`]).
    pub async fn export_markdown(
        &self,
        doc_id: &str,
        options: &ExportOptions,
    ) -> Result<MarkdownExport, LibraryError> {
        let doc = self.load_document(doc_id).await?;
        let translations = translations_for_doc(&self.store, doc_id).await?;
        Ok(export::markdown(&doc, &translations, options))
    }

    /// Writes the Markdown export next to the paper's `assets/`, as
    /// `paper.<language>.md`.
    ///
    /// A file of that name with other content may hold the user's edits, so it is
    /// kept and the export is written as `paper.<language>-2.md`, `-3`…
    pub async fn export_markdown_file(
        &self,
        doc_id: &str,
        language: ExportLanguage,
    ) -> Result<ExportedFile, LibraryError> {
        let options = ExportOptions {
            language,
            asset_prefix: "assets/".to_owned(),
            ..ExportOptions::default()
        };
        let export = self.export_markdown(doc_id, &options).await?;
        let dir = self.paths.paper_dir(doc_id)?;
        let mut number = 1u32;
        loop {
            let suffix = if number == 1 {
                String::new()
            } else {
                format!("-{number}")
            };
            let path = dir.join(format!("paper.{}{suffix}.md", language.as_str()));
            match write_new(&path, export.markdown.as_bytes()) {
                Ok(true) => {
                    return Ok(ExportedFile {
                        path,
                        untranslated: export.untranslated,
                    });
                }
                Ok(false) => number += 1,
                Err(e) => return Err(io_error(&path)(e)),
            }
        }
    }

    /// A figure's file and how to show it. `asset` is the path in the figure block.
    pub fn asset(&self, doc_id: &str, asset: &str) -> Result<AssetFile, LibraryError> {
        assets::locate(&self.paths.assets_dir(doc_id)?, asset).ok_or_else(|| {
            LibraryError::AssetNotFound {
                doc_id: doc_id.to_owned(),
                asset: asset.to_owned(),
            }
        })
    }

    /// The PDF a paper was imported from (`source/source.pdf`), to read before any of it is
    /// translated; `None` for a paper from LaTeX source, which has none.
    pub fn source_pdf(&self, doc_id: &str) -> Result<Option<PathBuf>, LibraryError> {
        let file = self.paths.source_dir(doc_id)?.join("source.pdf");
        Ok(file.is_file().then_some(file))
    }

    /// One section: every block with its current translation, if any.
    pub async fn section_view(
        &self,
        doc_id: &str,
        section_id: &str,
    ) -> Result<SectionView, LibraryError> {
        let mut doc = self.load_document(doc_id).await?;
        let section = std::mem::take(&mut doc.sections)
            .into_iter()
            .find(|s| s.id == section_id)
            .ok_or_else(|| LibraryError::SectionNotFound {
                doc_id: doc_id.to_owned(),
                section_id: section_id.to_owned(),
            })?;
        let mut translations = translations_for_doc(&self.store, doc_id).await?;
        // Only labels need to know where they sit; without it they read as kept.
        let layout = if section.blocks.iter().any(|b| !b.labels().is_empty()) {
            Layout::load(&self.paths.layout(doc_id)?).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "layout not read for the figure labels");
                None
            })
        } else {
            None
        };
        let key_captions = labels::key_captions(std::slice::from_ref(&section));
        // The checks are hints: without the glossary they still run, minus the term check.
        let terms = crate::glossary::storage::approved_terms(&self.store)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "glossary not read for the checks");
                Vec::new()
            });
        let heading_translation = translations.remove(&section.heading_id());
        let heading_checks = heading_translation
            .as_ref()
            .map(|t| checks::check(&section.heading, &t.text, true, &terms))
            .unwrap_or_default();
        let blocks = section
            .blocks
            .into_iter()
            .map(|block| {
                let translation = translations.remove(block.id());
                let checks = match (block.translatable_text(), &translation) {
                    (Some(source), Some(t)) => checks::check(source, &t.text, false, &terms),
                    _ => Vec::new(),
                };
                // Labels are short, like headings, so they are checked as headings are.
                let labels = block
                    .labels()
                    .iter()
                    .map(|label| {
                        let translation = translations.remove(&label.id);
                        let placement = translation.as_ref().map(|t| {
                            let has_key = key_captions.contains_key(block.id());
                            labels::placement(label, t, layout.as_ref(), has_key)
                        });
                        let checks = translation
                            .as_ref()
                            // Words kept on purpose are no untranslated text.
                            .filter(|t| !labels::is_kept(&label.text, t))
                            .map(|t| checks::check(&label.text, &t.text, true, &terms))
                            .unwrap_or_default();
                        LabelView {
                            id: label.id.clone(),
                            translation,
                            placement,
                            checks,
                        }
                    })
                    .collect();
                BlockView {
                    translation,
                    checks,
                    labels,
                    block,
                }
            })
            .collect::<Vec<BlockView>>();
        let numbers = crate::export::citation_numbers(&doc);
        let used = used_placeholders(&section.heading, heading_translation.as_ref(), &blocks);
        let placeholders: BTreeMap<String, crate::schema::Placeholder> = doc
            .placeholders
            .iter()
            .filter(|(id, _)| used.contains(*id))
            .map(|(id, p)| (id.clone(), p.clone()))
            .collect();
        let placeholder_text = placeholders
            .iter()
            .filter_map(|(id, p)| {
                crate::export::placeholder_text(p, &numbers).map(|text| (id.clone(), text))
            })
            .collect();
        Ok(SectionView {
            doc_id: doc_id.to_owned(),
            section_id: section.id,
            heading: section.heading,
            heading_translation,
            heading_checks,
            level: section.level,
            blocks,
            placeholders,
            placeholder_text,
        })
    }
}

/// Creates `path` with `content`. Returns `false`, changing nothing, if the file
/// exists with other content.
fn write_new(path: &Path, content: &[u8]) -> std::io::Result<bool> {
    match std::fs::File::create_new(path) {
        Ok(mut file) => std::io::Write::write_all(&mut file, content).map(|()| true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Ok(std::fs::read(path)? == content)
        }
        Err(e) => Err(e),
    }
}

/// IDs of the placeholders in a section's texts and translations.
fn used_placeholders(
    heading: &str,
    heading_translation: Option<&StoredTranslation>,
    blocks: &[BlockView],
) -> BTreeSet<String> {
    let sources = blocks.iter().flat_map(|b| {
        let table = match &b.block {
            Block::Table { markdown, .. } => Some(markdown.as_str()),
            _ => None,
        };
        [b.block.translatable_text(), table]
            .into_iter()
            .chain(b.block.labels().iter().map(|l| Some(l.text.as_str())))
    });
    let translations = blocks
        .iter()
        .flat_map(|b| {
            std::iter::once(b.translation.as_ref())
                .chain(b.labels.iter().map(|l| l.translation.as_ref()))
        })
        .chain([heading_translation])
        .map(|t| t.map(|t| t.text.as_str()));
    sources
        .chain(translations)
        .flatten()
        .chain([heading])
        .flat_map(placeholder::tokens)
        .map(|id| id.to_string())
        .collect()
}

/// A file written by [`Library::export_markdown_file`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportedFile {
    pub path: PathBuf,
    /// See [`MarkdownExport::untranslated`].
    pub untranslated: Vec<String>,
}

/// Metadata and table of contents of a paper.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PaperOverview {
    pub doc_id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub source: crate::schema::Source,
    pub sections: Vec<SectionSummary>,
    /// Number of bibliography entries.
    pub references: usize,
}

/// One entry of a paper's table of contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SectionSummary {
    pub id: String,
    pub heading: String,
    /// The current translation of the heading, if any.
    pub heading_translation: Option<String>,
    pub level: u8,
    /// Translatable units: the heading (unless untitled) and blocks with text.
    pub translatable_blocks: usize,
    pub translated_blocks: usize,
    pub needs_review: usize,
}

/// A section with its translations.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SectionView {
    pub doc_id: String,
    pub section_id: String,
    pub heading: String,
    pub heading_translation: Option<StoredTranslation>,
    /// What [`checks::check`] found in the heading's translation.
    pub heading_checks: Vec<CheckIssue>,
    pub level: u8,
    pub blocks: Vec<BlockView>,
    /// The placeholders used in this section, to restore `⟦…⟧` tokens.
    pub placeholders: BTreeMap<String, crate::schema::Placeholder>,
    /// How each placeholder except inline math reads as plain text, for display: citations
    /// numbered by the reference list (`[1, 3]`), as in the Markdown export.
    pub placeholder_text: BTreeMap<String, String>,
}

/// A block and its current translation.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct BlockView {
    pub block: Block,
    pub translation: Option<StoredTranslation>,
    /// What [`checks::check`] found in the translation; empty without one.
    pub checks: Vec<CheckIssue>,
    /// The translations of a figure's labels, in the order of `block.labels`; left out for
    /// other blocks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<LabelView>,
}

/// A figure label's current translation; its text is in the block's `labels`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct LabelView {
    pub id: String,
    pub translation: Option<StoredTranslation>,
    /// Where the translation goes in a translated PDF; `None` without one.
    pub placement: Option<LabelPlacement>,
    /// What [`checks::check`] found in the translation; empty without one.
    pub checks: Vec<CheckIssue>,
}

/// IDs of a section's translatable units, in order: the heading, then blocks.
fn translatable_ids(section: &Section) -> Vec<String> {
    section
        .translatable_heading()
        .map(|_| section.heading_id())
        .into_iter()
        .chain(
            section
                .blocks
                .iter()
                .filter(|b| b.translatable_text().is_some())
                .map(|b| b.id().to_owned()),
        )
        .collect()
}

fn source_kind(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::ArxivLatex => "arxiv_latex",
        SourceKind::PdfBasic => "pdf_basic",
        SourceKind::PdfFull => "pdf_full",
        SourceKind::Jats => "jats",
    }
}

fn block_type(block: &Block) -> &'static str {
    match block {
        Block::Paragraph { .. } => "paragraph",
        Block::Equation { .. } => "equation",
        Block::Figure { .. } => "figure",
        Block::Table { .. } => "table",
        Block::Code { .. } => "code",
    }
}

fn to_i64(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Inserts or updates the paper and its block rows, and carries its translations
/// over. Block rows that are no longer in the Document are removed.
async fn write_rows(
    tx: &mut SqliteConnection,
    doc: &Document,
    old_placeholders: &BTreeMap<String, Placeholder>,
) -> Result<CarryOver, LibraryError> {
    let authors = serde_json::to_string(&doc.authors).unwrap_or_else(|_| "[]".to_owned());
    sqlx::query(
        "INSERT INTO papers (doc_id, title, authors_json, source_kind, source_ref, schema_version)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (doc_id) DO UPDATE SET
             title = excluded.title,
             authors_json = excluded.authors_json,
             source_kind = excluded.source_kind,
             source_ref = excluded.source_ref,
             schema_version = excluded.schema_version,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(&doc.doc_id)
    .bind(&doc.title)
    .bind(authors)
    .bind(source_kind(doc.source.kind))
    .bind(&doc.source.reference)
    .bind(i64::from(doc.schema_version))
    .execute(&mut *tx)
    .await?;

    let carried = carry_over::prepare(tx, doc, old_placeholders).await?;
    // Rows that are not rewritten below keep -1.
    sqlx::query("UPDATE blocks SET position = -1 WHERE doc_id = ?")
        .bind(&doc.doc_id)
        .execute(&mut *tx)
        .await?;
    let mut position: i64 = 0;
    for section in &doc.sections {
        let heading = section
            .translatable_heading()
            .map(|text| (section.heading_id(), "heading", Some(text)));
        // A figure's labels follow it, as units of their own.
        let blocks = section.blocks.iter().flat_map(|b| {
            let labels = b
                .labels()
                .iter()
                .map(|l| (l.id.clone(), "figure_label", Some(l.text.as_str())));
            std::iter::once((b.id().to_owned(), block_type(b), b.translatable_text())).chain(labels)
        });
        // Collected first: a lazy iterator held across the awaits below makes the future
        // lose `Send` for callers (higher-ranked closure lifetimes).
        let units: Vec<_> = heading.into_iter().chain(blocks).collect();
        for (block_id, kind, text) in units {
            sqlx::query(
                "INSERT INTO blocks (doc_id, block_id, section_id, position, block_type, source_text)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (doc_id, block_id) DO UPDATE SET
                     section_id = excluded.section_id,
                     position = excluded.position,
                     block_type = excluded.block_type,
                     source_text = excluded.source_text",
            )
            .bind(&doc.doc_id)
            .bind(&block_id)
            .bind(&section.id)
            .bind(position)
            .bind(kind)
            .bind(text)
            .execute(&mut *tx)
            .await?;
            position += 1;
        }
    }
    carry_over::finish(tx, &doc.doc_id).await?;
    // Deleting a block deletes its history, so one that still has any is kept.
    sqlx::query(
        "DELETE FROM blocks WHERE doc_id = ?1 AND position = -1 AND block_id NOT IN
             (SELECT block_id FROM translations WHERE doc_id = ?1
              UNION SELECT block_id FROM revisions WHERE doc_id = ?1)",
    )
    .bind(&doc.doc_id)
    .execute(&mut *tx)
    .await?;
    Ok(carried)
}

/// A translation set aside by a re-import, because its source text is gone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutdatedTranslation {
    pub id: i64,
    /// The block it was attached to; the ID may hold another text now.
    pub block_id: String,
    pub source_text: String,
    pub translation: StoredTranslation,
    /// What the `⟦…⟧` tokens in these texts stand for.
    pub placeholders: BTreeMap<String, Placeholder>,
    /// Earlier versions, oldest first.
    pub revisions: Vec<Revision>,
}

/// The translations of a paper that re-imports set aside, oldest first.
pub async fn outdated_translations(
    store: &Store,
    doc_id: &str,
) -> Result<Vec<OutdatedTranslation>, LibraryError> {
    let rows = sqlx::query(
        "SELECT id, block_id, source_text, placeholders_json, revisions_json,
                text, origin, model, prompt_version, mode, status
         FROM outdated_translations WHERE doc_id = ? ORDER BY id",
    )
    .bind(doc_id)
    .fetch_all(store.pool())
    .await?;
    rows.iter()
        .map(|row| {
            Ok(OutdatedTranslation {
                id: row.try_get("id")?,
                block_id: row.try_get("block_id")?,
                source_text: row.try_get("source_text")?,
                placeholders: json_column(row, "placeholders_json")?,
                revisions: json_column(row, "revisions_json")?,
                translation: stored_translation((
                    row.try_get("text")?,
                    row.try_get("origin")?,
                    row.try_get("model")?,
                    row.try_get("prompt_version")?,
                    row.try_get("mode")?,
                    row.try_get("status")?,
                ))?,
            })
        })
        .collect()
}

pub(crate) fn json_column<T: serde::de::DeserializeOwned>(
    row: &SqliteRow,
    column: &'static str,
) -> Result<T, LibraryError> {
    let value: String = row.try_get(column)?;
    serde_json::from_str(&value).map_err(|_| LibraryError::InvalidValue { column, value })
}

/// The current translation of a block, as stored.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct StoredTranslation {
    pub text: String,
    pub origin: TranslationOrigin,
    pub model: Option<String>,
    pub prompt_version: Option<String>,
    pub mode: Option<TranslationMode>,
    pub status: TranslationStatus,
}

pub(crate) type TranslationRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// The current translation of a block, if it has one.
pub async fn get_translation(
    store: &Store,
    doc_id: &str,
    block_id: &str,
) -> Result<Option<StoredTranslation>, LibraryError> {
    let row: Option<TranslationRow> = sqlx::query_as(
        "SELECT text, origin, model, prompt_version, mode, status
         FROM translations WHERE doc_id = ? AND block_id = ?",
    )
    .bind(doc_id)
    .bind(block_id)
    .fetch_optional(store.pool())
    .await?;
    row.map(stored_translation).transpose()
}

pub(crate) fn stored_translation(row: TranslationRow) -> Result<StoredTranslation, LibraryError> {
    let (text, origin, model, prompt_version, mode, status) = row;
    let invalid = |column: &'static str, value: &str| LibraryError::InvalidValue {
        column,
        value: value.to_owned(),
    };
    Ok(StoredTranslation {
        origin: TranslationOrigin::from_db(&origin).ok_or_else(|| invalid("origin", &origin))?,
        status: TranslationStatus::from_db(&status).ok_or_else(|| invalid("status", &status))?,
        mode: match mode {
            Some(m) => Some(TranslationMode::from_db(&m).ok_or_else(|| invalid("mode", &m))?),
            None => None,
        },
        text,
        model,
        prompt_version,
    })
}

/// A machine translation to store.
#[derive(Debug, Clone, Copy)]
pub struct MachineTranslation<'a> {
    pub doc_id: &'a str,
    pub block_id: &'a str,
    pub text: &'a str,
    pub model: &'a str,
    pub prompt_version: &'a str,
    pub mode: TranslationMode,
    pub status: TranslationStatus,
}

/// What [`save_machine_translation`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    /// The block has a human translation and no confirmation was given; nothing changed.
    KeptHuman,
}

/// Stores a machine translation as the block's current one and records a revision.
///
/// If the current translation is `origin = human`, it is replaced only when
/// `user_confirmed_overwrite` is true (the user approved it in the UI).
/// No revision is added when the text is unchanged.
pub async fn save_machine_translation(
    store: &Store,
    t: &MachineTranslation<'_>,
    user_confirmed_overwrite: bool,
) -> Result<SaveOutcome, LibraryError> {
    let mut tx = store.pool().begin().await?;
    let current: Option<(String, String)> =
        sqlx::query_as("SELECT text, origin FROM translations WHERE doc_id = ? AND block_id = ?")
            .bind(t.doc_id)
            .bind(t.block_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((_, origin)) = &current {
        if origin == TranslationOrigin::Human.as_str() && !user_confirmed_overwrite {
            return Ok(SaveOutcome::KeptHuman);
        }
    }

    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin, model, prompt_version, mode, status)
         VALUES (?, ?, ?, 'machine', ?, ?, ?, ?)
         ON CONFLICT (doc_id, block_id) DO UPDATE SET
             text = excluded.text,
             origin = excluded.origin,
             model = excluded.model,
             prompt_version = excluded.prompt_version,
             mode = excluded.mode,
             status = excluded.status,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
    )
    .bind(t.doc_id)
    .bind(t.block_id)
    .bind(t.text)
    .bind(t.model)
    .bind(t.prompt_version)
    .bind(t.mode.as_str())
    .bind(t.status.as_str())
    .execute(&mut *tx)
    .await?;

    let unchanged = current.as_ref().is_some_and(|(text, origin)| {
        text == t.text && origin == TranslationOrigin::Machine.as_str()
    });
    if !unchanged {
        sqlx::query(
            "INSERT INTO revisions (doc_id, block_id, text, origin) VALUES (?, ?, ?, 'machine')",
        )
        .bind(t.doc_id)
        .bind(t.block_id)
        .bind(t.text)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(SaveOutcome::Saved)
}

/// One LLM request's token usage.
#[derive(Debug, Clone, Copy)]
pub struct UsageRecord<'a> {
    pub provider: &'a str,
    pub model: &'a str,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
    pub doc_id: Option<&'a str>,
}

/// Appends a row to `llm_usage`.
pub async fn record_usage(store: &Store, usage: &UsageRecord<'_>) -> Result<(), LibraryError> {
    sqlx::query(
        "INSERT INTO llm_usage (provider, model, input_tokens, output_tokens, cost_usd, doc_id)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(usage.provider)
    .bind(usage.model)
    .bind(to_i64(usage.input_tokens))
    .bind(to_i64(usage.output_tokens))
    .bind(usage.cost_usd)
    .bind(usage.doc_id)
    .execute(store.pool())
    .await?;
    Ok(())
}

/// One paper in the library, with translation progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PaperSummary {
    pub doc_id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub source_kind: String,
    pub source_ref: String,
    pub created_at: String,
    pub updated_at: String,
    /// Blocks with text to translate.
    pub translatable_blocks: i64,
    /// Blocks with a current translation.
    pub translated_blocks: i64,
    /// Translations marked `needs_review`.
    pub needs_review: i64,
}

type PaperRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
);

/// Every paper, most recently updated first.
pub async fn list_papers(store: &Store) -> Result<Vec<PaperSummary>, LibraryError> {
    let rows: Vec<PaperRow> = sqlx::query_as(
        "SELECT p.doc_id, p.title, p.authors_json, p.source_kind, p.source_ref,
                p.created_at, p.updated_at,
                (SELECT COUNT(*) FROM blocks b
                  WHERE b.doc_id = p.doc_id AND b.source_text IS NOT NULL),
                (SELECT COUNT(*) FROM translations t WHERE t.doc_id = p.doc_id),
                (SELECT COUNT(*) FROM translations t
                  WHERE t.doc_id = p.doc_id AND t.status = 'needs_review')
         FROM papers p
         ORDER BY p.updated_at DESC, p.doc_id",
    )
    .fetch_all(store.pool())
    .await?;
    rows.into_iter()
        .map(|row| {
            let (doc_id, title, authors_json, source_kind, source_ref, created, updated, a, b, c) =
                row;
            let authors =
                serde_json::from_str(&authors_json).map_err(|_| LibraryError::InvalidValue {
                    column: "authors_json",
                    value: authors_json.clone(),
                })?;
            Ok(PaperSummary {
                doc_id,
                title,
                authors,
                source_kind,
                source_ref,
                created_at: created,
                updated_at: updated,
                translatable_blocks: a,
                translated_blocks: b,
                needs_review: c,
            })
        })
        .collect()
}

type DocTranslationRow = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// The current translation of every translated block of a paper, by block ID.
pub async fn translations_for_doc(
    store: &Store,
    doc_id: &str,
) -> Result<BTreeMap<String, StoredTranslation>, LibraryError> {
    let rows: Vec<DocTranslationRow> = sqlx::query_as(
        "SELECT block_id, text, origin, model, prompt_version, mode, status
         FROM translations WHERE doc_id = ?",
    )
    .bind(doc_id)
    .fetch_all(store.pool())
    .await?;
    rows.into_iter()
        .map(
            |(block_id, text, origin, model, prompt_version, mode, status)| {
                Ok((
                    block_id,
                    stored_translation((text, origin, model, prompt_version, mode, status))?,
                ))
            },
        )
        .collect()
}
