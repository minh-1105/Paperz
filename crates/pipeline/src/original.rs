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
//!
//! The original of a pair project is on the machine ([`OriginalPdf::Disk`]) and only ever
//! read. Its folder is copied to `.paperz/disk-original/src/` and compiled into
//! `.paperz/disk-original/`, a build that stays, and is what shows, until the original
//! changes. Without a current build its own PDF shows when the user chose that. Jumps from
//! source to PDF ([`sync_original`]) go into whichever shows.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use paperz_core::export::overlay::ORIGINAL_PDF;
use paperz_core::latex::inplace::{InPlaceOptions, translate_in_place};
use paperz_core::latex::{DirSource, LatexError};
use paperz_core::library::{Library, LibraryError};
use paperz_core::paths::InvalidDocId;
use paperz_core::projects::{
    DiskOriginal, Engine, OriginalPdf, ProjectError, ProjectMeta, Projects,
};
use paperz_core::schema::Document;
use serde::{Deserialize, Serialize};

use crate::projects::engine_of;
use crate::source_project::{PDFTEX_SHIM, copy_dir, main_file, rel_path};
use crate::tex::TexInstall;
use crate::tex::compat::{TRANSPARENT, adapt_dir, for_xelatex};
use crate::tex::compile::{CompileError, CompileRequest, CompileStatus, compile};
use crate::tex::guard::{GuardFinding, check_dir};
use crate::tex::synctex::{self, PdfSpot, SyncError};

/// Where the original is compiled, relative to the project folder.
const WORK_DIR: &str = ".paperz/original";
/// Where an original on disk is built and its build kept, relative to the project folder.
const DISK_DIR: &str = ".paperz/disk-original";
/// The copy of the original's folder, in [`DISK_DIR`].
const DISK_SOURCE: &str = "src";
/// The [`Stamp`] of the last successful build, in [`DISK_DIR`].
const STAMP_FILE: &str = "stamp.json";
/// The files whose change makes the original be built again.
const STAMPED: [&str; 5] = ["tex", "bib", "sty", "cls", "bst"];
/// The most files a [`Stamp`] is made of.
const MAX_STAMPED: usize = 2000;
/// The most of an original's folder copied to build it.
const MAX_COPIED: Caps = Caps {
    files: MAX_STAMPED,
    bytes: 200 * 1024 * 1024,
};

/// How much of a folder may be copied.
#[derive(Debug, Clone, Copy)]
struct Caps {
    files: usize,
    bytes: u64,
}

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
    #[error("the original is no longer at {0}")]
    OriginalMissing(String),
    #[error("the original's folder is too large to copy and build")]
    TooLarge,
    #[error(transparent)]
    Sync(#[from] SyncError),
}

impl From<InvalidDocId> for OriginalError {
    fn from(e: InvalidDocId) -> Self {
        OriginalError::Library(e.into())
    }
}

/// The PDF of the untranslated paper of project `id`, compiled now if it was not yet (or,
/// for an original on disk, if it changed since).
pub async fn original_pdf(
    library: &Library,
    projects: &Projects,
    tex: Option<&TexInstall>,
    id: &str,
    timeout: Duration,
) -> Result<Vec<u8>, OriginalError> {
    let meta = projects.meta(id)?;
    if meta.original_pdf == Some(OriginalPdf::Disk) {
        let original = disk_original(&meta)?;
        return match shown_disk_pdf(projects, &meta, original).await? {
            Some((_, pdf)) => Ok(fs::read(pdf)?),
            None => build_disk(projects, tex, &meta, original, timeout).await,
        };
    }
    let (Some(kind), Some(doc_id)) = (meta.original_pdf, meta.source_doc.as_deref()) else {
        return Err(OriginalError::NotFromLayout);
    };
    match kind {
        // Handled above: a project with an original on disk has no paper in the library.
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

/// Builds the original on disk of pair project `id` again, changed or not, and returns that
/// build (never the original's own PDF), which then shows until the original changes.
pub async fn rebuild_original(
    projects: &Projects,
    tex: Option<&TexInstall>,
    id: &str,
    timeout: Duration,
) -> Result<Vec<u8>, OriginalError> {
    let meta = projects.meta(id)?;
    let original = disk_original(&meta)?;
    build_disk(projects, tex, &meta, original, timeout).await
}

/// The PDF place of line `line` of the original's main file, in the PDF [`original_pdf`]
/// shows; `None` when that has no SyncTeX data or knows nothing there.
pub async fn sync_original(
    projects: &Projects,
    tex: &TexInstall,
    id: &str,
    line: u32,
) -> Result<Option<PdfSpot>, OriginalError> {
    let meta = projects.meta(id)?;
    let original = disk_original(&meta)?;
    let Some(main) = Path::new(&original.tex).file_name() else {
        return Err(OriginalError::OriginalMissing(original.tex.clone()));
    };
    let Some((folder, pdf)) = shown_disk_pdf(projects, &meta, original).await? else {
        return Ok(None);
    };
    if !pdf.with_extension("synctex.gz").is_file() {
        return Ok(None);
    }
    Ok(synctex::view(tex, &folder, &pdf, &main.to_string_lossy(), line).await?)
}

/// The original on disk of `meta`, its `.tex` still there.
fn disk_original(meta: &ProjectMeta) -> Result<&DiskOriginal, OriginalError> {
    let original = match (meta.original_pdf, &meta.disk_original) {
        (Some(OriginalPdf::Disk), Some(original)) => original,
        _ => return Err(OriginalError::NotFromLayout),
    };
    if !Path::new(&original.tex).is_file() {
        return Err(OriginalError::OriginalMissing(original.tex.clone()));
    }
    Ok(original)
}

/// The PDF that shows for the original on disk of `meta`, after the folder its source was
/// compiled in: the build in [`DISK_DIR`] while its stamp is current, else the original's
/// own PDF when the project uses that (`<stem>.pdf` beside it, made since pairing or not,
/// else the one recorded); `None` when it is to be built. Needs no TeX.
async fn shown_disk_pdf(
    projects: &Projects,
    meta: &ProjectMeta,
    original: &DiskOriginal,
) -> Result<Option<(PathBuf, PathBuf)>, OriginalError> {
    let source = Path::new(&original.tex);
    let work = disk_dir(projects, &meta.id)?;
    let built = work.join(pdf_name(source));
    let kept: Option<Stamp> = fs::read(work.join(STAMP_FILE))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok());
    if let Some(kept) = kept
        && built.is_file()
    {
        let (source, skip) = (source.to_path_buf(), skipped(meta, source));
        if kept == blocking(move || stamp(&source, &skip)).await?? {
            return Ok(Some((work.join(DISK_SOURCE), built)));
        }
    }
    if !meta.use_existing_pdf {
        return Ok(None);
    }
    let own = std::iter::once(source.with_extension("pdf"))
        .chain(original.pdf.as_ref().map(PathBuf::from))
        .find(|pdf| pdf.is_file());
    Ok(own
        .zip(source.parent())
        .map(|(pdf, dir)| (dir.to_path_buf(), pdf)))
}

/// The absolute [`DISK_DIR`] of project `id`: TeX runs in a folder inside it.
fn disk_dir(projects: &Projects, id: &str) -> io::Result<PathBuf> {
    std::path::absolute(rel_path(&projects.dir(id), DISK_DIR))
}

/// The PDF TeX makes of `tex`.
fn pdf_name(tex: &Path) -> PathBuf {
    let mut name = tex.file_stem().unwrap_or_default().to_os_string();
    name.push(".pdf");
    PathBuf::from(name)
}

/// The state of an original's folder: any change to a file TeX reads shows in it.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    /// The original's main file: one folder can hold more than one.
    tex: String,
    /// Of the newest file, in milliseconds since 1970.
    newest: u64,
    /// Of all files together, in bytes.
    size: u64,
}

fn stamp(source: &Path, skip: &[PathBuf]) -> io::Result<Stamp> {
    let mut made = Stamp {
        tex: source.display().to_string(),
        ..Stamp::default()
    };
    let mut left = MAX_STAMPED;
    // A file has a parent.
    let folder = source.parent().unwrap_or(source);
    walk_original(folder, skip, &mut |path, is_dir| {
        let stamped = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| STAMPED.iter().any(|s| e.eq_ignore_ascii_case(s)));
        if !stamped || is_dir || left == 0 {
            return Ok(());
        }
        left -= 1;
        // Left out, as an unreadable folder is.
        let Ok(meta) = fs::metadata(path) else {
            return Ok(());
        };
        let Ok(modified) = meta.modified() else {
            return Ok(());
        };
        let modified = modified.duration_since(UNIX_EPOCH);
        let millis = modified.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        made.newest = made.newest.max(millis);
        made.size = made.size.saturating_add(meta.len());
        Ok(())
    })?;
    Ok(made)
}

/// What in the folder of `source`, the original's main file, is the translation's: its
/// main file, and its folder when that is one of its own.
fn skipped(meta: &ProjectMeta, source: &Path) -> Vec<PathBuf> {
    let Some(folder) = meta.folder.as_deref().map(Path::new) else {
        return Vec::new();
    };
    let mut skip = vec![folder.to_path_buf(), rel_path(folder, &meta.main_file)];
    skip.retain(|path| path != source);
    skip
}

/// Visits the files and folders of an original's folder, by name, a folder before what is
/// in it, with whether it is a folder. Names starting with `.`, links, the paths in `skip`
/// and what cannot be read (a subfolder without access) are left out.
fn walk_original(
    folder: &Path,
    skip: &[PathBuf],
    visit: &mut impl FnMut(&Path, bool) -> io::Result<()>,
) -> io::Result<()> {
    walk_in(folder, skip, visit, true)
}

fn walk_in(
    folder: &Path,
    skip: &[PathBuf],
    visit: &mut impl FnMut(&Path, bool) -> io::Result<()>,
    top: bool,
) -> io::Result<()> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if !top => {
            tracing::warn!(folder = %folder.display(), %error, "left out a folder of the original");
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.')
            || !(kind.is_dir() || kind.is_file())
            || skip.contains(&path)
        {
            continue;
        }
        visit(&path, kind.is_dir())?;
        if kind.is_dir() {
            walk_in(&path, skip, visit, false)?;
        }
    }
    Ok(())
}

/// Copies `folder`, the original's (less `skip`), to [`DISK_SOURCE`] in `work`, after
/// removing all of `work`; returns that copy. A folder of more than `caps`
/// is [`OriginalError::TooLarge`], and then `work` is left as it was.
fn copy_original(
    folder: &Path,
    skip: &[PathBuf],
    work: &Path,
    caps: Caps,
) -> Result<PathBuf, OriginalError> {
    let mut found: Vec<(PathBuf, bool)> = Vec::new();
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut over = false;
    let walked = walk_original(folder, skip, &mut |path, is_dir| {
        if !is_dir {
            files += 1;
            bytes = bytes.saturating_add(fs::metadata(path).map_or(0, |m| m.len()));
            if files > caps.files || bytes > caps.bytes {
                over = true;
                return Err(io::Error::other("over the caps"));
            }
        }
        found.push((path.to_path_buf(), is_dir));
        Ok(())
    });
    if over {
        return Err(OriginalError::TooLarge);
    }
    walked?;
    // All of it: the stamp says nothing of another original's PDF left here.
    remove_dir(work)?;
    let copy = work.join(DISK_SOURCE);
    fs::create_dir_all(&copy)?;
    for (path, is_dir) in found {
        // Every visited path is under `folder`.
        let target = copy.join(path.strip_prefix(folder).map_err(io::Error::other)?);
        if is_dir {
            fs::create_dir_all(target)?;
        } else if let Err(error) = fs::copy(&path, target) {
            if error.kind() != io::ErrorKind::PermissionDenied {
                return Err(error.into());
            }
            tracing::warn!(file = %path.display(), %error, "left out a file of the original");
        }
    }
    Ok(copy)
}

/// Runs `work`, which reads or writes files, away from the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, OriginalError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| OriginalError::Io(io::Error::other(e)))
}

/// Builds the original in [`DISK_DIR`], in place of what was there.
async fn build_disk(
    projects: &Projects,
    tex: Option<&TexInstall>,
    meta: &ProjectMeta,
    original: &DiskOriginal,
    timeout: Duration,
) -> Result<Vec<u8>, OriginalError> {
    let source = Path::new(&original.tex);
    let missing = || OriginalError::OriginalMissing(original.tex.clone());
    let folder = source.parent().ok_or_else(missing)?;
    let main = source.file_name().ok_or_else(missing)?;
    // The translation, when it is inside the original's folder, is no part of it.
    let skip = skipped(meta, source);
    let work = disk_dir(projects, &meta.id)?;
    let stamp_file = work.join(STAMP_FILE);
    // Taken before the copy, so a change made while TeX runs is built next time.
    let now = {
        let (source, skip) = (source.to_path_buf(), skip.clone());
        blocking(move || stamp(&source, &skip)).await??
    };
    let tex = tex.ok_or(OriginalError::NoTex)?;
    let (folder, work_dir) = (folder.to_path_buf(), work.clone());
    let (copy, findings) = blocking(move || -> Result<_, OriginalError> {
        let copy = copy_original(&folder, &skip, &work_dir, MAX_COPIED)?;
        let findings = check_dir(&copy)?;
        Ok((copy, findings))
    })
    .await??;
    if !findings.is_empty() {
        return Err(OriginalError::Refused(findings));
    }
    let request = CompileRequest {
        project_dir: copy,
        build_dir: Some(work),
        main_file: PathBuf::from(main),
        engine: engine_of(&String::from_utf8_lossy(&fs::read(source)?)),
        timeout,
        single_pass: false,
    };
    let outcome = compile(tex, &request).await?;
    let made = match outcome.status {
        CompileStatus::Success => outcome.pdf.ok_or(OriginalError::DoesNotCompile)?,
        CompileStatus::Failed => return Err(OriginalError::DoesNotCompile),
        CompileStatus::TimedOut => return Err(OriginalError::TimedOut),
    };
    let bytes = fs::read(made)?;
    fs::write(
        stamp_file,
        serde_json::to_vec(&now).map_err(io::Error::from)?,
    )?;
    Ok(bytes)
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

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::SystemTime;

    use super::*;
    use crate::folders::{FolderChoice, open_folder_project};
    use crate::tex::Distribution;

    const PAPER: &str = "\\documentclass{article}\n\\begin{document}\nA.\n\\end{document}\n";

    fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|e| panic!("{e}"))
    }

    /// A pair of `x_en.tex` and `x_vi.tex` side by side.
    fn side_by_side() -> (tempfile::TempDir, Projects, tempfile::TempDir, ProjectMeta) {
        let home = ok(tempfile::tempdir());
        let projects = Projects::new(home.path());
        let dir = ok(tempfile::tempdir());
        ok(fs::write(dir.path().join("x_en.tex"), PAPER));
        ok(fs::write(dir.path().join("x_vi.tex"), PAPER));
        ok(fs::write(dir.path().join("x_en.pdf"), "%PDF own"));
        let choice = FolderChoice {
            translation: "x_vi.tex".to_owned(),
            original: Some("x_en.tex".to_owned()),
            use_existing_pdf: false,
        };
        let meta = ok(open_folder_project(&projects, dir.path(), &choice)).project;
        (home, projects, dir, meta)
    }

    /// The stamp [`build_disk`] takes of the original of `meta`.
    fn stamp_of(meta: &ProjectMeta) -> Stamp {
        let source = Path::new(&ok(disk_original(meta)).tex);
        ok(stamp(source, &skipped(meta, source)))
    }

    #[test]
    fn the_translation_beside_the_original_is_not_in_its_stamp() {
        let (_home, _projects, dir, meta) = side_by_side();
        let before = stamp_of(&meta);
        ok(fs::write(
            dir.path().join("x_vi.tex"),
            "a much longer translation",
        ));
        assert_eq!(stamp_of(&meta), before);
    }

    #[test]
    fn a_newer_original_of_the_same_size_changes_the_stamp() {
        let (_home, _projects, dir, meta) = side_by_side();
        let before = stamp_of(&meta);
        let file = ok(File::options()
            .write(true)
            .open(dir.path().join("x_en.tex")));
        ok(file.set_modified(SystemTime::now() + Duration::from_secs(60)));
        let after = stamp_of(&meta);
        assert_eq!(after.size, before.size);
        assert_ne!(after, before);
    }

    #[test]
    fn another_original_has_another_stamp() {
        let (_home, _projects, dir, _meta) = side_by_side();
        let [a, b] = ["x_en.tex", "x_vi.tex"].map(|f| ok(stamp(&dir.path().join(f), &[])));
        assert_eq!((a.newest, a.size), (b.newest, b.size));
        assert_ne!(a, b);
    }

    #[tokio::test]
    async fn a_rebuild_without_tex_keeps_the_build() {
        let (_home, projects, _dir, meta) = side_by_side();
        let work = ok(disk_dir(&projects, &meta.id));
        ok(fs::create_dir_all(&work));
        ok(fs::write(work.join("x_en.pdf"), "%PDF built"));
        let json = ok(serde_json::to_vec(&stamp_of(&meta)));
        ok(fs::write(work.join(STAMP_FILE), json));

        let timeout = Duration::from_secs(5);
        let result = rebuild_original(&projects, None, &meta.id, timeout).await;
        assert!(matches!(result, Err(OriginalError::NoTex)), "{result:?}");
        assert!(work.join(STAMP_FILE).is_file());
    }

    /// [`side_by_side`] showing the original's own PDF, with a build made of the original
    /// as it is now.
    fn built_pair() -> (tempfile::TempDir, Projects, tempfile::TempDir, ProjectMeta) {
        let (home, projects, dir, meta) = side_by_side();
        let original = meta.disk_original.clone();
        let meta = ok(projects.set_disk_original(&meta.id, original, true));
        let work = ok(disk_dir(&projects, &meta.id));
        ok(fs::create_dir_all(&work));
        ok(fs::write(work.join("x_en.pdf"), "%PDF built"));
        let json = ok(serde_json::to_vec(&stamp_of(&meta)));
        ok(fs::write(work.join(STAMP_FILE), json));
        (home, projects, dir, meta)
    }

    async fn shown(projects: &Projects, id: &str) -> Vec<u8> {
        let home = ok(tempfile::tempdir());
        let library = ok(Library::open(home.path()).await);
        ok(original_pdf(&library, projects, None, id, Duration::from_secs(5)).await)
    }

    /// A TeX installation with no programs in it.
    fn no_programs(bin: &Path) -> TexInstall {
        TexInstall {
            bin_dir: bin.to_path_buf(),
            distribution: Distribution::TexLive,
            version: "test".to_owned(),
            cache_dir: None,
        }
    }

    #[tokio::test]
    async fn a_current_build_wins_over_the_disk_pdf() {
        let (home, projects, dir, meta) = built_pair();
        assert_eq!(shown(&projects, &meta.id).await, b"%PDF built");

        // Jumps follow what is shown: the build has no SyncTeX data here, and the data
        // beside the other PDF is not of it.
        let tex = no_programs(home.path());
        ok(fs::write(dir.path().join("x_en.synctex.gz"), "data"));
        let spot = ok(sync_original(&projects, &tex, &meta.id, 1).await);
        assert_eq!(spot, None);
        let work = ok(disk_dir(&projects, &meta.id));
        ok(fs::write(work.join("x_en.synctex.gz"), "data"));
        let spot = sync_original(&projects, &tex, &meta.id, 1).await;
        assert!(matches!(spot, Err(OriginalError::Sync(_))), "{spot:?}");
    }

    #[tokio::test]
    async fn a_pdf_made_after_pairing_shows() {
        let (home, projects, dir, meta) = side_by_side();
        let original = meta
            .disk_original
            .clone()
            .map(|o| DiskOriginal { pdf: None, ..o });
        let meta = ok(projects.set_disk_original(&meta.id, original, true));
        ok(fs::write(dir.path().join("x_en.pdf"), "%PDF later"));
        assert_eq!(shown(&projects, &meta.id).await, b"%PDF later");
        let tex = no_programs(home.path());
        ok(fs::write(dir.path().join("x_en.synctex.gz"), "data"));
        let spot = sync_original(&projects, &tex, &meta.id, 1).await;
        assert!(matches!(spot, Err(OriginalError::Sync(_))), "{spot:?}");
    }

    /// A folder with `main.tex`, `a.sty` and `figures/b.png`, 4 bytes each, and a build
    /// folder that holds an old build.
    fn three_files() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = ok(tempfile::tempdir());
        let folder = dir.path().join("en");
        ok(fs::create_dir_all(folder.join("figures")));
        for name in ["main.tex", "a.sty", "figures/b.png"] {
            ok(fs::write(folder.join(name), "abcd"));
        }
        let work = dir.path().join("work");
        ok(fs::create_dir_all(&work));
        ok(fs::write(work.join("main.pdf"), "%PDF old"));
        (dir, folder, work)
    }

    #[test]
    fn a_folder_over_the_caps_is_too_large_and_not_copied() {
        let (_dir, folder, work) = three_files();
        for caps in [
            Caps {
                files: 2,
                bytes: u64::MAX,
            },
            Caps {
                files: 10,
                bytes: 11,
            },
        ] {
            let result = copy_original(&folder, &[], &work, caps);
            assert!(matches!(result, Err(OriginalError::TooLarge)), "{result:?}");
            assert!(work.join("main.pdf").is_file(), "the old build stays");
            assert!(!work.join(DISK_SOURCE).exists());
        }
        let copy = ok(copy_original(
            &folder,
            &[],
            &work,
            Caps {
                files: 3,
                bytes: 12,
            },
        ));
        assert!(!work.join("main.pdf").exists());
        for name in ["main.tex", "a.sty", "figures/b.png"] {
            assert_eq!(ok(fs::read(copy.join(name))), b"abcd");
        }
    }

    #[test]
    fn the_copy_caps_are_two_thousand_files_and_200_mib() {
        assert_eq!(MAX_COPIED.files, MAX_STAMPED);
        assert_eq!(MAX_COPIED.bytes, 200 * 1024 * 1024);
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_subfolder_is_left_out() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, folder, work) = three_files();
        let locked = folder.join("locked");
        ok(fs::create_dir(&locked));
        ok(fs::write(locked.join("c.tex"), "x"));
        ok(fs::set_permissions(
            &locked,
            fs::Permissions::from_mode(0o000),
        ));
        let stamped = stamp(&folder.join("main.tex"), &[]);
        let copied = copy_original(&folder, &[], &work, MAX_COPIED);
        ok(fs::set_permissions(
            &locked,
            fs::Permissions::from_mode(0o755),
        ));
        assert_eq!(ok(stamped).size, 8);
        assert!(ok(copied).join("main.tex").is_file());
    }

    #[tokio::test]
    async fn a_stale_build_gives_way_to_the_disk_pdf() {
        let (home, projects, dir, meta) = built_pair();
        let work = ok(disk_dir(&projects, &meta.id));
        ok(fs::write(work.join("x_en.synctex.gz"), "data"));
        ok(fs::write(dir.path().join("x_en.tex"), "a changed original"));
        assert_eq!(shown(&projects, &meta.id).await, b"%PDF own");
        let tex = no_programs(home.path());
        let spot = ok(sync_original(&projects, &tex, &meta.id, 1).await);
        assert_eq!(spot, None);
    }
}
