//! Compiles a LaTeX project with the installed TeX, without `latexmk` (MiKTeX has no Perl).
//!
//! engine → `biber` (if a `.bcf` was written) or `bibtex` (if the `.aux` names a
//! `\bibdata`) → engine, then the engine again while the log asks for a rerun, at most
//! [`MAX_ENGINE_PASSES`] engine passes. Output goes only to the build folder ([`BUILD_DIR`]
//! unless the request names another); the user's files are never written. Every program runs in its own job object (Windows) or process group
//! (Unix), so a timeout, or dropping the compile future, kills the whole tree, including
//! children such as `xdvipdfmx`. One timeout covers the whole compile.
//!
//! Tectonic ([`Distribution::Tectonic`]) is one run instead: it runs BibTeX and the reruns
//! itself. It may fetch TeX files the first time a project needs them, so its timeout is
//! at least [`TECTONIC_MIN_TIMEOUT`].

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use schemars::JsonSchema;
use serde::Serialize;
use tokio::time::Instant as TokioInstant;

use paperz_core::projects::SKIPPED_DIRS;

use super::args::{engine_args, engine_env, tectonic_args};
use super::discover::{Distribution, Engine, TECTONIC, TexInstall};
use super::log::{LogMessage, Severity, needs_rerun, parse_log};

/// Where a compile writes its output, relative to the project folder.
pub const BUILD_DIR: &str = ".paperz/build";

/// The most subfolders a compile mirrors into its build folder.
const MAX_MIRRORED: usize = 2000;

/// The most engine passes one compile runs.
pub const MAX_ENGINE_PASSES: u8 = 4;

/// The shortest timeout of a Tectonic compile: the first compile of a paper can spend
/// minutes fetching the TeX files it needs (one LoRA paper took 4.5 minutes).
pub const TECTONIC_MIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// What to compile.
#[derive(Debug, Clone)]
pub struct CompileRequest {
    pub project_dir: PathBuf,
    /// Where the output goes; `None` is [`BUILD_DIR`] in `project_dir`. A project opened
    /// from a folder on the machine builds in the app's data instead.
    pub build_dir: Option<PathBuf>,
    /// The main `.tex` file, relative to `project_dir`.
    pub main_file: PathBuf,
    pub engine: Engine,
    /// For the whole compile, every pass and bibliography run together.
    pub timeout: Duration,
    /// Run the engine once, without bibliography or reruns: enough to see whether the
    /// source has errors (used by [`super::bisect`]).
    pub single_pass: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CompileStatus {
    Success,
    Failed,
    TimedOut,
}

/// The result of a compile that ran. `log` is the engine's last `.log`.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CompileOutcome {
    pub status: CompileStatus,
    pub pdf: Option<PathBuf>,
    pub synctex: Option<PathBuf>,
    pub messages: Vec<LogMessage>,
    pub log: String,
    pub engine_passes: u8,
    /// Program names in the order they ran.
    pub ran: Vec<String>,
    pub millis: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum CompileError {
    #[error("main file not found: {0}")]
    MainMissing(PathBuf),
    #[error("{0} is not installed")]
    ToolMissing(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Compiles the project. An `Err` means the compile could not start or a program is
/// missing; a compile that ran but failed or timed out is an `Ok` with that status.
pub async fn compile(
    tex: &TexInstall,
    req: &CompileRequest,
) -> Result<CompileOutcome, CompileError> {
    let started = Instant::now();
    let main = checked_main(req)?;
    let stem = main
        .file_stem()
        .map(OsStr::to_owned)
        .ok_or_else(|| CompileError::MainMissing(req.main_file.clone()))?;
    let engine = req.engine.program();
    if !tex.has(engine) {
        return Err(CompileError::ToolMissing(engine.to_owned()));
    }

    let build = req
        .build_dir
        .clone()
        .unwrap_or_else(|| req.project_dir.join(BUILD_DIR));
    fs::create_dir_all(&build)?;
    mirror_folders(&req.project_dir, &build)?;
    // A log or `.bcf` left by an earlier compile would be read as this one's: old errors,
    // or Biber run for a project that no longer uses biblatex. The last PDF is kept, so
    // the preview has something to show while this compile runs.
    for ext in [".log", ".bcf"] {
        let mut name = stem.clone();
        name.push(ext);
        match fs::remove_file(build.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }

    let mut run = Run {
        tex,
        req,
        main: &main,
        build: &build,
        stem: &stem,
        deadline: TokioInstant::now()
            + if tex.distribution == Distribution::Tectonic {
                req.timeout.max(TECTONIC_MIN_TIMEOUT)
            } else {
                req.timeout
            },
        ran: Vec::new(),
        engine_passes: 0,
    };
    let status = if tex.distribution == Distribution::Tectonic {
        run.tectonic().await?
    } else {
        run.passes().await?
    };
    let (ran, engine_passes) = (run.ran, run.engine_passes);

    let file = |ext: &str| {
        let mut name = stem.clone();
        name.push(ext);
        build.join(name)
    };
    let log = fs::read(file(".log"))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let messages = parse_log(&log);
    let pdf = Some(file(".pdf")).filter(|p| p.is_file());
    let synctex = Some(file(".synctex.gz")).filter(|p| p.is_file());
    let status = match status {
        Ended::TimedOut => CompileStatus::TimedOut,
        Ended::Engine(code) if code.success() && pdf.is_some() && !has_error(&messages) => {
            CompileStatus::Success
        }
        Ended::Engine(_) => CompileStatus::Failed,
    };
    tracing::debug!(?status, engine_passes, ?ran, "compile finished");
    Ok(CompileOutcome {
        status,
        pdf,
        synctex,
        messages,
        log,
        engine_passes,
        ran,
        millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

/// How the pass loop ended: the last engine exit status, or the timeout.
enum Ended {
    Engine(ExitStatus),
    TimedOut,
}

struct Run<'a> {
    tex: &'a TexInstall,
    req: &'a CompileRequest,
    main: &'a Path,
    build: &'a Path,
    stem: &'a OsStr,
    deadline: TokioInstant,
    ran: Vec<String>,
    engine_passes: u8,
}

impl Run<'_> {
    async fn passes(&mut self) -> Result<Ended, CompileError> {
        let mut status = match self.engine_pass().await? {
            Some(s) => s,
            None => return Ok(Ended::TimedOut),
        };
        if self.log_has_error() || self.req.single_pass {
            return Ok(Ended::Engine(status));
        }
        let bibliography_ran = match self.bibliography().await? {
            Some(ran) => ran,
            None => return Ok(Ended::TimedOut),
        };
        if bibliography_ran {
            status = match self.engine_pass().await? {
                Some(s) => s,
                None => return Ok(Ended::TimedOut),
            };
            if self.log_has_error() {
                return Ok(Ended::Engine(status));
            }
        }
        while self.engine_passes < MAX_ENGINE_PASSES && needs_rerun(&self.read_log()) {
            status = match self.engine_pass().await? {
                Some(s) => s,
                None => return Ok(Ended::TimedOut),
            };
            if self.log_has_error() {
                break;
            }
        }
        Ok(Ended::Engine(status))
    }

    /// The one Tectonic run: TeX, BibTeX if needed, and the reruns.
    async fn tectonic(&mut self) -> Result<Ended, CompileError> {
        self.engine_passes += 1;
        self.ran.push(TECTONIC.to_owned());
        let env: Vec<(OsString, OsString)> = self
            .tex
            .cache_dir
            .iter()
            .map(|dir| ("TECTONIC_CACHE_DIR".into(), dir.as_os_str().to_owned()))
            .collect();
        let status = run_program(
            &self.tex.program(TECTONIC),
            &tectonic_args(self.build, self.main, self.req.single_pass),
            &self.req.project_dir,
            &env,
            self.deadline,
        )
        .await?;
        Ok(status.map_or(Ended::TimedOut, Ended::Engine))
    }

    /// One engine pass; `None` when the deadline passed.
    async fn engine_pass(&mut self) -> Result<Option<ExitStatus>, CompileError> {
        let dist = self.tex.distribution;
        let program = self.req.engine.program();
        self.engine_passes += 1;
        self.ran.push(program.to_owned());
        run_program(
            &self.tex.program(program),
            &engine_args(dist, self.build, self.main),
            &self.req.project_dir,
            &engine_env(dist),
            self.deadline,
        )
        .await
    }

    /// Runs Biber or BibTeX if the first pass asked for one: `Some(true)` when one ran,
    /// `Some(false)` when none was needed, `None` when the deadline passed.
    async fn bibliography(&mut self) -> Result<Option<bool>, CompileError> {
        let project = self.req.project_dir.as_os_str();
        if self.with_ext(".bcf").is_file() {
            let biber = self.tool("biber")?;
            let args: Vec<OsString> = vec![
                "--input-directory".into(),
                project.to_owned(),
                "--output-directory".into(),
                self.build.as_os_str().to_owned(),
                self.stem.to_owned(),
            ];
            self.ran.push("biber".to_owned());
            return Ok(run_program(&biber, &args, self.build, &[], self.deadline)
                .await?
                .map(|status| log_tool_status("biber", status)));
        }
        let aux = fs::read(self.with_ext(".aux")).unwrap_or_default();
        if !String::from_utf8_lossy(&aux).contains("\\bibdata{") {
            return Ok(Some(false));
        }
        let bibtex = self.tool("bibtex")?;
        let mut args: Vec<OsString> = Vec::new();
        if self.tex.distribution == Distribution::Miktex {
            let mut include = OsString::from("-include-directory=");
            include.push(project);
            args.push(include);
        }
        args.push(self.stem.to_owned());
        let mut bibinputs = project.to_owned();
        bibinputs.push(if cfg!(windows) { ";" } else { ":" });
        let env = [(OsString::from("BIBINPUTS"), bibinputs)];
        self.ran.push("bibtex".to_owned());
        Ok(run_program(&bibtex, &args, self.build, &env, self.deadline)
            .await?
            .map(|status| log_tool_status("bibtex", status)))
    }

    fn tool(&self, name: &str) -> Result<PathBuf, CompileError> {
        if self.tex.has(name) {
            Ok(self.tex.program(name))
        } else {
            Err(CompileError::ToolMissing(name.to_owned()))
        }
    }

    fn with_ext(&self, ext: &str) -> PathBuf {
        let mut name = self.stem.to_owned();
        name.push(ext);
        self.build.join(name)
    }

    fn read_log(&self) -> String {
        fs::read(self.with_ext(".log"))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    }

    fn log_has_error(&self) -> bool {
        has_error(&parse_log(&self.read_log()))
    }
}

fn has_error(messages: &[LogMessage]) -> bool {
    messages.iter().any(|m| m.severity == Severity::Error)
}

/// A bibliography tool that fails does not stop the compile: the next engine pass reports
/// the missing references, and the tool's own `.blg` has the details.
fn log_tool_status(tool: &str, status: ExitStatus) -> bool {
    if !status.success() {
        tracing::debug!(tool, ?status, "bibliography tool failed");
    }
    true
}

/// The main file, checked: relative, inside the project, and existing.
fn checked_main(req: &CompileRequest) -> Result<PathBuf, CompileError> {
    let main = &req.main_file;
    let inside = main
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside || !req.project_dir.join(main).is_file() {
        return Err(CompileError::MainMissing(main.clone()));
    }
    Ok(main.clone())
}

/// Creates in `build` every subfolder of `project` (except `.paperz` and the folders the
/// file tree skips), so TeX can write the `.aux` of `\include`d files that live in
/// subfolders; at most [`MAX_MIRRORED`], for a main file in a big folder.
fn mirror_folders(project: &Path, build: &Path) -> io::Result<()> {
    let mut stack = vec![PathBuf::new()];
    let mut made = 0;
    while let Some(rel) = stack.pop() {
        for entry in fs::read_dir(project.join(&rel))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            if rel.as_os_str().is_empty() && name == ".paperz" {
                continue;
            }
            if SKIPPED_DIRS.iter().any(|skip| name == *skip) {
                continue;
            }
            if made >= MAX_MIRRORED {
                return Ok(());
            }
            made += 1;
            let child = rel.join(&name);
            fs::create_dir_all(build.join(&child))?;
            stack.push(child);
        }
    }
    Ok(())
}

/// A running program; dropping it kills its whole tree.
struct Running(Box<dyn ChildWrapper>);

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.start_kill();
        }
    }
}

/// Runs one program to its end, or until `deadline` (then kills its tree and returns
/// `None`). Each argument is passed as is; nothing goes through a shell.
async fn run_program(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    env: &[(OsString, OsString)],
    deadline: TokioInstant,
) -> Result<Option<ExitStatus>, CompileError> {
    let mut cmd = CommandWrap::with_new(program, |c| {
        c.args(args)
            .current_dir(cwd)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    });
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.wrap(process_wrap::tokio::JobObject);
        cmd.wrap(process_wrap::tokio::CreationFlags(CREATE_NO_WINDOW));
    }
    #[cfg(unix)]
    cmd.wrap(process_wrap::tokio::ProcessGroup::leader());
    cmd.wrap(KillOnDrop);

    let mut child = Running(cmd.spawn()?);
    match tokio::time::timeout_at(deadline, child.0.wait()).await {
        Ok(status) => Ok(Some(status?)),
        Err(_) => {
            tracing::debug!(program = %program.display(), "compile timed out, killing");
            let _ = Box::into_pin(child.0.kill()).await;
            Ok(None)
        }
    }
}
