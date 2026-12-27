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
use crate::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts, install_missing_fonts};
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

/// A `.tex` file on the machine, opened as a project ([`open_tex_file`], [`new_tex_file`]).
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct OpenedTex {
    pub project: ProjectMeta,
    /// The file to show, relative to the project's folder (`/` between parts).
    pub file: String,
}

/// Opens the `.tex` file at `path` where it is: its folder becomes a project whose files are
/// read and written in place ([`Projects::open_folder`]). The file is compiled when it has a
/// `\documentclass`; otherwise (a chapter) the folder's main file is, if one is found. A
/// folder open already gives its project. A new project's engine comes from the main file:
/// a `% !TEX program =` line, else XeLaTeX for `fontspec` and LuaLaTeX for Lua code, else
/// pdfLaTeX.
pub fn open_tex_file(projects: &Projects, path: &Path) -> Result<OpenedTex, ProjectError> {
    let shown = path.display().to_string();
    if !path.is_file() {
        return Err(ProjectError::NotFound(shown));
    }
    let folder = path
        .parent()
        .ok_or_else(|| ProjectError::InvalidPath(shown.clone()))?;
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ProjectError::InvalidPath(shown.clone()))?
        .to_owned();
    let text = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
    let main = if is_root_file(&text(&file)) {
        file.clone()
    } else {
        root_file_in(folder).unwrap_or_else(|| file.clone())
    };
    let engine = engine_of(&text(&main));
    let project = projects.open_folder(folder, &main, engine, None)?;
    Ok(OpenedTex { project, file })
}

/// Writes a new `.tex` at `path` (refused when the file exists) from the same start as an
/// empty project, with the bundled fonts in `fonts/` beside it for XeLaTeX and LuaLaTeX
/// (only the ones missing there), then opens it as [`open_tex_file`] does.
pub fn new_tex_file(
    projects: &Projects,
    path: &Path,
    engine: Engine,
) -> Result<OpenedTex, ProjectError> {
    let shown = path.display().to_string();
    let folder = path
        .parent()
        .filter(|f| f.is_dir())
        .ok_or_else(|| ProjectError::NotFound(shown.clone()))?;
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ProjectError::InvalidPath(shown.clone()))?
        .to_owned();
    if !file.to_ascii_lowercase().ends_with(".tex") {
        return Err(ProjectError::InvalidPath(shown));
    }
    let title = file[..file.len() - 4].to_owned();
    {
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => ProjectError::Exists(shown.clone()),
                _ => e.into(),
            })?;
        io::Write::write_all(&mut out, template(&title, engine).as_bytes())?;
    }
    if uses_fontspec(engine) {
        install_missing_fonts(folder)?;
    }
    let project = projects.open_folder(folder, &file, engine, None)?;
    Ok(OpenedTex { project, file })
}

/// `text` without `%` comments, line by line (`\%` is kept).
pub(crate) fn uncommented(text: &str) -> String {
    text.lines()
        .map(|line| {
            let mut prev = '\0';
            for (i, c) in line.char_indices() {
                if c == '%' && prev != '\\' {
                    return &line[..i];
                }
                prev = c;
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A file TeX can compile on its own: it has a `\documentclass` outside comments.
pub(crate) fn is_root_file(text: &str) -> bool {
    uncommented(text).contains("\\documentclass")
}

/// The main file among the `.tex` files directly in `folder`: `main.tex` when it is one, else
/// the first by name with a `\documentclass`.
fn root_file_in(folder: &Path) -> Option<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| n.to_ascii_lowercase().ends_with(".tex"))
        .collect();
    names.sort_by_key(|n| (!n.eq_ignore_ascii_case("main.tex"), n.to_lowercase()));
    names
        .into_iter()
        .find(|n| fs::read_to_string(folder.join(n)).is_ok_and(|t| is_root_file(&t)))
}

/// The engine a main file asks for (see [`open_tex_file`]).
pub(crate) fn engine_of(text: &str) -> Engine {
    for line in text.lines().take(20) {
        let line = line.trim_start();
        let Some(rest) = line.strip_prefix('%') else {
            continue;
        };
        let rest = rest.trim_start().to_ascii_lowercase();
        if let Some(program) = rest
            .strip_prefix("!tex")
            .and_then(|r| r.trim_start().strip_prefix("program"))
            .and_then(|r| r.trim_start().strip_prefix('='))
        {
            match program.trim() {
                "xelatex" => return Engine::XeLatex,
                "lualatex" => return Engine::LuaLatex,
                "pdflatex" => return Engine::PdfLatex,
                _ => {}
            }
        }
    }
    let code = uncommented(text);
    if ["\\directlua", "luacode", "luaotfload"]
        .iter()
        .any(|w| code.contains(w))
    {
        Engine::LuaLatex
    } else if [
        "fontspec",
        "polyglossia",
        "\\setmainfont",
        "xeCJK",
        "unicode-math",
    ]
    .iter()
    .any(|w| code.contains(w))
    {
        Engine::XeLatex
    } else {
        Engine::PdfLatex
    }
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
    let dir = projects.files_dir(id)?;
    let home = projects.dir(id);
    if meta.untrusted {
        let findings = check_dir(&dir).map_err(ProjectError::Io)?;
        if !findings.is_empty() {
            return Err(ProjectCompileError::Refused(findings));
        }
    }
    let request = CompileRequest {
        project_dir: dir.clone(),
        build_dir: Some(home.join(BUILD_DIR)),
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
        preview: home.join(PREVIEW_FILE).is_file(),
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

/// The folder of the project's files and the PDF of its last compile
/// (`.paperz/build/<main>.pdf` in the project's own folder), or `None` before one.
fn built_pdf(projects: &Projects, id: &str) -> Result<Option<(PathBuf, PathBuf)>, ProjectError> {
    let meta = projects.meta(id)?;
    let dir = projects.files_dir(id)?;
    let stem = Path::new(&meta.main_file)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "main".to_owned());
    let pdf = projects.dir(id).join(BUILD_DIR).join(format!("{stem}.pdf"));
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
