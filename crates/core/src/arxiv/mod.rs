//! Import from arXiv (architecture.md, section 5.1).
//!
//! [`import`]: arXiv ID or URL → metadata (Atom API) → source download → safe
//! unpack into `papers/<dir>/source/` → [`crate::latex`] → saved [`Document`].
//! Papers without LaTeX need the PDF parser, which `paperz-pipeline` connects:
//! it calls [`download`] and then [`import_latex`] or its own PDF import.
//!
//! This module is one of the few allowed to use the network (agents.md, rule 5).
//! Tests use recorded responses through [`Fetch`], never the network.

mod atom;
mod client;
mod extract;
mod id;

use std::borrow::Cow;
use std::future::Future;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub use atom::{ArxivMetadata, parse_feed};
pub use client::{
    ArxivClient, DEFAULT_MIN_INTERVAL, Fetch, FetchResponse, HttpFetch, MAX_DOWNLOAD_BYTES, urls,
};
pub use extract::{UnpackLimits, Unpacked, find_main_tex, unpack};
pub use id::{ArxivId, InvalidArxivId};

use crate::assets;
use crate::cache::{self, CachedParse, ParseKey, hash_fields};
use crate::carry_over::CarryOver;
use crate::latex::{self, DirSource, LatexError, LatexMeta, LatexWarning};
use crate::library::{Library, LibraryError};
use crate::schema::{Document, SCHEMA_VERSION};
use crate::store::Store;

/// Errors importing from arXiv.
#[derive(Debug, thiserror::Error)]
pub enum ArxivError {
    #[error(transparent)]
    InvalidId(#[from] InvalidArxivId),
    #[error("arXiv has no paper with this ID")]
    NotFound,
    #[error("arXiv is rate limiting requests; try again later")]
    RateLimited,
    #[error("arXiv returned HTTP {status}")]
    Http { status: u16 },
    #[error("network error: {0}")]
    Network(String),
    #[error("arXiv API error: {0}")]
    Api(String),
    #[error("unexpected arXiv API response: {0}")]
    Feed(String),
    #[error("the source download is too large")]
    TooLarge,
    #[error("the source archive is corrupt: {0}")]
    Corrupt(String),
    #[error("the source archive has an unsafe path {0:?}")]
    UnsafePath(String),
    #[error("the source download is not a tar, gzip or PDF file")]
    UnknownFormat,
    #[error("arXiv has no LaTeX source for {id}, only a PDF")]
    PdfOnly { id: String },
    #[error("no main .tex file (with \\documentclass and \\begin{{document}}) in the source")]
    NoMainTex,
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Latex(#[from] LatexError),
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// The result of importing one paper.
#[derive(Debug, Clone, Serialize)]
pub struct ArxivImport {
    pub document: Document,
    pub metadata: ArxivMetadata,
    /// The main `.tex` file, relative to the source directory.
    pub main_file: String,
    /// What the LaTeX parser could not handle.
    pub warnings: Vec<LatexWarning>,
    /// Archive entries not written (links, special files).
    pub skipped_entries: Vec<String>,
    /// The LaTeX parse came from `parse_cache` (same download, same parser version).
    pub from_parse_cache: bool,
    /// What happened to the translations of an earlier import.
    pub translations: CarryOver,
}

/// The source of one paper version, as arXiv sends it.
#[derive(Debug, Clone)]
pub struct Download {
    /// The exact version, if arXiv reported one.
    pub id: ArxivId,
    pub metadata: ArxivMetadata,
    bytes: Vec<u8>,
}

impl Download {
    /// The PDF, if arXiv has no LaTeX source for this paper.
    pub fn pdf(&self) -> Result<Option<Cow<'_, [u8]>>, ArxivError> {
        extract::pdf_in(&self.bytes, MAX_DOWNLOAD_BYTES)
    }
}

/// Downloads the metadata and the source of a paper. Writes nothing.
pub async fn download<F: Fetch>(
    client: &ArxivClient<F>,
    input: &str,
) -> Result<Download, ArxivError> {
    let requested: ArxivId = input.parse()?;
    let metadata = client.metadata(&requested).await?;
    // Download exactly the version the metadata describes.
    let id = match (requested.version(), metadata.id.version()) {
        (None, Some(v)) => requested.with_version(v),
        _ => requested,
    };
    let bytes = client.source(&id).await?;
    Ok(Download {
        id,
        metadata,
        bytes,
    })
}

/// Imports a paper with LaTeX source from arXiv into `library`: [`download`], then
/// [`import_latex`].
pub async fn import<F: Fetch>(
    library: &Library,
    client: &ArxivClient<F>,
    input: &str,
) -> Result<ArxivImport, ArxivError> {
    import_latex(library, download(client, input).await?).await
}

/// Parses downloaded LaTeX source and saves the paper in `library`.
///
/// The `doc_id` is `sha256:` of the source download, so re-importing the same
/// version replaces the Document and keeps its translations. The source is
/// unpacked into a fresh directory each time, and the figure files the Document
/// uses are copied from it into `assets/`. The
/// LaTeX parse is cached in `parse_cache` by download hash and parser version.
/// Title and authors fall back to the arXiv metadata when the LaTeX has none.
/// A PDF is refused with [`ArxivError::PdfOnly`].
pub async fn import_latex(
    library: &Library,
    download: Download,
) -> Result<ArxivImport, ArxivError> {
    import_latex_with(library, download, |_, document| async { document }).await
}

/// As [`import_latex`], with `finish` called on the parsed Document (and the folder the
/// source was unpacked into) just before it is saved, e.g. to add the labels of included
/// PDF figures, which only the PDF parser can read.
pub async fn import_latex_with<F, Fut>(
    library: &Library,
    download: Download,
    finish: F,
) -> Result<ArxivImport, ArxivError>
where
    F: FnOnce(&Path, Document) -> Fut,
    Fut: Future<Output = Document>,
{
    let Download {
        id,
        metadata,
        bytes,
    } = download;
    let file_hash = hash_fields(&[&bytes]);
    let doc_id = format!("sha256:{file_hash}");

    let source_dir = library
        .paths()
        .source_dir(&doc_id)
        .map_err(LibraryError::from)?;
    let staging = source_dir.with_extension("tmp");
    let io = |path: &PathBuf| {
        let path = path.clone();
        move |source| ArxivError::Io { path, source }
    };
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(io(&staging))?;
    }
    let unpacked = match unpack(&bytes, &staging, UnpackLimits::default()) {
        Ok(Unpacked::Files { files, skipped }) => Ok((files, skipped)),
        Ok(Unpacked::PdfOnly) => Err(ArxivError::PdfOnly { id: id.to_string() }),
        Err(e) => Err(e),
    };
    let (files, skipped_entries) = match unpacked {
        Ok(u) => u,
        Err(e) => {
            // Best effort: do not leave a half-unpacked directory behind.
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    if source_dir.exists() {
        std::fs::remove_dir_all(&source_dir).map_err(io(&source_dir))?;
    }
    std::fs::rename(&staging, &source_dir).map_err(io(&source_dir))?;

    let main_file = find_main_tex(&source_dir, &files).ok_or(ArxivError::NoMainTex)?;

    let parser_version = parser_version();
    let key = ParseKey {
        file_sha256: &file_hash,
        parser: latex::PARSER_NAME,
        parser_version: &parser_version,
    };
    let cached = cached_parse(library.store(), &key, &doc_id).await?;
    let from_parse_cache = cached.is_some();
    let (mut document, mut warnings) = match cached {
        Some(hit) => hit,
        None => {
            let parsed = latex::parse_project(
                &DirSource::new(&source_dir),
                &main_file,
                LatexMeta {
                    doc_id,
                    source_ref: id.to_string(),
                },
            )?;
            store_parse(library.store(), &key, &parsed.document, &parsed.warnings).await?;
            (parsed.document, parsed.warnings)
        }
    };
    if document.title.trim().is_empty() && !metadata.title.is_empty() {
        document.title = metadata.title.clone();
        warnings.retain(|w| *w != LatexWarning::MissingTitle);
    }
    if document.authors.is_empty() {
        document.authors = metadata.authors.clone();
    }
    let assets_dir = library
        .paths()
        .assets_dir(&document.doc_id)
        .map_err(LibraryError::from)?;
    assets::collect(&document, &source_dir, &assets_dir).map_err(io(&assets_dir))?;
    let document = finish(&source_dir, document).await;
    let translations = library.save_document(&document).await?;
    tracing::info!(arxiv_id = %id, doc_id = %document.doc_id, "imported from arXiv");

    Ok(ArxivImport {
        document,
        metadata,
        main_file,
        warnings,
        skipped_entries,
        from_parse_cache,
        translations,
    })
}

/// The `parse_cache` version: parser output version plus the Document schema version.
fn parser_version() -> String {
    format!("{}+schema{SCHEMA_VERSION}", latex::PARSER_VERSION)
}

/// A cached parse for `key`, or `None` on a miss. An entry that no longer
/// deserializes, or belongs to another document, counts as a miss.
async fn cached_parse(
    store: &Store,
    key: &ParseKey<'_>,
    doc_id: &str,
) -> Result<Option<(Document, Vec<LatexWarning>)>, sqlx::Error> {
    let Some(hit) = cache::get_parse(store, key).await? else {
        return Ok(None);
    };
    let document = serde_json::from_str::<Document>(&hit.document_json);
    let warnings = serde_json::from_str::<Vec<LatexWarning>>(&hit.warnings_json);
    match (document, warnings) {
        (Ok(document), Ok(warnings)) if document.doc_id == doc_id => {
            tracing::debug!(doc_id, "parse cache hit");
            Ok(Some((document, warnings)))
        }
        _ => {
            tracing::warn!(doc_id, "ignoring unreadable parse cache entry");
            Ok(None)
        }
    }
}

async fn store_parse(
    store: &Store,
    key: &ParseKey<'_>,
    document: &Document,
    warnings: &[LatexWarning],
) -> Result<(), sqlx::Error> {
    let (Ok(document_json), Ok(warnings_json)) = (
        serde_json::to_string(document),
        serde_json::to_string(warnings),
    ) else {
        // Serializing these types cannot fail (string keys, no custom impls);
        // if it ever did, the import still succeeds, just uncached.
        tracing::warn!("could not serialize the parse result; not cached");
        return Ok(());
    };
    cache::put_parse(
        store,
        key,
        &CachedParse {
            document_json,
            warnings_json,
        },
    )
    .await
}
