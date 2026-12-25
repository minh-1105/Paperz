//! A project made from a paper's own LaTeX source, with its translations written in place
//! (`paperz_core::latex::inplace`): the translated paper keeps the paper's class, layout,
//! figures, formulas and citations.
//!
//! The source is copied from `papers/<doc>/source/` into a new project marked untrusted, so
//! every compile is checked by [`crate::tex::guard`] first. The project compiles with
//! XeLaTeX and the bundled Noto Serif: a few lines before `\documentclass` let XeLaTeX read
//! the pdfTeX settings arXiv sources often have (`\pdfoutput=1`), and the end of the
//! preamble loads the font and sets the names LaTeX prints (`Hình`, `Bảng`…).
//!
//! When TeX is installed the project is compiled right away. If the translated paper does
//! not compile but the same source without translations does, [`crate::tex::bisect`] finds
//! the units to blame (at most five), which are then left in English.
//!
//! Once the translated paper compiles, the paper itself is compiled too
//! ([`crate::original`]), to be read beside it.
//!
//! The words of included PDF figures (read at import, [`crate::figure_files`]) are set over
//! copies of the figure files without them, which the PDF parser makes each time the
//! source is written. Without the parser those figures keep their words.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use paperz_core::arxiv::find_main_tex;
use paperz_core::labels::LabelMode;
use paperz_core::latex::inplace::{InPlace, InPlaceOptions, InPlaceUnit, translate_in_place};
use paperz_core::latex::{DirSource, LatexError};
use paperz_core::layout::Layout;
use paperz_core::library::{self, Library, LibraryError, StoredTranslation};
use paperz_core::paths::InvalidDocId;
use paperz_core::projects::{Engine, OriginalPdf, ProjectError, ProjectMeta, Projects};
use paperz_core::schema::{Document, SourceKind};
use schemars::JsonSchema;
use serde::Serialize;

use crate::original::compile_original;
use crate::pdf::{Sidecar, SidecarError};
use crate::tex::TexInstall;
use crate::tex::bisect::{MAX_CULPRITS, find_culprits};
use crate::tex::compat::{TRANSPARENT, adapt_dir, adapt_file, for_xelatex};
use crate::tex::compile::{CompileError, CompileRequest, CompileStatus, compile};
use crate::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};
use crate::tex::guard::{GuardFinding, check_dir};

/// At the start of the main file: pdfTeX's settings as harmless counters when the engine
/// (XeTeX) has none, so `\pdfoutput=1` and the like do not stop the compile, even on the
/// first line, where arXiv asks for it. `\pdfoutput` goes back to 0 before every class and
/// package: they tell pdfTeX by it (iftex's `\ifpdf`), and hyperref would otherwise load
/// its pdfTeX driver under XeTeX.
pub const PDFTEX_SHIM: &str = "% PaperZ: pdfTeX settings this source may use, for XeLaTeX.\n\
\\ifdefined\\pdfoutput\\else\\newcount\\pdfoutput\n\
\\ifdefined\\AddToHook\\AddToHook{class/before}{\\pdfoutput=0 }\\AddToHook{package/before}{\\pdfoutput=0 }\\fi\n\
\\fi\n\
\\ifdefined\\pdfminorversion\\else\\newcount\\pdfminorversion\\fi\n\
\\ifdefined\\pdfcompresslevel\\else\\newcount\\pdfcompresslevel\\fi\n\
\\ifdefined\\pdfobjcompresslevel\\else\\newcount\\pdfobjcompresslevel\\fi\n\
\\ifdefined\\pdfsuppresswarningpagegroup\\else\\newcount\\pdfsuppresswarningpagegroup\\fi\n\
\\ifdefined\\pdfinclusioncopyfonts\\else\\newcount\\pdfinclusioncopyfonts\\fi\n";

/// The Vietnamese names LaTeX prints, set when the document starts (after the class and
/// babel have set theirs). `\def`, so a class without one of them is no error. The
/// `…autorefname` ones are what hyperref's `\autoref` prints before a number.
const NAMES: &str = "\\AtBeginDocument{%\n\
\\def\\abstractname{Tóm tắt}%\n\
\\def\\figurename{Hình}%\n\
\\def\\tablename{Bảng}%\n\
\\def\\refname{Tài liệu tham khảo}%\n\
\\def\\bibname{Tài liệu tham khảo}%\n\
\\def\\contentsname{Mục lục}%\n\
\\def\\appendixname{Phụ lục}%\n\
\\def\\proofname{Chứng minh}%\n\
\\def\\figureautorefname{Hình}%\n\
\\def\\subfigureautorefname{Hình}%\n\
\\def\\tableautorefname{Bảng}%\n\
\\def\\equationautorefname{Phương trình}%\n\
\\def\\sectionautorefname{Mục}%\n\
\\def\\subsectionautorefname{Mục}%\n\
\\def\\subsubsectionautorefname{Mục}%\n\
\\def\\paragraphautorefname{Đoạn}%\n\
\\def\\appendixautorefname{Phụ lục}%\n\
\\def\\chapterautorefname{Chương}%\n\
\\def\\algorithmautorefname{Thuật toán}%\n\
\\def\\footnoteautorefname{Chú thích}%\n\
\\def\\itemautorefname{Mục}%\n\
}\n";

/// Patches for what the translation changes beyond names, applied when the document
/// starts; each does nothing where its target is missing:
/// - a class that prints the word `Abstract` (or `ABSTRACT`) itself, not `\abstractname`,
///   gets `\abstractname`; the same for `Figure` and `Table` before a caption's number;
/// - every `wrapfigure` and `wraptable` may move on (as with `R` for `r`): a translation is
///   longer, and one placed exactly where the original just fitted can run into the
///   footnotes at the bottom of the page.
const PATCHES: &str = "\\usepackage{etoolbox}\n\
\\makeatletter\n\
\\AtBeginDocument{%\n\
\\ifdefined\\abstract\n\
\\patchcmd{\\abstract}{Abstract}{\\abstractname}{}{}%\n\
\\patchcmd{\\abstract}{ABSTRACT}{\\MakeUppercase{\\abstractname}}{}{}%\n\
\\fi\n\
\\ifdefined\\fnum@figure\n\
\\patchcmd{\\fnum@figure}{Figure}{\\figurename{}}{}{}%\n\
\\fi\n\
\\ifdefined\\fnum@table\n\
\\patchcmd{\\fnum@table}{Table}{\\tablename{}}{}{}%\n\
\\fi\n\
\\ifdefined\\WF@wr\n\
\\patchcmd{\\WF@wr}{\\global\\WF@floatfalse}{\\global\\WF@floattrue}{}{}%\n\
\\fi\n\
}\n\
\\makeatother\n";

/// The end of the preamble: the bundled font, the Vietnamese names, [`PATCHES`] and
/// [`TRANSPARENT`].
pub fn vietnamese_preamble() -> String {
    format!("% PaperZ: Vietnamese text.\n{FONTSPEC_PREAMBLE}{NAMES}{PATCHES}{TRANSPARENT}")
}

/// A project made by [`project_from_source`].
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FromSource {
    pub project: ProjectMeta,
    /// Every unit of the source and what happened to it.
    pub units: Vec<InPlaceUnit>,
    /// Units written in Vietnamese.
    pub translated: usize,
    /// Block IDs left in English because their translation broke the compile.
    pub culprits: Vec<String>,
    /// The result of compiling, or `None` when TeX is not installed.
    pub compile: Option<CompileStatus>,
    /// The source does not compile even without translations, so nothing was looked for.
    pub original_fails: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum FromSourceError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("the paper has no LaTeX source")]
    NotLatex,
    #[error(transparent)]
    Latex(#[from] LatexError),
    #[error("the source was refused: {} finding(s)", .0.len())]
    Refused(Vec<GuardFinding>),
    #[error(transparent)]
    Compile(#[from] CompileError),
    #[error(transparent)]
    Sidecar(#[from] SidecarError),
}

impl From<InvalidDocId> for FromSourceError {
    fn from(e: InvalidDocId) -> Self {
        FromSourceError::Library(e.into())
    }
}

/// Makes project `name` (the paper's title when empty) from the LaTeX source of `doc_id`
/// with its translations written in place, and compiles it with `tex` if given.
/// `start_sidecar` starts the PDF parser, only when a translated figure label needs a copy
/// of its figure without its words; if it cannot start, figures keep their words. `labels`
/// says where the translations of figure labels go. If a step before the compile fails, the project is removed again.
#[allow(clippy::too_many_arguments)] // Each is a separate choice of the caller.
pub async fn project_from_source<S>(
    library: &Library,
    projects: &Projects,
    tex: Option<&TexInstall>,
    doc_id: &str,
    name: &str,
    labels: LabelMode,
    timeout: Duration,
    start_sidecar: impl FnOnce() -> S,
) -> Result<FromSource, FromSourceError>
where
    S: Future<Output = Result<Sidecar, SidecarError>>,
{
    let doc = library.load_document(doc_id).await?;
    if doc.source.kind != SourceKind::ArxivLatex {
        return Err(FromSourceError::NotLatex);
    }
    let source_dir = library.paths().source_dir(doc_id)?;
    let main = main_file(&source_dir)?.ok_or(FromSourceError::NotLatex)?;
    let findings = check_dir(&source_dir)?;
    if !findings.is_empty() {
        return Err(FromSourceError::Refused(findings));
    }
    let translations = library::translations_for_doc(library.store(), doc_id).await?;
    // Only the figure part of a LaTeX paper's layout is used here.
    let layout_path = library.paths().layout(doc_id)?;
    let figures = match Layout::load(&layout_path) {
        Ok(layout) => layout.unwrap_or_default(),
        Err(error) => {
            tracing::warn!(%error, "could not read the figure layout; figures keep their words");
            Layout::default()
        }
    };

    let name = if name.trim().is_empty() {
        doc.title.as_str()
    } else {
        name
    };
    let mut meta = projects.create(name, Engine::XeLatex)?;
    meta.main_file = main.clone();
    meta.source_doc = Some(doc_id.to_owned());
    meta.untrusted = true;
    meta.original_pdf = Some(OriginalPdf::Compiled);
    let mut builder = Builder {
        source_dir,
        project_dir: projects.dir(&meta.id),
        main,
        doc,
        translations,
        figures,
        labels,
        sidecar: None,
        rewritten: BTreeSet::new(),
    };
    let first = match builder.set_up(projects, &meta, start_sidecar).await {
        Ok(first) => first,
        Err(e) => {
            if let Some(sidecar) = builder.sidecar.take() {
                sidecar.close().await;
            }
            if let Err(cleanup) = projects.remove(&meta.id) {
                tracing::warn!(project = %meta.id, error = %cleanup, "could not remove a failed project");
            }
            return Err(e);
        }
    };
    let mut result = FromSource {
        project: meta.clone(),
        translated: first.translated().len(),
        units: first.units.clone(),
        culprits: Vec::new(),
        compile: None,
        original_fails: false,
    };
    let outcome = match tex {
        Some(tex) => {
            builder
                .compile_and_repair(projects, &meta, tex, timeout, first, &mut result)
                .await
        }
        None => Ok(()),
    };
    if let Some(sidecar) = builder.sidecar.take() {
        sidecar.close().await;
    }
    outcome?;
    if let Some(tex) = tex
        && result.compile == Some(CompileStatus::Success)
        && let Err(error) = compile_original(
            projects,
            tex,
            &meta.id,
            &builder.source_dir,
            &builder.main,
            &builder.doc,
            timeout,
        )
        .await
    {
        // The translated paper is there; the original is tried again when it is asked for.
        tracing::warn!(project = %meta.id, %error, "could not compile the paper's own source");
    }
    Ok(result)
}

struct Builder {
    source_dir: PathBuf,
    project_dir: PathBuf,
    main: String,
    doc: Document,
    translations: BTreeMap<String, StoredTranslation>,
    /// The places of the included figures' labels; emptied when there is no PDF parser.
    figures: Layout,
    labels: LabelMode,
    sidecar: Option<Sidecar>,
    /// Every file a rewrite may change.
    rewritten: BTreeSet<String>,
}

impl Builder {
    /// Copies the source, the fonts and the translated files into the project, starting
    /// the PDF parser if a figure needs it.
    async fn set_up<S>(
        &mut self,
        projects: &Projects,
        meta: &ProjectMeta,
        start_sidecar: impl FnOnce() -> S,
    ) -> Result<InPlace, FromSourceError>
    where
        S: Future<Output = Result<Sidecar, SidecarError>>,
    {
        projects.save_meta(meta)?;
        copy_dir(&self.source_dir, &self.project_dir)?;
        adapt_dir(&self.project_dir)?;
        install_fonts(&self.project_dir)?;
        let all = BTreeSet::new();
        let full = self.write(&all)?;
        self.rewritten = full.files.into_keys().collect();
        // Without copies to make there will be none later either: skipping more units only
        // makes fewer. The layout stays, for the labels that go into a key.
        if !full.figures.is_empty() {
            match start_sidecar().await {
                Ok(sidecar) => self.sidecar = Some(sidecar),
                Err(error) => {
                    tracing::warn!(%error, "no PDF parser: included figures keep their words");
                    self.figures = Layout::default();
                }
            }
        }
        self.rewrite(&all).await
    }

    /// Writes the source with every translation except those in `skip`, and the copies of
    /// the figures it shows without their words.
    async fn rewrite(&self, skip: &BTreeSet<String>) -> Result<InPlace, FromSourceError> {
        let out = self.write(skip)?;
        if let Some(sidecar) = &self.sidecar {
            for figure in &out.figures {
                let from = rel_path(&self.source_dir, &figure.asset);
                let to = rel_path(&self.project_dir, &figure.stripped);
                if let Some(dir) = to.parent() {
                    fs::create_dir_all(dir)?;
                }
                if crate::figure_files::is_picture(&figure.asset) {
                    sidecar.clean_image(&from, &to, &figure.regions).await?;
                } else {
                    sidecar.strip_text(&from, &to, &figure.regions).await?;
                }
            }
        }
        Ok(out)
    }

    /// Writes the source with every translation except those in `skip`.
    fn write(&self, skip: &BTreeSet<String>) -> Result<InPlace, FromSourceError> {
        let options = InPlaceOptions {
            at_start: PDFTEX_SHIM.to_owned(),
            before_document: vietnamese_preamble(),
            skip: skip.clone(),
            figures: self.figures.clone(),
            labels: self.labels,
        };
        let out = translate_in_place(
            &DirSource::new(&self.source_dir),
            &self.main,
            &self.doc,
            &self.translations,
            &options,
        )?;
        for (file, text) in &out.files {
            fs::write(
                rel_path(&self.project_dir, file),
                for_xelatex(text).as_bytes(),
            )?;
        }
        // A file whose units are all skipped now goes back to the paper's own text.
        for file in &self.rewritten {
            if !out.files.contains_key(file) {
                let to = rel_path(&self.project_dir, file);
                fs::copy(rel_path(&self.source_dir, file), &to)?;
                adapt_file(&to)?;
            }
        }
        Ok(out)
    }

    async fn build(
        &self,
        tex: &TexInstall,
        timeout: Duration,
        single_pass: bool,
    ) -> Result<(CompileStatus, Option<PathBuf>), FromSourceError> {
        let request = CompileRequest {
            project_dir: self.project_dir.clone(),
            build_dir: None,
            main_file: PathBuf::from(&self.main),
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
        first: InPlace,
        result: &mut FromSource,
    ) -> Result<(), FromSourceError> {
        let (status, pdf) = self.build(tex, timeout, false).await?;
        result.compile = Some(status);
        if status == CompileStatus::Success {
            if let Some(pdf) = pdf {
                projects.save_preview(&meta.id, &pdf)?;
            }
            return Ok(());
        }
        if status == CompileStatus::TimedOut {
            return Ok(());
        }
        let translated = first.translated();
        let all: BTreeSet<String> = translated.iter().cloned().collect();
        self.rewrite(&all).await?;
        let (original, _) = self.build(tex, timeout, true).await?;
        if original != CompileStatus::Success {
            result.original_fails = true;
            self.rewrite(&BTreeSet::new()).await?;
            return Ok(());
        }
        let bisection = find_culprits(translated.len(), MAX_CULPRITS, |reverted| {
            let skip: BTreeSet<String> = reverted.iter().map(|&i| translated[i].clone()).collect();
            async move {
                self.rewrite(&skip).await?;
                let (status, _) = self.build(tex, timeout, true).await?;
                Ok::<bool, FromSourceError>(status == CompileStatus::Success)
            }
        })
        .await?;
        let culprits: BTreeSet<String> = bisection
            .culprits
            .iter()
            .map(|&i| translated[i].clone())
            .collect();
        tracing::info!(
            culprits = culprits.len(),
            probes = bisection.probes,
            resolved = bisection.resolved,
            "bisected the translated build"
        );
        let last = self.rewrite(&culprits).await?;
        result.translated = last.translated().len();
        result.units = last.units;
        result.culprits = bisection
            .culprits
            .iter()
            .map(|&i| translated[i].clone())
            .collect();
        let (status, pdf) = self.build(tex, timeout, false).await?;
        result.compile = Some(status);
        if status == CompileStatus::Success
            && let Some(pdf) = pdf
        {
            projects.save_preview(&meta.id, &pdf)?;
        }
        Ok(())
    }
}

/// `rel` (parts joined by `/`) under `dir`.
pub(crate) fn rel_path(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// The main `.tex` file of a source folder, as the arXiv import chose it.
pub(crate) fn main_file(dir: &Path) -> io::Result<Option<String>> {
    let mut files = Vec::new();
    list_files(dir, "", &mut files)?;
    Ok(find_main_tex(dir, &files))
}

fn list_files(dir: &Path, prefix: &str, out: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            list_files(&entry.path(), &rel, out)?;
        } else if kind.is_file() {
            out.push(rel);
        }
    }
    Ok(())
}

/// Copies the files and folders of `from` into `to` (links are not followed).
pub(crate) fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
