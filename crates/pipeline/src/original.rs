//! The untranslated paper as a PDF, to read beside a translated project
//! ([`paperz_core::projects::OriginalPdf`]).
//!
//! A paper read from a PDF has it already: the imported `source/source.pdf`. For a paper
//! from LaTeX source it is compiled from an untouched copy of that source, in a folder of
//! its own under `.paperz/` that is removed afterwards, so the user's files and build are
//! never involved. pdfLaTeX comes first, as arXiv does it; if that is missing or fails,
//! XeLaTeX on the source with the changes a translated project gets, but neither its
//! Vietnamese names nor its font.
//!
//! [`crate::source_project`] makes it when a project is created; [`original_pdf`] makes it
//! later for a project that has none (created before this existed, or without TeX).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use paperz_core::export::overlay::ORIGINAL_PDF;
use paperz_core::latex::inplace::{InPlaceOptions, translate_in_place};
use paperz_core::latex::{DirSource, LatexError};
use paperz_core::library::{Library, LibraryError};
use paperz_core::paths::InvalidDocId;
use paperz_core::projects::{Engine, OriginalPdf, ProjectError, Projects};
use paperz_core::schema::Document;

use crate::source_project::{PDFTEX_SHIM, copy_dir, main_file, rel_path};
use crate::tex::TexInstall;
use crate::tex::compat::{TRANSPARENT, adapt_dir, for_xelatex};
use crate::tex::compile::{CompileError, CompileRequest, CompileStatus, compile};
use crate::tex::guard::{GuardFinding, check_dir};

/// Where the original is compiled, relative to the project folder.
const WORK_DIR: &str = ".paperz/original";

#[derive(Debug, thiserror::Error)]
pub enum OriginalError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("the project is not in a paper's own layout")]
    NotFromLayout,
    #[error("the paper's own file is no longer in the library")]
    PaperMissing,
    #[error("TeX is not installed")]
    NoTex,
    #[error("the source was refused: {} finding(s)", .0.len())]
    Refused(Vec<GuardFinding>),
    #[error("the paper's own source does not compile")]
    DoesNotCompile,
    #[error("compiling the paper's own source took too long")]
    TimedOut,
    #[error(transparent)]
    Latex(#[from] LatexError),
    #[error(transparent)]
    Compile(#[from] CompileError),
}

impl From<InvalidDocId> for OriginalError {
    fn from(e: InvalidDocId) -> Self {
        OriginalError::Library(e.into())
    }
}

/// The PDF of the untranslated paper of project `id`, compiled now if it was not yet.
pub async fn original_pdf(
    library: &Library,
    projects: &Projects,
    tex: Option<&TexInstall>,
    id: &str,
    timeout: Duration,
) -> Result<Vec<u8>, OriginalError> {
    let meta = projects.meta(id)?;
    let (Some(kind), Some(doc_id)) = (meta.original_pdf, meta.source_doc.as_deref()) else {
        return Err(OriginalError::NotFromLayout);
    };
    match kind {
        // A project with an original on disk has no paper in the library.
        OriginalPdf::Disk => Err(OriginalError::NotFromLayout),
        OriginalPdf::Paper => {
            let file = library.paths().source_dir(doc_id)?.join("source.pdf");
            match fs::read(file) {
                // The paper was deleted: the project lays its text over a copy.
                Err(e) if e.kind() == io::ErrorKind::NotFound => projects
                    .read_bytes(id, ORIGINAL_PDF)
                    .map_err(|_| OriginalError::PaperMissing),
                other => Ok(other?),
            }
        }
        OriginalPdf::Compiled => {
            if let Some(bytes) = projects.read_original(id)? {
                return Ok(bytes);
            }
            let source_dir = library.paths().source_dir(doc_id)?;
            if !source_dir.is_dir() {
                return Err(OriginalError::PaperMissing);
            }
            let doc = match library.load_document(doc_id).await {
                Err(LibraryError::PaperNotFound(_)) => return Err(OriginalError::PaperMissing),
                other => other?,
            };
            let main = main_file(&source_dir)?.ok_or(OriginalError::PaperMissing)?;
            let tex = tex.ok_or(OriginalError::NoTex)?;
            let findings = check_dir(&source_dir)?;
            if !findings.is_empty() {
                return Err(OriginalError::Refused(findings));
            }
            compile_original(projects, tex, id, &source_dir, &main, &doc, timeout).await?;
            projects
                .read_original(id)?
                .ok_or(OriginalError::DoesNotCompile)
        }
    }
}

/// Compiles the source in `source_dir` (already checked by the guard) as it is and keeps
/// the PDF in project `id`.
pub(crate) async fn compile_original(
    projects: &Projects,
    tex: &TexInstall,
    id: &str,
    source_dir: &Path,
    main: &str,
    doc: &Document,
    timeout: Duration,
) -> Result<(), OriginalError> {
    let dir = rel_path(&projects.dir(id), WORK_DIR);
    // Left by a run that was stopped.
    remove_dir(&dir)?;
    let made = async {
        let pdf = build(tex, &dir, source_dir, main, doc, timeout).await?;
        Ok(projects.save_original(id, &pdf)?)
    }
    .await;
    if let Err(error) = remove_dir(&dir) {
        tracing::warn!(project = %id, %error, "could not remove the original's build folder");
    }
    made
}

async fn build(
    tex: &TexInstall,
    dir: &Path,
    source_dir: &Path,
    main: &str,
    doc: &Document,
    timeout: Duration,
) -> Result<PathBuf, OriginalError> {
    copy_dir(source_dir, dir)?;
    let run = async |engine: Engine| -> Result<Option<PathBuf>, OriginalError> {
        let request = CompileRequest {
            project_dir: dir.to_path_buf(),
            build_dir: None,
            main_file: PathBuf::from(main),
            engine,
            timeout,
            single_pass: false,
        };
        let outcome = compile(tex, &request).await?;
        match outcome.status {
            CompileStatus::Success => Ok(outcome.pdf),
            CompileStatus::Failed => Ok(None),
            CompileStatus::TimedOut => Err(OriginalError::TimedOut),
        }
    };
    if tex.has(Engine::PdfLatex.program())
        && let Some(pdf) = run(Engine::PdfLatex).await?
    {
        return Ok(pdf);
    }
    // Start again: what the first engine wrote (`.aux`) can stop the second.
    remove_dir(dir)?;
    copy_dir(source_dir, dir)?;
    adapt_dir(dir)?;
    let options = InPlaceOptions {
        at_start: PDFTEX_SHIM.to_owned(),
        before_document: TRANSPARENT.to_owned(),
        ..InPlaceOptions::default()
    };
    // Without translations only the main file changes: the lines above go into it.
    let source = DirSource::new(source_dir);
    let out = translate_in_place(&source, main, doc, &BTreeMap::new(), &options)?;
    for (file, text) in &out.files {
        fs::write(rel_path(dir, file), for_xelatex(text).as_bytes())?;
    }
    run(Engine::XeLatex)
        .await?
        .ok_or(OriginalError::DoesNotCompile)
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
