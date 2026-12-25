//! A project that is the original PDF of a paper with its translations set into the
//! same boxes (`paperz_core::export::overlay`): for papers read from a PDF, the translated
//! paper keeps the original pages, figures, tables and formulas; only the text changes.
//!
//! The sidecar takes the translated units' text off a copy of `source/source.pdf`
//! (`original.pdf` in the project); `main.tex` holds the translations, `paperz-layout.tex`
//! where they go and `paperz-overlay.sty` the macros that place those pages and set the
//! translations over them, compiled with XeLaTeX and the bundled font. A paper imported
//! before layouts were recorded has none: it must be imported again.
//!
//! A figure label read by OCR is painted over on a piece of the page instead
//! (`pz-patches/`, written by the sidecar's `raster_patches`). That needs the parser's
//! OCR: without it, such labels keep their original words.
//!
//! When TeX is installed the project is compiled right away. If it fails but the pages
//! without any overlay compile, [`crate::tex::bisect`] finds the units to blame (at most
//! five), which are then left as they were on the page.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use paperz_core::edits::{HumanSave, HumanTranslation, save_human_translation};
use paperz_core::export::overlay::{
    LAYOUT_TEX, MAIN_TEX, ORIGINAL_PDF, OVERLAY_STY, Overlay, OverlayOptions, PATCH_DIR, STY_FILE,
    WrittenPiece, WrittenUnit, overlay,
};
use paperz_core::export::overlay_edits::{ReadError, Unreadable, texts, unrender};
use paperz_core::labels::LabelMode;
use paperz_core::layout::Layout;
use paperz_core::library::{self, Library, LibraryError, StoredTranslation};
use paperz_core::paths::InvalidDocId;
use paperz_core::placeholder::{self, PlaceholderIssue};
use paperz_core::projects::{Engine, OriginalPdf, ProjectError, ProjectMeta, Projects};
use paperz_core::schema::{Document, LabelKind, SourceKind};
use paperz_core::translation::TranslationOrigin;
use schemars::JsonSchema;
use serde::Serialize;

use crate::pdf::{Sidecar, SidecarError};
use crate::tex::TexInstall;
use crate::tex::bisect::{MAX_CULPRITS, find_culprits};
use crate::tex::compile::{CompileError, CompileRequest, CompileStatus, compile};
use crate::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};

const MAIN: &str = MAIN_TEX;
/// What the last write put in `main.tex`, to read the user's edits back
/// ([`paperz_core::export::overlay::WrittenUnit`] list).
pub const WRITTEN_FILE: &str = ".paperz/overlay.json";

/// A project made by [`project_from_pdf`].
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FromPdf {
    pub project: ProjectMeta,
    /// Units set in Vietnamese.
    pub translated: usize,
    /// Units with a translation that stay as they were, because there is no room recorded
    /// for them or their translation broke the compile (`culprits`).
    pub kept: usize,
    /// Block IDs left as they were because their translation broke the compile.
    pub culprits: Vec<String>,
    /// The result of compiling, or `None` when TeX is not installed.
    pub compile: Option<CompileStatus>,
}

#[derive(Debug, thiserror::Error)]
pub enum FromPdfError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("the paper was not read from a PDF")]
    NotPdf,
    #[error("the paper has no recorded layout; import its PDF again")]
    NoLayout,
    #[error(transparent)]
    Sidecar(#[from] SidecarError),
    #[error(transparent)]
    Compile(#[from] CompileError),
}

impl From<InvalidDocId> for FromPdfError {
    fn from(e: InvalidDocId) -> Self {
        FromPdfError::Library(e.into())
    }
}

/// Makes project `name` (the paper's title when empty) from the PDF of `doc_id` with its
/// translations set over the pages, and compiles it with `tex` if given. `start_sidecar`
/// starts the PDF parser, which strips the text. `labels` says where the translations of
/// figure labels go. If a step before the compile fails, the
/// project is removed again.
#[allow(clippy::too_many_arguments)] // Each is a separate choice of the caller.
pub async fn project_from_pdf<S>(
    library: &Library,
    projects: &Projects,
    tex: Option<&TexInstall>,
    start_sidecar: impl FnOnce() -> S,
    doc_id: &str,
    name: &str,
    labels: LabelMode,
    timeout: Duration,
) -> Result<FromPdf, FromPdfError>
where
    S: Future<Output = Result<Sidecar, SidecarError>>,
{
    let doc = library.load_document(doc_id).await?;
    if !matches!(doc.source.kind, SourceKind::PdfBasic | SourceKind::PdfFull) {
        return Err(FromPdfError::NotPdf);
    }
    let paths = library.paths();
    let layout = Layout::load(&paths.layout(doc_id)?)?.ok_or(FromPdfError::NoLayout)?;
    let source_pdf = paths.source_dir(doc_id)?.join("source.pdf");
    if !source_pdf.is_file() {
        return Err(FromPdfError::NoLayout);
    }
    let translations = library::translations_for_doc(library.store(), doc_id).await?;
    let sidecar = start_sidecar().await?;

    let name = if name.trim().is_empty() {
        doc.title.as_str()
    } else {
        name
    };
    let mut meta = projects.create(name, Engine::XeLatex)?;
    MAIN.clone_into(&mut meta.main_file);
    meta.source_doc = Some(doc_id.to_owned());
    meta.untrusted = true;
    meta.original_pdf = Some(OriginalPdf::Paper);
    // Without OCR, labels read from pictures cannot be painted over; a key needs no paint.
    let unpatched = if sidecar.ocr() || labels == LabelMode::KeyOnly {
        BTreeSet::new()
    } else {
        doc.sections
            .iter()
            .flat_map(|s| &s.blocks)
            .flat_map(|b| b.labels())
            .filter(|l| l.kind == LabelKind::Raster)
            .map(|l| l.id.clone())
            .collect()
    };
    let builder = Builder {
        sidecar: &sidecar,
        labels,
        unpatched,
        source_pdf,
        project_dir: projects.dir(&meta.id),
        doc,
        layout,
        translations,
    };
    let result = builder.run(projects, &meta, tex, timeout).await;
    sidecar.close().await;
    result
}

struct Builder<'a> {
    sidecar: &'a Sidecar,
    labels: LabelMode,
    /// Labels read by OCR, when the parser cannot paint them over: they keep their words.
    unpatched: BTreeSet<String>,
    source_pdf: PathBuf,
    project_dir: PathBuf,
    doc: Document,
    layout: Layout,
    translations: BTreeMap<String, StoredTranslation>,
}

impl Builder<'_> {
    async fn run(
        &self,
        projects: &Projects,
        meta: &ProjectMeta,
        tex: Option<&TexInstall>,
        timeout: Duration,
    ) -> Result<FromPdf, FromPdfError> {
        let first = match self.set_up(projects, meta).await {
            Ok(first) => first,
            Err(e) => {
                if let Err(cleanup) = projects.remove(&meta.id) {
                    tracing::warn!(project = %meta.id, error = %cleanup, "could not remove a failed project");
                }
                return Err(e);
            }
        };
        let mut result = FromPdf {
            project: meta.clone(),
            translated: first.placed.len(),
            kept: self.translations.len().saturating_sub(first.placed.len()),
            culprits: Vec::new(),
            compile: None,
        };
        if let Some(tex) = tex {
            self.compile_and_repair(projects, meta, tex, timeout, &first, &mut result)
                .await?;
        }
        Ok(result)
    }

    async fn set_up(
        &self,
        projects: &Projects,
        meta: &ProjectMeta,
    ) -> Result<Overlay, FromPdfError> {
        projects.save_meta(meta)?;
        install_fonts(&self.project_dir)?;
        let out = self.write(&BTreeSet::new())?;
        self.strip(&out).await?;
        Ok(out)
    }

    /// Writes `main.tex`, its layout and macros with every translation except those in
    /// `skip`, and the record of what `main.tex` holds.
    fn write(&self, skip: &BTreeSet<String>) -> Result<Overlay, FromPdfError> {
        let options = OverlayOptions {
            font_preamble: FONTSPEC_PREAMBLE.to_owned(),
            skip: skip.union(&self.unpatched).cloned().collect(),
            labels: self.labels,
        };
        let out = overlay(&self.doc, &self.translations, &self.layout, &options);
        fs::write(self.project_dir.join(MAIN), &out.main_tex)?;
        fs::write(self.project_dir.join(LAYOUT_TEX), &out.layout_tex)?;
        fs::write(self.project_dir.join(STY_FILE), OVERLAY_STY)?;
        let written = serde_json::to_vec_pretty(&out.written).map_err(io::Error::other)?;
        let record = self.project_dir.join(WRITTEN_FILE);
        if let Some(dir) = record.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(record, written)?;
        Ok(out)
    }

    /// Writes `original.pdf` without the text of the units `out` places, and the patches
    /// under its labels read by OCR.
    async fn strip(&self, out: &Overlay) -> Result<(), FromPdfError> {
        if !out.patches.is_empty() {
            let dir = self.project_dir.join(PATCH_DIR);
            fs::create_dir_all(&dir)?;
            self.sidecar
                .raster_patches(&self.source_pdf, &dir, &out.patches)
                .await?;
        }
        let target = self.project_dir.join(ORIGINAL_PDF);
        let stripped = self
            .sidecar
            .strip_text(&self.source_pdf, &target, &out.strip)
            .await?;
        tracing::info!(
            removed = stripped.removed,
            pages = stripped.pages,
            "took the translated text off the pages"
        );
        Ok(())
    }

    async fn build(
        &self,
        tex: &TexInstall,
        timeout: Duration,
        single_pass: bool,
    ) -> Result<(CompileStatus, Option<PathBuf>), FromPdfError> {
        let request = CompileRequest {
            project_dir: self.project_dir.clone(),
            build_dir: None,
            main_file: Path::new(MAIN).to_owned(),
            engine: Engine::XeLatex,
            timeout,
            single_pass,
        };
        let outcome = compile(tex, &request).await?;
        Ok((outcome.status, outcome.pdf))
    }

    async fn compile_and_repair(
        &self,
        projects: &Projects,
        meta: &ProjectMeta,
        tex: &TexInstall,
        timeout: Duration,
        first: &Overlay,
        result: &mut FromPdf,
    ) -> Result<(), FromPdfError> {
        // One pass is enough: nothing refers to anything else.
        let (status, pdf) = self.build(tex, timeout, true).await?;
        result.compile = Some(status);
        if status == CompileStatus::Success {
            if let Some(pdf) = pdf {
                projects.save_preview(&meta.id, &pdf)?;
            }
            return Ok(());
        }
        if status == CompileStatus::TimedOut || first.placed.is_empty() {
            return Ok(());
        }
        let placed = &first.placed;
        let all: BTreeSet<String> = placed.iter().cloned().collect();
        self.write(&all)?;
        let (bare, _) = self.build(tex, timeout, true).await?;
        if bare != CompileStatus::Success {
            // Not the translations' fault (no TeX packages, say): leave it as it was.
            self.write(&BTreeSet::new())?;
            return Ok(());
        }
        let bisection = find_culprits(placed.len(), MAX_CULPRITS, |reverted| {
            let skip: BTreeSet<String> = reverted.iter().map(|&i| placed[i].clone()).collect();
            async move {
                self.write(&skip)?;
                let (status, _) = self.build(tex, timeout, true).await?;
                Ok::<bool, FromPdfError>(status == CompileStatus::Success)
            }
        })
        .await?;
        let culprits: Vec<String> = bisection
            .culprits
            .iter()
            .map(|&i| placed[i].clone())
            .collect();
        tracing::info!(
            culprits = culprits.len(),
            probes = bisection.probes,
            resolved = bisection.resolved,
            "bisected the overlay build"
        );
        let skip: BTreeSet<String> = culprits.iter().cloned().collect();
        let last = self.write(&skip)?;
        // The culprits' original text goes back on the page.
        self.strip(&last).await?;
        result.translated = last.placed.len();
        result.kept = self.translations.len().saturating_sub(last.placed.len());
        result.culprits = culprits;
        let (status, pdf) = self.build(tex, timeout, true).await?;
        result.compile = Some(status);
        if status == CompileStatus::Success
            && let Some(pdf) = pdf
        {
            projects.save_preview(&meta.id, &pdf)?;
        }
        Ok(())
    }
}

/// What [`read_edits`] did with the units of `main.tex`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct ReadEdits {
    /// Units whose text the user changed, saved as their translation (yours).
    pub saved: Vec<String>,
    /// Units left as they were written.
    pub unchanged: usize,
    /// Units changed in `main.tex` whose translation you also changed in PaperZ since:
    /// nothing was saved; read again with their IDs in `overwrite` to keep the edit.
    pub conflicts: Vec<EditConflict>,
    /// Units whose edit could not be saved, and why.
    pub rejected: Vec<EditRejected>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct EditConflict {
    pub id: String,
    /// The translation stored now.
    pub current: String,
    /// The edit read from `main.tex`.
    pub edited: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct EditRejected {
    pub id: String,
    /// Its line in `main.tex`.
    pub line: usize,
    pub problem: EditProblem,
}

/// Why an edit was not saved.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EditProblem {
    /// A piece of the unit is no longer in `main.tex`.
    Missing {
        piece: String,
    },
    /// The text has LaTeX PaperZ cannot read back, or a changed formula.
    Unreadable {
        problem: Unreadable,
    },
    /// The text breaks the unit's placeholders.
    Placeholders {
        issues: Vec<PlaceholderIssue>,
    },
    /// The unit is set over several places and has bold or italic, which `main.tex` does
    /// not show there: edit it in PaperZ.
    Formatting,
    Empty,
}

#[derive(Debug, thiserror::Error)]
pub enum ReadEditsError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("the project is not a paper's PDF with its translation set over it")]
    NotOverlay,
    #[error(transparent)]
    Main(#[from] ReadError),
}

/// Reads what the user changed in the `main.tex` of overlay project `project_id` and saves
/// each changed unit as its translation, `origin = human`. A unit whose translation is a
/// human one that changed in PaperZ since the project was written is a conflict and is not
/// saved, unless its ID is in `overwrite`. Edits that break placeholders, change a formula
/// or use LaTeX PaperZ cannot read back are reported, not saved. What was saved becomes the
/// project's record of what `main.tex` holds; `main.tex` itself is not touched.
pub async fn read_edits(
    library: &Library,
    projects: &Projects,
    project_id: &str,
    overwrite: &BTreeSet<String>,
) -> Result<ReadEdits, ReadEditsError> {
    let meta = projects.meta(project_id)?;
    let doc_id = meta.source_doc.ok_or(ReadEditsError::NotOverlay)?;
    if meta.original_pdf.is_none() {
        return Err(ReadEditsError::NotOverlay);
    }
    let dir = projects.dir(project_id);
    let record = dir.join(WRITTEN_FILE);
    let written = match fs::read(&record) {
        Ok(bytes) => serde_json::from_slice::<Vec<WrittenUnit>>(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ReadEditsError::NotOverlay),
        Err(e) => return Err(e.into()),
    };
    let edited = texts(&fs::read_to_string(dir.join(MAIN))?)?;
    let doc = library.load_document(&doc_id).await?;
    let mut out = ReadEdits::default();
    let mut record_now = Vec::with_capacity(written.len());
    for unit in written {
        let Some(first) = unit.pieces.first() else {
            record_now.push(unit);
            continue;
        };
        let line = edited.get(&first.id).map_or(0, |e| e.line);
        let missing = unit.pieces.iter().find(|p| !edited.contains_key(&p.id));
        if let Some(piece) = missing {
            out.rejected.push(EditRejected {
                id: unit.id.clone(),
                line,
                problem: EditProblem::Missing {
                    piece: piece.id.clone(),
                },
            });
            record_now.push(unit);
            continue;
        }
        let now: Vec<String> = unit
            .pieces
            .iter()
            .map(|p| {
                edited
                    .get(&p.id)
                    .map(|e| e.latex.trim().to_owned())
                    .unwrap_or_default()
            })
            .collect();
        let same = |a: &str, b: &str| a.split_whitespace().eq(b.split_whitespace());
        if unit.pieces.iter().zip(&now).all(|(p, n)| same(&p.latex, n)) {
            out.unchanged += 1;
            record_now.push(unit);
            continue;
        }
        let reject = |problem| EditRejected {
            id: unit.id.clone(),
            line,
            problem,
        };
        let split = unit.pieces.len() > 1;
        if split
            && placeholder::marks(&unit.translation)
                .iter()
                .any(|m| m.id.kind.is_paired())
        {
            out.rejected.push(reject(EditProblem::Formatting));
            record_now.push(unit);
            continue;
        }
        let text = match unrender(&doc, &unit, &now.join(" ")) {
            Ok(text) => text,
            Err(problem) => {
                out.rejected
                    .push(reject(EditProblem::Unreadable { problem }));
                record_now.push(unit);
                continue;
            }
        };
        let saved_unit = |unit: WrittenUnit, text: String| WrittenUnit {
            translation: text,
            pieces: unit
                .pieces
                .iter()
                .zip(&now)
                .map(|(p, n)| WrittenPiece {
                    id: p.id.clone(),
                    latex: n.clone(),
                })
                .collect(),
            ..unit
        };
        // Read back, the text has its spaces collapsed: that alone is no change.
        if same(&text, &unit.translation) {
            out.unchanged += 1;
            // Kept as stored, so that a later read still sees it as the one written.
            let stored = unit.translation.clone();
            record_now.push(saved_unit(unit, stored));
            continue;
        }
        let current = library::get_translation(library.store(), &doc_id, &unit.id).await?;
        let replaces = match &current {
            Some(c) if c.origin == TranslationOrigin::Human => {
                if c.text == unit.translation || overwrite.contains(&unit.id) {
                    Some(c.text.as_str())
                } else {
                    out.conflicts.push(EditConflict {
                        id: unit.id.clone(),
                        current: c.text.clone(),
                        edited: text,
                    });
                    record_now.push(unit);
                    continue;
                }
            }
            _ => None,
        };
        let save = HumanTranslation {
            doc_id: &doc_id,
            block_id: &unit.id,
            text: &text,
            replaces,
            from_set_aside: None,
        };
        match save_human_translation(library.store(), &save).await? {
            HumanSave::Saved => {
                out.saved.push(unit.id.clone());
                record_now.push(saved_unit(unit, text));
            }
            HumanSave::KeptHuman { current } => {
                out.conflicts.push(EditConflict {
                    id: unit.id.clone(),
                    current,
                    edited: text,
                });
                record_now.push(unit);
            }
            HumanSave::Rejected { issues } => {
                out.rejected
                    .push(reject(EditProblem::Placeholders { issues }));
                record_now.push(unit);
            }
            HumanSave::Empty => {
                out.rejected.push(reject(EditProblem::Empty));
                record_now.push(unit);
            }
        }
    }
    let bytes = serde_json::to_vec_pretty(&record_now).map_err(io::Error::other)?;
    fs::write(record, bytes)?;
    tracing::info!(
        saved = out.saved.len(),
        unchanged = out.unchanged,
        conflicts = out.conflicts.len(),
        rejected = out.rejected.len(),
        "read the edits of an overlay project"
    );
    Ok(out)
}
