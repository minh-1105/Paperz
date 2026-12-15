//! Finds the TeX distribution installed on the machine (MiKTeX or TeX Live).
//!
//! A GUI app does not always get the user's shell `PATH`, so besides `PATH` the usual
//! install folders of each distribution are tried. A folder counts when `pdflatex` is in it
//! and its `--version` output names the distribution.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How long `pdflatex --version` may take. MiKTeX's first run can be slow.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// A TeX engine. The program names are `pdflatex`, `xelatex` and `lualatex`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    PdfLatex,
    XeLatex,
    LuaLatex,
}

impl Engine {
    /// The engine's program name, without `.exe`.
    pub fn program(self) -> &'static str {
        match self {
            Engine::PdfLatex => "pdflatex",
            Engine::XeLatex => "xelatex",
            Engine::LuaLatex => "lualatex",
        }
    }
}

/// The TeX distribution; their engines take different flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    Miktex,
    TexLive,
}

/// An installed TeX: the folder of its programs, which distribution, and its version
/// (`25.12` for MiKTeX, the year for TeX Live).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TexInstall {
    pub bin_dir: PathBuf,
    pub distribution: Distribution,
    pub version: String,
}

impl TexInstall {
    /// The path of a program of this install (`.exe` added on Windows).
    pub fn program(&self, name: &str) -> PathBuf {
        program_in(&self.bin_dir, name)
    }

    /// Whether the program is in this install's folder.
    pub fn has(&self, name: &str) -> bool {
        self.program(name).is_file()
    }
}

fn program_in(dir: &Path, name: &str) -> PathBuf {
    let mut file = name.to_owned();
    if cfg!(windows) {
        file.push_str(".exe");
    }
    dir.join(file)
}

/// The folders to look for TeX in, in order: every `PATH` entry, then the usual install
/// folders of this OS. Duplicates are removed; the first occurrence keeps its place.
pub fn candidate_dirs(
    path_var: Option<&OsStr>,
    home: Option<&Path>,
    local_app_data: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path_var
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();

    if cfg!(windows) {
        if let Some(lad) = local_app_data {
            dirs.push(lad.join(r"Programs\MiKTeX\miktex\bin\x64"));
        }
        dirs.push(PathBuf::from(r"C:\Program Files\MiKTeX\miktex\bin\x64"));
        dirs.extend(
            tex_live_years(Path::new(r"C:\texlive"))
                .into_iter()
                .map(|year| year.join(r"bin\windows")),
        );
    } else if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/Library/TeX/texbin"));
        if let Some(home) = home {
            dirs.push(home.join("bin"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/bin"));
        dirs.extend(
            tex_live_years(Path::new("/usr/local/texlive"))
                .into_iter()
                .map(|year| year.join("bin/x86_64-linux")),
        );
        if let Some(home) = home {
            dirs.push(home.join("bin"));
        }
    }

    let mut seen = HashSet::new();
    dirs.retain(|d| !d.as_os_str().is_empty() && seen.insert(d.clone()));
    dirs
}

/// `<root>/<year>` folders of TeX Live, newest year first.
fn tex_live_years(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut years: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let year = e.file_name().to_str()?.parse::<u32>().ok()?;
            Some((year, e.path()))
        })
        .collect();
    years.sort_by_key(|(year, _)| std::cmp::Reverse(*year));
    years.into_iter().map(|(_, p)| p).collect()
}

/// Reads the distribution and its version from an engine's `--version` output.
pub fn parse_version(output: &str) -> Option<(Distribution, String)> {
    if let Some(v) = version_after(output, "(MiKTeX ") {
        return Some((Distribution::Miktex, v));
    }
    if let Some(v) = version_after(output, "(TeX Live ") {
        return Some((Distribution::TexLive, v));
    }
    None
}

fn version_after(output: &str, marker: &str) -> Option<String> {
    let start = output.find(marker)? + marker.len();
    let rest = &output[start..];
    let version: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.')
        .collect();
    (!version.is_empty()).then_some(version)
}

/// Finds TeX on this machine, from `PATH` and the usual install folders.
pub async fn discover() -> Option<TexInstall> {
    let path = std::env::var_os("PATH");
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let lad = std::env::var_os("LOCALAPPDATA");
    let dirs = candidate_dirs(
        path.as_deref(),
        home.as_deref().map(Path::new),
        lad.as_deref().map(Path::new),
    );
    discover_in(&dirs).await
}

/// The first of `dirs` that has `pdflatex` with a `--version` this module can read.
pub async fn discover_in(dirs: &[PathBuf]) -> Option<TexInstall> {
    for dir in dirs {
        let pdflatex = program_in(dir, "pdflatex");
        if !pdflatex.is_file() {
            continue;
        }
        match version_output(&pdflatex).await {
            Some(out) => {
                if let Some((distribution, version)) = parse_version(&out) {
                    tracing::debug!(dir = %dir.display(), ?distribution, %version, "found TeX");
                    return Some(TexInstall {
                        bin_dir: dir.clone(),
                        distribution,
                        version,
                    });
                }
                tracing::debug!(dir = %dir.display(), "pdflatex --version not recognised");
            }
            None => tracing::debug!(dir = %dir.display(), "pdflatex --version failed"),
        }
    }
    None
}

async fn version_output(program: &Path) -> Option<String> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    super::hide_console(&mut cmd);
    let output = tokio::time::timeout(VERSION_TIMEOUT, cmd.output())
        .await
        .ok()?
        .ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}
