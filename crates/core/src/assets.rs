//! Figure files of a paper (architecture.md, section 9).
//!
//! The LaTeX importer resolves each figure's `asset` to a path in the source
//! directory. [`collect`] copies those files to `assets/` under the same relative
//! path, so `assets/` holds exactly what the Document refers to. Files are copied
//! as they are; PDF and EPS figures are not converted. [`locate`] finds one again
//! with its media type, so the UI knows how to show it (decision D10).

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::latex::normalize;
use crate::schema::{Block, Document};

/// Replaces `assets_dir` with the figure files of `doc` found in `source_dir`.
///
/// Assets that do not exist, or whose path leaves `source_dir`, are skipped (the
/// importer has already reported them).
pub fn collect(doc: &Document, source_dir: &Path, assets_dir: &Path) -> io::Result<()> {
    let staging = assets_dir.with_extension("tmp");
    remove_dir(&staging)?;
    std::fs::create_dir_all(&staging)?;
    for asset in assets(doc) {
        let from = join(source_dir, &asset);
        if !from.is_file() {
            continue;
        }
        let to = join(&staging, &asset);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&from, &to)?;
    }
    remove_dir(assets_dir)?;
    std::fs::rename(&staging, assets_dir)
}

/// A figure file and how to show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetFile {
    pub path: PathBuf,
    /// See [`media_type`].
    pub media_type: &'static str,
}

/// The file of `asset` (a path from a figure block) in `assets_dir`, or `None` if
/// there is no such file or the path leaves the directory.
pub fn locate(assets_dir: &Path, asset: &str) -> Option<AssetFile> {
    let path = join(assets_dir, &normalize("", asset)?);
    path.is_file().then(|| AssetFile {
        media_type: media_type(asset),
        path,
    })
}

/// Media type by file extension. `image/*` can be shown by a web page as it is,
/// `application/pdf` with pdf.js; `application/postscript` cannot be shown.
/// Unknown extensions are `image/*`, as LaTeX figures are.
pub fn media_type(asset: &str) -> &'static str {
    let extension = asset.rsplit_once('.').map_or("", |(_, e)| e);
    match extension.to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "eps" | "ps" => "application/postscript",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        _ => "image/*",
    }
}

/// The distinct, safe relative paths of the figures in `doc`.
fn assets(doc: &Document) -> BTreeSet<String> {
    doc.sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            Block::Figure {
                asset: Some(asset), ..
            } => normalize("", asset),
            _ => None,
        })
        .collect()
}

fn join(dir: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .fold(dir.to_owned(), |path, part| path.join(part))
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
