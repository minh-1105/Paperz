//! LaTeX projects: new ones (the folder from `paperz_core::projects`, a `main.tex` to start
//! from and, for engines that read TTF files, the bundled Vietnamese fonts), ones generated
//! from a paper, and compiling one with the TeX found on the machine.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use paperz_core::assets;
use paperz_core::export::ExportLanguage;
use paperz_core::export::latex::{
    FIGURES_DIR, LatexExport, LatexNames, LatexOptions, latex, pdflatex_can_typeset,
};
use paperz_core::library::{self, Library, LibraryError};
use paperz_core::paths::InvalidDocId;
use paperz_core::projects::{Engine, PREVIEW_FILE, ProjectError, ProjectMeta, Projects};
use schemars::JsonSchema;
use serde::Serialize;

use crate::tex::TexInstall;
use crate::tex::compile::{BUILD_DIR, CompileError, CompileRequest, CompileStatus, compile};
use crate::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};
use crate::tex::guard::{GuardFinding, check_dir};
use crate::tex::log::LogMessage;
use crate::tex::synctex::{self, PdfSpot, SourceSpot, SyncError};

/// Creates an empty project named `name` compiled with `engine`.
pub fn new_project(
    projects: &Projects,
    name: &str,
    engine: Engine,
) -> Result<ProjectMeta, ProjectError> {
    let meta = projects.create(name, engine)?;
    let dir = projects.dir(&meta.id);
    if uses_fontspec(engine) {
        install_fonts(&dir)?;
    }
    projects.write_text(&meta.id, &meta.main_file, &template(&meta.name, engine))?;
    Ok(meta)
}

/// XeLaTeX and LuaLaTeX load the bundled TTF fonts; pdfLaTeX cannot.
fn uses_fontspec(engine: Engine) -> bool {
    matches!(engine, Engine::XeLatex | Engine::LuaLatex)
}

/// Fonts for pdfLaTeX: T1 encoding (accented Latin letters) with Latin Modern.
const PDFLATEX_FONTS: &str = "\\usepackage[T1]{fontenc}\n\\usepackage{lmodern}\n";

fn font_preamble(engine: Engine) -> &'static str {
    if uses_fontspec(engine) {
        FONTSPEC_PREAMBLE
    } else {
        PDFLATEX_FONTS
    }
}

fn template(name: &str, engine: Engine) -> String {
    let fonts = font_preamble(engine);
    format!(
        "\\documentclass[11pt]{{article}}\n\
         {fonts}\
         \\usepackage{{amsmath}}\n\
         \\usepackage{{amssymb}}\n\
         \\usepackage{{graphicx}}\n\
         \\usepackage{{hyperref}}\n\
         \n\
         \\title{{{title}}}\n\
         \\author{{}}\n\
         \\date{{}}\n\
         \n\
         \\begin{{document}}\n\
         \\maketitle\n\
         \n\
         \\section{{}}\n\
         \n\
         \\end{{document}}\n",
        title = escape(name),
    )
}

/// `text` with LaTeX's special characters written so they print as themselves.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '#' | '$' | '%' | '&' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\textasciicircum{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            _ => out.push(c),
        }
    }
    out
}

/// What the write pane shows after a compile.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ProjectCompile {
    pub status: CompileStatus,
    /// The log's messages; `file` is relative to the project folder (parts joined by `/`),
    /// or `None` when the message is about a file outside it.
    pub messages: Vec<LogMessage>,
    /// The engine's last log, whole.
    pub log: String,
    pub millis: u64,
    /// A PDF that compiled without errors is there to show: this one, or an earlier one.
    pub preview: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectCompileError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Compile(#[from] CompileError),
    /// The project is untrusted and its files do something the guard refuses.
    #[error("the source was refused: {} finding(s)", .0.len())]
    Refused(Vec<GuardFinding>),
}

/// Compiles project `id` with its engine and main file. An untrusted project is checked by
/// [`crate::tex::guard`] first and refused with what it found. Only a PDF from a compile
/// without errors becomes the preview, so a failed compile leaves the last good one in place.
pub async fn compile_project(
    projects: &Projects,
    tex: &TexInstall,
    id: &str,
    timeout: Duration,
) -> Result<ProjectCompile, ProjectCompileError> {
    let meta = projects.meta(id)?;
    let dir = projects.dir(id);
    if meta.untrusted {
        let findings = check_dir(&dir).map_err(ProjectError::Io)?;
        if !findings.is_empty() {
            return Err(ProjectCompileError::Refused(findings));
        }
    }
    let request = CompileRequest {
        project_dir: dir.clone(),
        main_file: PathBuf::from(&meta.main_file),
        engine: meta.engine,
        timeout,
        single_pass: false,
    };
    let outcome = compile(tex, &request).await?;
    if outcome.status == CompileStatus::Success
        && let Some(pdf) = &outcome.pdf
    {
        projects.save_preview(id, pdf)?;
    }
    let messages = outcome
        .messages
        .into_iter()
        .map(|m| LogMessage {
            file: m.file.as_deref().and_then(|f| project_file(f, &dir)),
            ..m
        })
        .collect();
    Ok(ProjectCompile {
        status: outcome.status,
        messages,
        log: outcome.log,
        millis: outcome.millis,
        preview: dir.join(PREVIEW_FILE).is_file(),
    })
}

/// `file` (with `/`) after the folder `dir`, comparing ASCII letters without case.
fn strip_dir_ignoring_case<'a>(file: &'a str, dir: &Path) -> Option<&'a str> {
    let dir = dir.to_string_lossy().replace('\\', "/");
    let dir = dir.trim_end_matches('/');
    let n = dir.len();
    let matches = file.len() > n
        && file.is_char_boundary(n)
        && file.as_bytes()[..n].eq_ignore_ascii_case(dir.as_bytes())
        && file.as_bytes()[n] == b'/';
    matches.then(|| &file[n + 1..])
}

/// A file name as TeX wrote it in the log (`./main.tex`, `chapters\intro.tex`, an absolute
/// path) as a path relative to `project_dir` with `/` between parts; `None` when it is
/// outside the project.
pub fn project_file(file: &str, project_dir: &Path) -> Option<String> {
    let file = file.trim().replace('\\', "/");
    let path = Path::new(&file);
    let rel = if path.is_absolute() {
        match path.strip_prefix(project_dir) {
            Ok(rel) => rel,
            // Windows names are not case-sensitive: `c:/data` is `C:\Data`.
            Err(_) if cfg!(windows) => Path::new(strip_dir_ignoring_case(&file, project_dir)?),
            Err(_) => return None,
        }
    } else {
        path
    };
    let mut parts = Vec::new();
    for part in rel.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => parts.push(name.to_str()?),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// A project made from a paper.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FromPaper {
    pub project: ProjectMeta,
    /// Units kept in English because they have no usable translation.
    pub untranslated: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum FromPaperError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
}

impl From<InvalidDocId> for FromPaperError {
    fn from(e: InvalidDocId) -> Self {
        FromPaperError::Library(e.into())
    }
}

/// Makes project `name` from paper `doc_id` in `language`: `main.tex` from
/// [`paperz_core::export::latex`], the figures copied from the paper's assets, and the
/// bundled fonts for XeLaTeX. Vietnamese and bilingual projects use XeLaTeX; English ones
/// pdfLaTeX, unless their text has characters it cannot typeset. If a step fails, the
/// project is removed again.
pub async fn project_from_paper(
    library: &Library,
    projects: &Projects,
    doc_id: &str,
    name: &str,
    language: ExportLanguage,
) -> Result<FromPaper, FromPaperError> {
    let doc = library.load_document(doc_id).await?;
    let translations = library::translations_for_doc(library.store(), doc_id).await?;
    let assets_dir = library.paths().assets_dir(doc_id)?;
    let has_asset = |a: &str| assets::locate(&assets_dir, a).is_some();
    let names = (language != ExportLanguage::Original).then(LatexNames::vietnamese);
    let generate = |engine: Engine| {
        let options = LatexOptions {
            language,
            font_preamble: font_preamble(engine).to_owned(),
            names: names.clone(),
        };
        latex(&doc, &translations, &options, has_asset)
    };
    let mut engine = if language == ExportLanguage::Original {
        Engine::PdfLatex
    } else {
        Engine::XeLatex
    };
    let mut export = generate(engine);
    if engine == Engine::PdfLatex && !pdflatex_can_typeset(&export.main_tex) {
        engine = Engine::XeLatex;
        export = generate(engine);
    }
    let name = if name.trim().is_empty() {
        doc.title.as_str()
    } else {
        name
    };
    let mut meta = projects.create(name, engine)?;
    meta.source_doc = Some(doc_id.to_owned());
    meta.source_language = Some(language);
    if let Err(e) = fill(projects, &meta, &export, &assets_dir) {
        // A half-made project would only confuse; the error says what went wrong.
        if let Err(cleanup) = projects.remove(&meta.id) {
            tracing::warn!(project = %meta.id, error = %cleanup, "could not remove a failed project");
        }
        return Err(e);
    }
    Ok(FromPaper {
        project: meta,
        untranslated: export.untranslated.len(),
    })
}

fn fill(
    projects: &Projects,
    meta: &ProjectMeta,
    export: &LatexExport,
    assets_dir: &Path,
) -> Result<(), FromPaperError> {
    projects.save_meta(meta)?;
    let dir = projects.dir(&meta.id);
    if uses_fontspec(meta.engine) {
        install_fonts(&dir)?;
    }
    if !export.figures.is_empty() {
        projects.create_dir(&meta.id, FIGURES_DIR)?;
    }
    for figure in &export.figures {
        let source = assets::locate(assets_dir, &figure.asset)
            .ok_or_else(|| ProjectError::NotFound(figure.asset.clone()))?;
        fs::copy(&source.path, dir.join(&figure.file))?;
    }
    projects.write_text(&meta.id, &meta.main_file, &export.main_tex)?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectSyncError {
    #[error(transparent)]
    Project(#[from] ProjectError),
    #[error(transparent)]
    Sync(#[from] SyncError),
}

/// The project folder and the PDF of its last compile (`.paperz/build/<main>.pdf`), or
/// `None` before one.
fn built_pdf(projects: &Projects, id: &str) -> Result<Option<(PathBuf, PathBuf)>, ProjectError> {
    let meta = projects.meta(id)?;
    let dir = projects.dir(id);
    let stem = Path::new(&meta.main_file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "main".to_owned());
    let pdf = dir.join(BUILD_DIR).join(format!("{stem}.pdf"));
    Ok(pdf.is_file().then_some((dir, pdf)))
}

/// Where line `line` of `file` is in the project's last compiled PDF.
pub async fn sync_to_pdf(
    projects: &Projects,
    tex: &TexInstall,
    id: &str,
    file: &str,
    line: u32,
) -> Result<Option<PdfSpot>, ProjectSyncError> {
    let Some((dir, pdf)) = built_pdf(projects, id)? else {
        return Ok(None);
    };
    Ok(synctex::view(tex, &dir, &pdf, file, line).await?)
}

/// Which project file and line made point (`x`, `y`) of page `page` of the last PDF.
pub async fn sync_to_source(
    projects: &Projects,
    tex: &TexInstall,
    id: &str,
    page: u32,
    x: f64,
    y: f64,
) -> Result<Option<SourceSpot>, ProjectSyncError> {
    let Some((dir, pdf)) = built_pdf(projects, id)? else {
        return Ok(None);
    };
    Ok(synctex::edit(tex, &dir, &pdf, page, x, y).await?)
}
