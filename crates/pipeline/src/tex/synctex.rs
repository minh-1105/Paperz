//! Jumps between a project's source and its PDF with the `synctex` program of the TeX
//! distribution (`synctex view`: source → PDF, `synctex edit`: PDF → source). Local
//! processes only. SyncTeX records the absolute paths TeX read, so source files are named
//! the same way.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use schemars::JsonSchema;
use serde::Serialize;

use super::TexInstall;

/// How long one `synctex` call may take.
const TIMEOUT: Duration = Duration::from_secs(15);

/// A place in the PDF, in PDF points from the page's top-left corner.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PdfSpot {
    /// From 1.
    pub page: u32,
    /// The point SyncTeX found.
    pub x: f64,
    pub y: f64,
    /// The box around it: left edge, baseline, width and height above the baseline.
    pub h: f64,
    pub v: f64,
    pub width: f64,
    pub height: f64,
}

/// A place in the source: a file of the project and a line (from 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SourceSpot {
    pub file: String,
    pub line: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("synctex is not installed")]
    Missing,
    #[error("synctex: {0}")]
    Io(#[from] std::io::Error),
}

/// The first PDF place of `synctex view` output.
pub fn parse_view(out: &str) -> Option<PdfSpot> {
    let field = |name: &str| -> Option<&str> {
        out.lines()
            .find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(':')))
            .map(str::trim)
    };
    let num = |name: &str| field(name).and_then(|v| v.parse::<f64>().ok());
    Some(PdfSpot {
        page: field("Page")?.parse().ok()?,
        x: num("x")?,
        y: num("y")?,
        h: num("h").unwrap_or(0.0),
        v: num("v").unwrap_or(0.0),
        width: num("W").unwrap_or(0.0),
        height: num("H").unwrap_or(0.0),
    })
}

/// The input file and line of `synctex edit` output.
pub fn parse_edit(out: &str) -> Option<(String, u32)> {
    let input = out.lines().find_map(|l| l.strip_prefix("Input:"))?.trim();
    let line: i64 = out
        .lines()
        .find_map(|l| l.strip_prefix("Line:"))?
        .trim()
        .parse()
        .ok()?;
    Some((input.to_owned(), u32::try_from(line.max(1)).ok()?))
}

/// The PDF place of line `line` of `file` (relative to `project_dir`, `/` between parts);
/// `None` when SyncTeX knows nothing there.
pub async fn view(
    tex: &TexInstall,
    project_dir: &Path,
    pdf: &Path,
    file: &str,
    line: u32,
) -> Result<Option<PdfSpot>, SyncError> {
    let dir = std::path::absolute(project_dir)?;
    let mut source = dir.clone();
    for part in file.split('/') {
        source.push(part);
    }
    let input = format!("{line}:0:{}", source.display());
    let output = run(tex, &dir, &["view", "-i", &input, "-o", &path_arg(pdf)]).await?;
    Ok(output.as_deref().and_then(parse_view))
}

/// The source place of point (`x`, `y`) on page `page` of the PDF; `None` when SyncTeX
/// knows nothing there or it is in a file outside the project.
pub async fn edit(
    tex: &TexInstall,
    project_dir: &Path,
    pdf: &Path,
    page: u32,
    x: f64,
    y: f64,
) -> Result<Option<SourceSpot>, SyncError> {
    let dir = std::path::absolute(project_dir)?;
    let point = format!("{page}:{x:.2}:{y:.2}:{}", path_arg(pdf));
    let output = run(tex, &dir, &["edit", "-o", &point]).await?;
    Ok(output
        .as_deref()
        .and_then(parse_edit)
        .and_then(|(input, line)| {
            crate::projects::project_file(&input, &dir).map(|file| SourceSpot { file, line })
        }))
}

fn path_arg(path: &Path) -> String {
    path.display().to_string()
}

/// Runs `synctex` with `args`; its standard output, or `None` when it failed.
async fn run(tex: &TexInstall, cwd: &Path, args: &[&str]) -> Result<Option<String>, SyncError> {
    let program: PathBuf = tex.program("synctex");
    if !program.is_file() {
        return Err(SyncError::Missing);
    }
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = match tokio::time::timeout(TIMEOUT, cmd.output()).await {
        Ok(output) => output?,
        Err(_) => return Ok(None),
    };
    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned()))
}
