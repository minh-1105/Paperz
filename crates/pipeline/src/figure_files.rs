//! The words drawn in the included PDF figures of a LaTeX paper (`\includegraphics{plot.pdf}`):
//! the LaTeX importer cannot read inside those files, the PDF parser can. Each label
//! becomes a `vector` label of its figure block, after the block's TikZ labels, and its box,
//! rotation and free room go into the paper's `layout.json` with the figure file's page
//! size ([`FigureFile`]), so the in-place project can set its translation on the figure.

use std::future::Future;
use std::path::Path;

use paperz_core::layout::{FigureFile, Layout, Region, UnitLayout};
use paperz_core::library::Library;
use paperz_core::schema::{
    Block, Document, FigureLabel, LabelAlign, LabelBox, LabelKind, label_id,
};
use serde::Deserialize;
use serde_json::{Map, json};

use crate::pdf::{Sidecar, SidecarError, path_text};

/// What the sidecar's `figure_labels` reads from a figure file.
#[derive(Debug, Clone, Deserialize)]
pub struct FileLabels {
    pub width: f64,
    pub height: f64,
    pub labels: Vec<FileLabel>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileLabel {
    pub text: String,
    #[serde(rename = "box")]
    pub bbox: LabelBox,
    pub size: f64,
    pub drawn: paperz_core::layout::Drawn,
}

impl Sidecar {
    /// The labels of the figure PDF at `path`, on its first page.
    pub async fn figure_labels(&self, path: &Path) -> Result<FileLabels, SidecarError> {
        let arguments = Map::from_iter([("path".to_owned(), json!(path_text(path)?))]);
        self.call("figure_labels", arguments, |_| {}).await
    }
}

/// Whether `asset` is a PDF file.
pub fn is_pdf(asset: &str) -> bool {
    Path::new(asset)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Whether any figure of `doc` is an included PDF file.
pub fn has_figure_files(doc: &Document) -> bool {
    doc.sections
        .iter()
        .flat_map(|s| &s.blocks)
        .any(|b| matches!(b, Block::Figure { asset: Some(asset), .. } if is_pdf(asset)))
}

/// Adds the labels of every included PDF figure of `doc` (files under `source_dir`) and
/// returns their layout. A file the parser cannot read is skipped with a warning.
pub async fn add_labels(sidecar: &Sidecar, source_dir: &Path, doc: &mut Document) -> Layout {
    let mut layout = Layout::default();
    for block in doc.sections.iter_mut().flat_map(|s| &mut s.blocks) {
        let Block::Figure {
            id,
            asset: Some(asset),
            labels,
            ..
        } = block
        else {
            continue;
        };
        if !is_pdf(asset) {
            continue;
        }
        let path = asset
            .split('/')
            .fold(source_dir.to_path_buf(), |p, part| p.join(part));
        let found = match sidecar.figure_labels(&path).await {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(figure = %id, %error, "could not read the labels of a figure file");
                continue;
            }
        };
        if found.labels.is_empty() || found.width <= 0.0 || found.height <= 0.0 {
            continue;
        }
        layout.figures.push(FigureFile {
            block: id.clone(),
            asset: asset.clone(),
            width: found.width,
            height: found.height,
        });
        for label in found.labels {
            let label_id = label_id(id, labels.len() + 1);
            let b = label.bbox;
            layout.units.push(UnitLayout {
                id: label_id.clone(),
                regions: vec![Region {
                    page: b.page,
                    x0: b.x0,
                    top: b.top,
                    x1: b.x1,
                    bottom: b.bottom,
                    size: label.size,
                    indent: 0.0,
                    lines: 1,
                    bold: false,
                }],
                label: None,
                drawn: Some(label.drawn.clone()),
            });
            labels.push(FigureLabel {
                id: label_id,
                text: label.text,
                kind: LabelKind::Vector,
                bbox: Some(b),
                size: Some(label.size),
                rotation: Some(f64::from(label.drawn.rotation)),
                align: Some(match label.drawn.align {
                    paperz_core::layout::DrawnAlign::Left => LabelAlign::Left,
                    paperz_core::layout::DrawnAlign::Center => LabelAlign::Center,
                }),
            });
        }
    }
    layout
}

/// For [`paperz_core::arxiv::import_latex_with`]: adds the labels of the included PDF
/// figures, starting the parser with `start_sidecar` only if there are any, and writes the
/// paper's `layout.json` (empty without such figures). Failing to start the parser or to
/// write the layout only loses the labels: the paper is still imported.
pub async fn finish_import<S>(
    library: &Library,
    start_sidecar: impl FnOnce() -> S,
    source_dir: &Path,
    mut doc: Document,
) -> Document
where
    S: Future<Output = Result<Sidecar, SidecarError>>,
{
    let mut layout = Layout::default();
    if has_figure_files(&doc) {
        match start_sidecar().await {
            Ok(sidecar) => {
                layout = add_labels(&sidecar, source_dir, &mut doc).await;
                sidecar.close().await;
            }
            Err(error) => {
                tracing::warn!(%error, "no PDF parser: the words in PDF figures are not read");
            }
        }
    }
    match library.paths().layout(&doc.doc_id) {
        Ok(path) => {
            if let Err(error) = layout.save(&path) {
                tracing::warn!(%error, "could not write the figure layout");
            }
        }
        Err(error) => tracing::warn!(%error, "no folder for the figure layout"),
    }
    doc
}
