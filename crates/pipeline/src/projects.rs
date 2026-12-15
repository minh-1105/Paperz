//! LaTeX projects: new ones (the folder from `paperz_core::projects`, a `main.tex` to start
//! from and, for engines that read TTF files, the bundled Vietnamese fonts), and compiling
//! one with the TeX found on the machine.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use paperz_core::projects::{Engine, PREVIEW_FILE, ProjectError, ProjectMeta, Projects};
use schemars::JsonSchema;
use serde::Serialize;

use crate::tex::TexInstall;
use crate::tex::compile::{CompileError, CompileRequest, CompileStatus, compile};
use crate::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};
use crate::tex::log::LogMessage;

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

fn template(name: &str, engine: Engine) -> String {
    let fonts = if uses_fontspec(engine) {
        FONTSPEC_PREAMBLE.to_owned()
    } else {
        "\\usepackage[T1]{fontenc}\n\\usepackage{lmodern}\n".to_owned()
    };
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
}

/// Compiles project `id` with its engine and main file. Only a PDF from a compile without
/// errors becomes the preview, so a failed compile leaves the last good one in place.
pub async fn compile_project(
    projects: &Projects,
    tex: &TexInstall,
    id: &str,
    timeout: Duration,
) -> Result<ProjectCompile, ProjectCompileError> {
    let meta = projects.meta(id)?;
    let dir = projects.dir(id);
    let request = CompileRequest {
        project_dir: dir.clone(),
        main_file: PathBuf::from(&meta.main_file),
        engine: meta.engine,
        timeout,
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

/// A file name as TeX wrote it in the log (`./main.tex`, `chapters\intro.tex`, an absolute
/// path) as a path relative to `project_dir` with `/` between parts; `None` when it is
/// outside the project.
pub fn project_file(file: &str, project_dir: &Path) -> Option<String> {
    let file = file.trim().replace('\\', "/");
    let path = Path::new(&file);
    let rel = if path.is_absolute() {
        path.strip_prefix(project_dir).ok()?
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
