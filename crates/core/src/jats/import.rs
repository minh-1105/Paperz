//! Importing an open-access article by PMCID: JATS XML and figures from the PMC
//! Article Datasets, or the XML alone from Europe PMC when PMC's datasets do not
//! have the article.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{JatsError, JatsMeta, JatsWarning, ParsedJats, parse};
use crate::academic::{AcademicClient, AcademicError, MAX_FIGURE_BYTES, PmcArticle, Work};
use crate::arxiv::Fetch;
use crate::assets;
use crate::cache::hash_fields;
use crate::carry_over::CarryOver;
use crate::library::{Library, LibraryError};
use crate::schema::{Block, Document};

/// Most figure files downloaded for one article.
const MAX_FIGURES: usize = 200;

#[derive(Debug, thiserror::Error)]
pub enum JatsImportError {
    #[error(transparent)]
    Academic(#[from] AcademicError),
    #[error(transparent)]
    Jats(#[from] JatsError),
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// Where the article's XML came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JatsOrigin {
    /// The PMC Article Datasets, with figures.
    Pmc,
    /// Europe PMC, text only.
    EuropePmc,
}

/// The result of importing one article.
#[derive(Debug, Clone)]
pub struct JatsImport {
    pub document: Document,
    pub warnings: Vec<JatsWarning>,
    pub origin: JatsOrigin,
    /// The article's license as PMC states it (`CC BY`), if known.
    pub license: Option<String>,
    /// Figure files that could not be downloaded.
    pub missing_figures: Vec<String>,
    pub translations: CarryOver,
}

/// Imports the article `pmcid` into `library`.
///
/// The `doc_id` is `sha256:` of the XML, so importing the same version again replaces
/// the Document and keeps its translations. The XML is saved as `source/article.xml`
/// with the figures beside it. `work`, when the article was found through its DOI,
/// fills in a missing title or authors.
pub async fn import_pmc<F: Fetch>(
    library: &Library,
    client: &AcademicClient<F>,
    pmcid: &str,
    work: Option<&Work>,
) -> Result<JatsImport, JatsImportError> {
    let (xml, article, origin) = match client.pmc_article(pmcid).await {
        Ok(article) => {
            let xml = client
                .pmc_file(&article.xml, crate::academic::MAX_DOCUMENT_BYTES)
                .await?;
            (xml, Some(article), JatsOrigin::Pmc)
        }
        Err(AcademicError::NotFound { .. }) => {
            let xml = client.europe_pmc_xml(pmcid).await?;
            (xml, None, JatsOrigin::EuropePmc)
        }
        Err(e) => return Err(e.into()),
    };
    let doc_id = format!("sha256:{}", hash_fields(&[&xml]));
    let text = String::from_utf8_lossy(&xml);
    let ParsedJats {
        mut document,
        warnings,
        graphics,
    } = parse(
        &text,
        JatsMeta {
            doc_id: doc_id.clone(),
            source_ref: pmcid.to_owned(),
        },
    )?;
    if let Some(work) = work {
        if document.title.trim().is_empty() && !work.title.is_empty() {
            document.title = work.title.clone();
        }
        if document.authors.is_empty() {
            document.authors = work.authors.clone();
        }
    }

    let source_dir = library
        .paths()
        .source_dir(&doc_id)
        .map_err(LibraryError::from)?;
    let staging = source_dir.with_extension("tmp");
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(io(&staging))?;
    }
    std::fs::create_dir_all(&staging).map_err(io(&staging))?;
    let written = write_files(client, article.as_ref(), &graphics, &xml, &staging).await;
    let (renamed, missing_figures) = match written {
        Ok(w) => w,
        Err(e) => {
            // Best effort: do not leave a half-written directory behind.
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    rename_assets(&mut document, &renamed);
    if source_dir.exists() {
        std::fs::remove_dir_all(&source_dir).map_err(io(&source_dir))?;
    }
    std::fs::rename(&staging, &source_dir).map_err(io(&source_dir))?;

    let assets_dir = library
        .paths()
        .assets_dir(&document.doc_id)
        .map_err(LibraryError::from)?;
    assets::collect(&document, &source_dir, &assets_dir).map_err(io(&assets_dir))?;
    let translations = library.save_document(&document).await?;
    tracing::info!(pmcid, doc_id = %document.doc_id, ?origin, "imported a JATS article");
    Ok(JatsImport {
        document,
        warnings,
        origin,
        license: article.and_then(|a| a.license),
        missing_figures,
        translations,
    })
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> JatsImportError + use<> {
    let path = path.to_path_buf();
    move |source| JatsImportError::Io { path, source }
}

/// Writes `article.xml` and the figures into `dir`. Returns each figure reference's
/// file name and the figures that could not be had.
async fn write_files<F: Fetch>(
    client: &AcademicClient<F>,
    article: Option<&PmcArticle>,
    graphics: &[String],
    xml: &[u8],
    dir: &Path,
) -> Result<(BTreeMap<String, String>, Vec<String>), JatsImportError> {
    let xml_path = dir.join("article.xml");
    std::fs::write(&xml_path, xml).map_err(io(&xml_path))?;
    let mut renamed = BTreeMap::new();
    let mut missing = Vec::new();
    for href in graphics {
        if renamed.contains_key(href) || missing.contains(href) {
            continue;
        }
        let key = article.and_then(|a| a.media_for(href));
        let (Some(key), true) = (key, renamed.len() < MAX_FIGURES) else {
            missing.push(href.clone());
            continue;
        };
        let Some(name) = safe_file_name(key) else {
            missing.push(href.clone());
            continue;
        };
        match client.pmc_file(key, MAX_FIGURE_BYTES).await {
            Ok(bytes) => {
                let path = dir.join(&name);
                std::fs::write(&path, bytes).map_err(io(&path))?;
                renamed.insert(href.clone(), name);
            }
            Err(e) => {
                tracing::warn!(error = %e, "figure not downloaded");
                missing.push(href.clone());
            }
        }
    }
    Ok((renamed, missing))
}

/// The last path segment of `key`, if it is a plain file name.
fn safe_file_name(key: &str) -> Option<String> {
    let name = key.rsplit('/').next()?;
    let ok = !name.is_empty()
        && name != "article.xml"
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    ok.then(|| name.to_owned())
}

fn rename_assets(document: &mut Document, renamed: &BTreeMap<String, String>) {
    for section in &mut document.sections {
        for block in &mut section.blocks {
            if let Block::Figure {
                asset: Some(asset), ..
            } = block
            {
                if let Some(name) = renamed.get(asset.as_str()) {
                    *asset = name.clone();
                }
            }
        }
    }
}
