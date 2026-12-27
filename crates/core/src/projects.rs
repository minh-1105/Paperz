//! LaTeX projects: folders under `<data-dir>/projects/<id>/` holding the user's files, with
//! the app's own data in `<id>/.paperz/` (`project.json`, and build output written by the
//! compile runner).
//!
//! A project opened from a folder on the machine ([`Projects::open_folder`]) keeps its files
//! there, written in place ([`ProjectMeta::folder`]); its `<id>/` holds only `.paperz/`, so
//! builds and the preview never land in the user's folder, and removing the project leaves
//! that folder alone.
//!
//! Every path from the UI is relative to a project folder. It is refused when it is absolute,
//! has a drive, `.` or `..` parts, names a character Windows forbids, points into `.paperz/`,
//! or (following links) ends up outside the project folder. Nothing here overwrites a file the
//! user did not ask to write: create, rename and import refuse or number around a name that
//! is taken.
//!
//! The original of a pair project ([`ProjectMeta::disk_original`]) is only ever read: its
//! `.tex` and PDF, and its folder when that is one of its own inside the project folder,
//! are refused by every file command that would change them.

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::export::ExportLanguage;
use crate::export::overlay::ORIGINAL_PDF;

/// The app's folder inside a project; hidden from the file tree and closed to file commands.
pub const APP_DIR: &str = ".paperz";
const META_FILE: &str = "project.json";

/// Largest file the editor opens.
pub const MAX_TEXT_BYTES: u64 = 5 * 1024 * 1024;

/// Largest file shown in the preview pane (an image or a PDF).
pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// The last PDF that compiled without errors, relative to the project folder. The preview
/// shows it, so a failed compile does not take the page away.
pub const PREVIEW_FILE: &str = ".paperz/preview.pdf";

/// The paper itself, compiled from its source without translations, relative to the project
/// folder; only for projects with [`OriginalPdf::Compiled`].
pub const ORIGINAL_FILE: &str = ".paperz/original.pdf";

const MAX_ID_LEN: usize = 40;

/// Most entries [`Projects::tree`] lists: a `.tex` opened from a big folder (Downloads, say)
/// must not walk the whole disk.
pub const MAX_TREE_ENTRIES: usize = 5000;

/// Folders the file tree never lists or enters, at any depth: version control and package
/// caches, not sources.
pub const SKIPPED_DIRS: [&str; 3] = [".git", "node_modules", "__pycache__"];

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

/// Where the PDF of the untranslated paper is, for a project in the paper's own layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OriginalPdf {
    /// The PDF the paper was imported from (`source/source.pdf` in the library).
    Paper,
    /// [`ORIGINAL_FILE`] in the project, compiled from the paper's source.
    Compiled,
    /// A `.tex` on the machine, see [`ProjectMeta::disk_original`].
    Disk,
}

/// The original of a folder project: files on the machine, only ever read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiskOriginal {
    /// The original's main `.tex` file (absolute).
    pub tex: String,
    /// The original's PDF (absolute), when there is one already.
    pub pdf: Option<String>,
}

/// A project's `.paperz/project.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectMeta {
    /// The folder name; lowercase ASCII letters, digits and `-`.
    pub id: String,
    pub name: String,
    /// UTC, `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    pub created_at: String,
    /// The file compiled, relative to the project folder.
    pub main_file: String,
    pub engine: Engine,
    /// The paper the project was generated from, if any.
    #[serde(default)]
    pub source_doc: Option<String>,
    /// The language it was generated in, with `source_doc`.
    #[serde(default)]
    pub source_language: Option<ExportLanguage>,
    /// The files came from elsewhere (a paper's own source): every compile first checks
    /// them for Lua and for paths outside the project.
    #[serde(default)]
    pub untrusted: bool,
    /// Where the original paper's PDF is, to compare with; only for a project in the
    /// paper's own layout.
    #[serde(default)]
    pub original_pdf: Option<OriginalPdf>,
    /// The folder on the machine the project's files are in (absolute), for one opened from
    /// disk; `None` when they are in the project's own folder in the library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// The original on disk, with [`OriginalPdf::Disk`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_original: Option<DiskOriginal>,
    /// Show the original's own PDF ([`DiskOriginal::pdf`]) instead of compiling its source.
    #[serde(default)]
    pub use_existing_pdf: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Dir,
}

/// A file or folder of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FileEntry {
    /// Relative to the project folder, parts separated by `/`.
    pub path: String,
    pub kind: EntryKind,
    /// Bytes; 0 for a folder.
    pub size: u64,
    /// Part of the original of a pair project: the file commands refuse to change it.
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("invalid project id {0:?}")]
    InvalidId(String),
    #[error("{0:?} is not a path inside the project")]
    InvalidPath(String),
    #[error("{0:?} does not exist")]
    NotFound(String),
    #[error("{0:?} already exists")]
    Exists(String),
    #[error("{0:?} is not a UTF-8 text file")]
    NotText(String),
    #[error("{0:?} is too large")]
    TooLarge(String),
    #[error("{0:?} belongs to the original and is read only")]
    ReadOnly(String),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("project.json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("zip: {0}")]
    Zip(String),
}

/// The projects folder of a library.
#[derive(Debug, Clone)]
pub struct Projects {
    root: PathBuf,
}

impl Projects {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The folder of project `id` (not checked).
    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Creates an empty project folder with its metadata. The id comes from `name`, numbered
    /// when taken.
    pub fn create(&self, name: &str, engine: Engine) -> Result<ProjectMeta, ProjectError> {
        fs::create_dir_all(&self.root)?;
        let base = slug(name);
        let mut n = 1;
        let (id, dir) = loop {
            let id = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            let dir = self.dir(&id);
            match fs::create_dir(&dir) {
                Ok(()) => break (id, dir),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e.into()),
            }
        };
        fs::create_dir(dir.join(APP_DIR))?;
        let meta = ProjectMeta {
            id,
            name: name.trim().to_owned(),
            created_at: now_utc(),
            main_file: "main.tex".to_owned(),
            engine,
            source_doc: None,
            source_language: None,
            untrusted: false,
            original_pdf: None,
            folder: None,
            disk_original: None,
            use_existing_pdf: false,
        };
        self.save_meta(&meta)?;
        Ok(meta)
    }

    /// Opens `folder` (a folder on the machine the user chose) as a project whose files stay
    /// there, compiling `main_file` (relative to it, `/` between parts). A folder already
    /// open as a project gives that project, with `main_file` now its main file unless that
    /// is one of its original's files (the old main file stays then). A new
    /// project is called `name`, or after the folder without one; an open one keeps its
    /// name. Nothing is written to `folder`.
    pub fn open_folder(
        &self,
        folder: &Path,
        main_file: &str,
        engine: Engine,
        name: Option<&str>,
    ) -> Result<ProjectMeta, ProjectError> {
        let real =
            fs::canonicalize(folder).map_err(|e| not_found(e, &folder.display().to_string()))?;
        if !real.is_dir() {
            return Err(ProjectError::NotFound(folder.display().to_string()));
        }
        // The library's own project folders are opened as the projects they are.
        if let Ok(root) = fs::canonicalize(&self.root)
            && real.starts_with(&root)
        {
            return Err(ProjectError::InvalidPath(folder.display().to_string()));
        }
        let shown = display_path(&real);
        let check_main = |meta: &ProjectMeta| -> Result<(), ProjectError> {
            let file = self.resolve_in(meta, main_file)?;
            if file.is_file() {
                Ok(())
            } else {
                Err(ProjectError::NotFound(main_file.to_owned()))
            }
        };
        let same = |a: &str| {
            if cfg!(windows) {
                a.eq_ignore_ascii_case(&shown)
            } else {
                a == shown
            }
        };
        if let Some(mut meta) = self
            .list()?
            .into_iter()
            .find(|m| m.folder.as_deref().is_some_and(same))
        {
            check_main(&meta)?;
            // The original is shown beside the translation, never compiled as it.
            let target = compare_key(&self.resolve_in(&meta, main_file)?);
            let protected = self.protected(&meta).iter().any(|p| target.starts_with(p));
            if meta.main_file != main_file && !protected {
                meta.main_file = main_file.to_owned();
                self.save_meta(&meta)?;
            }
            return Ok(meta);
        }
        let name = name
            .or_else(|| real.file_name().and_then(|n| n.to_str()))
            .filter(|n| !n.trim().is_empty())
            .unwrap_or("project");
        let mut meta = self.create(name, engine)?;
        meta.folder = Some(shown);
        meta.main_file = main_file.to_owned();
        if let Err(e) = check_main(&meta).and_then(|()| self.save_meta(&meta)) {
            let _ = self.remove(&meta.id);
            return Err(e);
        }
        Ok(meta)
    }

    /// Records the original on disk of project `id`, or with `None` forgets it, and saves.
    /// Nothing is written to the original.
    pub fn set_disk_original(
        &self,
        id: &str,
        original: Option<DiskOriginal>,
        use_existing_pdf: bool,
    ) -> Result<ProjectMeta, ProjectError> {
        let mut meta = self.meta(id)?;
        if original.is_some() {
            meta.original_pdf = Some(OriginalPdf::Disk);
        } else if meta.original_pdf == Some(OriginalPdf::Disk) {
            meta.original_pdf = None;
        }
        meta.disk_original = original;
        meta.use_existing_pdf = use_existing_pdf;
        self.save_meta(&meta)?;
        Ok(meta)
    }

    /// Writes `meta` to its project's `project.json`.
    pub fn save_meta(&self, meta: &ProjectMeta) -> Result<(), ProjectError> {
        let dir = self.project_dir(&meta.id)?;
        let json = serde_json::to_vec_pretty(meta)?;
        write_atomic(
            &dir.join(APP_DIR),
            &dir.join(APP_DIR).join(META_FILE),
            &json,
        )?;
        Ok(())
    }

    /// Every project with a readable `project.json`, newest first.
    pub fn list(&self) -> Result<Vec<ProjectMeta>, ProjectError> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut projects = Vec::new();
        for entry in entries {
            let entry = entry?;
            let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            match self.meta(&id) {
                Ok(meta) => projects.push(meta),
                Err(e) => {
                    tracing::debug!(%id, error = %e, "skipped a folder that is not a project")
                }
            }
        }
        projects.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
        Ok(projects)
    }

    /// The metadata of project `id`.
    pub fn meta(&self, id: &str) -> Result<ProjectMeta, ProjectError> {
        let dir = self.project_dir(id)?;
        let bytes = fs::read(dir.join(APP_DIR).join(META_FILE)).map_err(|e| not_found(e, id))?;
        let mut meta: ProjectMeta = serde_json::from_slice(&bytes)?;
        // The folder name is the id, whatever the file says.
        meta.id = id.to_owned();
        // Projects made before `original_pdf` was recorded: only those in a paper's own
        // layout are untrusted and have no language.
        if meta.original_pdf.is_none()
            && meta.untrusted
            && meta.source_doc.is_some()
            && meta.source_language.is_none()
        {
            let over_pages = meta.main_file == "main.tex" && dir.join(ORIGINAL_PDF).is_file();
            meta.original_pdf = Some(if over_pages {
                OriginalPdf::Paper
            } else {
                OriginalPdf::Compiled
            });
        }
        Ok(meta)
    }

    /// Sets the engine a project compiles with.
    pub fn set_engine(&self, id: &str, engine: Engine) -> Result<ProjectMeta, ProjectError> {
        let mut meta = self.meta(id)?;
        meta.engine = engine;
        self.save_meta(&meta)?;
        Ok(meta)
    }

    /// Gives a project another name; its folder keeps its own. An empty one changes nothing.
    pub fn set_name(&self, id: &str, name: &str) -> Result<(), ProjectError> {
        let mut meta = self.meta(id)?;
        let name = name.trim();
        if !name.is_empty() {
            meta.name = name.to_owned();
            self.save_meta(&meta)?;
        }
        Ok(())
    }

    /// Deletes a whole project folder. For a project opened from a folder on the machine,
    /// only the app's data goes: the user's folder and its files stay.
    pub fn remove(&self, id: &str) -> Result<(), ProjectError> {
        let dir = self.project_dir(id)?;
        // Moved aside first: a rename is all or nothing, so a file still in use fails here
        // and the project stays whole. The name is no valid project id.
        let gone = self.root.join(format!(".removing-{id}"));
        if gone.exists() {
            fs::remove_dir_all(&gone)?;
        }
        fs::rename(&dir, &gone)?;
        if let Err(error) = fs::remove_dir_all(&gone) {
            tracing::warn!(%id, %error, "could not delete all files of a removed project");
        }
        Ok(())
    }

    /// Files and folders of a project: folders first, then files, by name, depth first; at
    /// most [`MAX_TREE_ENTRIES`], without [`SKIPPED_DIRS`].
    pub fn tree(&self, id: &str) -> Result<Vec<FileEntry>, ProjectError> {
        let dir = self.files_dir(id)?;
        let mut out = Vec::new();
        walk(&dir, "", &mut out)?;
        let protected = self.protected(&self.meta(id)?);
        if !protected.is_empty() {
            // The walk follows no folder links, so the real folder plus a path is enough.
            let root = compare_key(&dir);
            for entry in &mut out {
                let path = fold_case(&root.join(&entry.path));
                entry.read_only = protected.iter().any(|p| path.starts_with(p));
            }
        }
        Ok(out)
    }

    /// The text of a UTF-8 file of at most [`MAX_TEXT_BYTES`]; a leading byte-order mark is
    /// left out.
    pub fn read_text(&self, id: &str, path: &str) -> Result<String, ProjectError> {
        text_of(&self.resolve(id, path)?, path)
    }

    /// The text of the main file of a pair's original ([`ProjectMeta::disk_original`]),
    /// read as [`Projects::read_text`] reads. `InvalidPath` for a project without one.
    pub fn read_original_tex(&self, id: &str) -> Result<String, ProjectError> {
        let original = self
            .meta(id)?
            .disk_original
            .ok_or_else(|| ProjectError::InvalidPath(id.to_owned()))?;
        text_of(Path::new(&original.tex), &original.tex)
    }

    /// The bytes of a file of at most [`MAX_FILE_BYTES`], for the preview pane.
    pub fn read_bytes(&self, id: &str, path: &str) -> Result<Vec<u8>, ProjectError> {
        let file = self.resolve(id, path)?;
        let meta = fs::metadata(&file).map_err(|e| not_found(e, path))?;
        if !meta.is_file() {
            return Err(ProjectError::NotFound(path.to_owned()));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err(ProjectError::TooLarge(path.to_owned()));
        }
        Ok(fs::read(&file)?)
    }

    /// Makes `pdf` (a compile's output) the project's preview, atomically.
    pub fn save_preview(&self, id: &str, pdf: &Path) -> Result<(), ProjectError> {
        self.save_app_pdf(id, pdf, PREVIEW_FILE)
    }

    /// Makes `pdf` the project's [`ORIGINAL_FILE`], atomically.
    pub fn save_original(&self, id: &str, pdf: &Path) -> Result<(), ProjectError> {
        self.save_app_pdf(id, pdf, ORIGINAL_FILE)
    }

    fn save_app_pdf(&self, id: &str, pdf: &Path, file: &str) -> Result<(), ProjectError> {
        let dir = self.project_dir(id)?;
        let app = dir.join(APP_DIR);
        fs::create_dir_all(&app)?;
        let bytes = fs::read(pdf).map_err(|e| not_found(e, &pdf.display().to_string()))?;
        write_atomic(&app, &dir.join(file), &bytes)?;
        Ok(())
    }

    /// The preview PDF, or `None` before the first good compile.
    pub fn read_preview(&self, id: &str) -> Result<Option<Vec<u8>>, ProjectError> {
        self.read_app_pdf(id, PREVIEW_FILE)
    }

    /// The compiled original ([`ORIGINAL_FILE`]), or `None` when it was not made yet.
    pub fn read_original(&self, id: &str) -> Result<Option<Vec<u8>>, ProjectError> {
        self.read_app_pdf(id, ORIGINAL_FILE)
    }

    fn read_app_pdf(&self, id: &str, file: &str) -> Result<Option<Vec<u8>>, ProjectError> {
        match fs::read(self.project_dir(id)?.join(file)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The PDF already beside the main file of a folder project, to show before the first
    /// compile, when [`ProjectMeta::use_existing_pdf`] is set; `None` otherwise.
    pub fn existing_pdf(&self, id: &str) -> Result<Option<Vec<u8>>, ProjectError> {
        let meta = self.meta(id)?;
        if meta.folder.is_none() || !meta.use_existing_pdf {
            return Ok(None);
        }
        let file = self.resolve_in(&meta, &folder_pdf(&meta))?;
        if !file.is_file() {
            return Ok(None);
        }
        Ok(Some(fs::read(&file)?))
    }

    /// Writes the preview (the last good compile) over `<main stem>.pdf` beside the main
    /// file in the folder the project was opened from, atomically; returns that path,
    /// relative to the folder. A PDF that cannot be replaced is left as it was.
    pub fn save_pdf_to_folder(&self, id: &str) -> Result<String, ProjectError> {
        let meta = self.meta(id)?;
        let path = folder_pdf(&meta);
        if meta.folder.is_none() {
            return Err(ProjectError::InvalidPath(path));
        }
        let target = self.resolve_in(&meta, &path)?;
        self.guard(id, &target, &path)?;
        let bytes = self
            .read_preview(id)?
            .ok_or_else(|| ProjectError::NotFound(PREVIEW_FILE.to_owned()))?;
        // Next to the target, so the move stays on its drive.
        let tmp_dir = target
            .parent()
            .ok_or_else(|| ProjectError::InvalidPath(path.clone()))?;
        write_atomic(tmp_dir, &target, &bytes)?;
        Ok(path)
    }

    /// Copies the preview PDF to `dest`, a path the user chose to save it at; never over the
    /// original.
    pub fn export_preview(&self, id: &str, dest: &Path) -> Result<(), ProjectError> {
        let file = self.project_dir(id)?.join(PREVIEW_FILE);
        if !file.is_file() {
            return Err(ProjectError::NotFound(PREVIEW_FILE.to_owned()));
        }
        self.guard(id, dest, &dest.display().to_string())?;
        fs::copy(&file, dest)?;
        Ok(())
    }

    /// Writes the project to `dest` as a zip, for the user to edit or compile elsewhere: every
    /// file of [`Projects::tree`] (so never `.paperz/`) but LaTeX build leftovers, under a
    /// folder named after the project, with the translated PDF beside them as `<name>.pdf`
    /// when there is one. Written to `<dest>.part` first, then moved over `dest`; never over
    /// the original.
    pub fn export_zip(&self, id: &str, dest: &Path) -> Result<(), ProjectError> {
        let home = self.project_dir(id)?;
        let dir = self.files_dir(id)?;
        self.guard(id, dest, &dest.display().to_string())?;
        let folder = zip_folder_name(&self.meta(id)?.name);
        let mut part = dest.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);
        let result = (|| {
            let file = fs::File::create(&part)?;
            let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            let mut add = |name: &str, path: &Path| -> Result<(), ProjectError> {
                zip.start_file(format!("{folder}/{name}"), options)
                    .map_err(zip_error)?;
                io::copy(&mut fs::File::open(path)?, &mut zip)?;
                Ok(())
            };
            // Names compared without case: Windows would merge two that differ only so.
            let mut taken = std::collections::HashSet::new();
            for entry in self.tree(id)? {
                if entry.kind == EntryKind::File && !is_build_leftover(&entry.path) {
                    add(&entry.path, &dir.join(&entry.path))?;
                    taken.insert(entry.path.to_lowercase());
                }
            }
            let preview = home.join(PREVIEW_FILE);
            if preview.is_file() {
                let mut name = format!("{folder}.pdf");
                let mut n = 2;
                while taken.contains(&name.to_lowercase()) {
                    name = format!("{folder} ({n}).pdf");
                    n += 1;
                }
                add(&name, &preview)?;
            }
            let mut out = zip.finish().map_err(zip_error)?;
            out.flush()?;
            out.get_ref().sync_all()?;
            drop(out);
            fs::rename(&part, dest)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result
    }

    /// Replaces (or creates) a text file, atomically. Its folder must exist.
    pub fn write_text(&self, id: &str, path: &str, text: &str) -> Result<(), ProjectError> {
        let file = self.resolve(id, path)?;
        self.guard(id, &file, path)?;
        if file.is_dir() {
            return Err(ProjectError::Exists(path.to_owned()));
        }
        match file.parent() {
            Some(parent) if parent.is_dir() => {}
            _ => return Err(ProjectError::NotFound(path.to_owned())),
        }
        // The temporary file must be on the target's drive for the move to be atomic: next to
        // it in a folder on the machine, in `.paperz/` otherwise (out of the file tree).
        let tmp_dir = if self.meta(id)?.folder.is_some() {
            file.parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| ProjectError::InvalidPath(path.to_owned()))?
        } else {
            let dir = self.project_dir(id)?.join(APP_DIR);
            fs::create_dir_all(&dir)?;
            dir
        };
        write_atomic(&tmp_dir, &file, text.as_bytes())?;
        Ok(())
    }

    /// Creates an empty file; refuses a name that is taken.
    pub fn create_file(&self, id: &str, path: &str) -> Result<(), ProjectError> {
        let file = self.resolve(id, path)?;
        self.guard(id, &file, path)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => ProjectError::Exists(path.to_owned()),
                io::ErrorKind::NotFound => ProjectError::NotFound(path.to_owned()),
                _ => e.into(),
            })?;
        Ok(())
    }

    /// Creates a folder; refuses a name that is taken.
    pub fn create_dir(&self, id: &str, path: &str) -> Result<(), ProjectError> {
        let dir = self.resolve(id, path)?;
        self.guard(id, &dir, path)?;
        fs::create_dir(&dir).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => ProjectError::Exists(path.to_owned()),
            io::ErrorKind::NotFound => ProjectError::NotFound(path.to_owned()),
            _ => e.into(),
        })
    }

    /// Moves or renames a file or folder; refuses a target that exists.
    pub fn rename(&self, id: &str, from: &str, to: &str) -> Result<(), ProjectError> {
        let source = self.resolve(id, from)?;
        let target = self.resolve(id, to)?;
        self.guard_tree(id, &source, from)?;
        self.guard_tree(id, &target, to)?;
        if fs::symlink_metadata(&source).is_err() {
            return Err(ProjectError::NotFound(from.to_owned()));
        }
        // Renaming only the letter case of a name is the same entry on Windows and macOS.
        let same =
            source.to_string_lossy().to_lowercase() == target.to_string_lossy().to_lowercase();
        if fs::symlink_metadata(&target).is_ok() && !same {
            return Err(ProjectError::Exists(to.to_owned()));
        }
        fs::rename(&source, &target).map_err(|e| not_found(e, to))?;
        Ok(())
    }

    /// Deletes a file, or a folder with everything in it.
    pub fn delete(&self, id: &str, path: &str) -> Result<(), ProjectError> {
        let target = self.resolve(id, path)?;
        self.guard_tree(id, &target, path)?;
        let meta = fs::symlink_metadata(&target).map_err(|e| not_found(e, path))?;
        if meta.is_dir() {
            fs::remove_dir_all(&target)?;
        } else {
            fs::remove_file(&target)?;
        }
        Ok(())
    }

    /// Copies `source` (a file anywhere on the machine, chosen by the user) into folder `dir`
    /// of the project (`""` = the project folder). A taken name gets ` (2)`, ` (3)`…
    pub fn import_file(
        &self,
        id: &str,
        source: &Path,
        dir: &str,
    ) -> Result<FileEntry, ProjectError> {
        let folder = if dir.is_empty() {
            self.files_dir(id)?
        } else {
            self.resolve(id, dir)?
        };
        if !folder.is_dir() {
            return Err(ProjectError::NotFound(dir.to_owned()));
        }
        let protected = self.protected(&self.meta(id)?);
        let is_protected = |path: &Path| {
            let path = compare_key(path);
            protected.iter().any(|p| path.starts_with(p))
        };
        if is_protected(&folder) {
            return Err(ProjectError::ReadOnly(dir.to_owned()));
        }
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| ProjectError::NotFound(source.display().to_string()))?;
        let (stem, ext) = match name.rfind('.') {
            Some(at) if at > 0 => (&name[..at], &name[at..]),
            _ => (name, ""),
        };
        let mut n = 1;
        loop {
            let candidate = if n == 1 {
                name.to_owned()
            } else {
                format!("{stem} ({n}){ext}")
            };
            let rel = if dir.is_empty() {
                candidate
            } else {
                format!("{dir}/{candidate}")
            };
            let target = self.resolve(id, &rel)?;
            if is_protected(&target) {
                // A name the original has is taken; one it lost must not come back.
                if fs::symlink_metadata(&target).is_err() {
                    return Err(ProjectError::ReadOnly(rel));
                }
                n += 1;
                continue;
            }
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(mut out) => {
                    let mut input = fs::File::open(source)
                        .map_err(|e| not_found(e, &source.display().to_string()))?;
                    let size = io::copy(&mut input, &mut out)?;
                    out.flush()?;
                    return Ok(FileEntry {
                        path: rel,
                        kind: EntryKind::File,
                        size,
                        read_only: false,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// What the file commands must not change in `meta`'s project: the original's `.tex`
    /// and its PDF (`<stem>.pdf` beside it, there yet or not, and the one recorded), and the
    /// original's folder when it is one of its own strictly inside the project folder. As
    /// [`compare_key`]s; empty without an original.
    fn protected(&self, meta: &ProjectMeta) -> Vec<PathBuf> {
        let Some(original) = &meta.disk_original else {
            return Vec::new();
        };
        let tex = Path::new(&original.tex);
        let mut out: Vec<PathBuf> = [tex.to_path_buf(), tex.with_extension("pdf")]
            .into_iter()
            .chain(original.pdf.as_deref().map(PathBuf::from))
            .map(|p| compare_key(&p))
            .collect();
        out.dedup();
        let dir = match &meta.folder {
            Some(folder) => PathBuf::from(folder),
            None => self.dir(&meta.id),
        };
        if let Some(own) = tex.parent().map(compare_key) {
            let dir = compare_key(&dir);
            if own != dir && own.starts_with(&dir) {
                out.push(own);
            }
        }
        out
    }

    /// Refuses `target` (`path` of project `id`, resolved) when it is protected or inside a
    /// protected folder.
    fn guard(&self, id: &str, target: &Path, path: &str) -> Result<(), ProjectError> {
        let target = compare_key(target);
        let protected = self.protected(&self.meta(id)?);
        if protected.iter().any(|p| target.starts_with(p)) {
            return Err(ProjectError::ReadOnly(path.to_owned()));
        }
        Ok(())
    }

    /// [`Projects::guard`] for a move or a delete, which also takes everything under
    /// `target`: refuses a folder that holds something protected.
    fn guard_tree(&self, id: &str, target: &Path, path: &str) -> Result<(), ProjectError> {
        self.guard(id, target, path)?;
        let target = compare_key(target);
        let protected = self.protected(&self.meta(id)?);
        if protected.iter().any(|p| p.starts_with(&target)) {
            return Err(ProjectError::ReadOnly(path.to_owned()));
        }
        Ok(())
    }

    /// The folder of project `id`, which must be a valid id of an existing project.
    fn project_dir(&self, id: &str) -> Result<PathBuf, ProjectError> {
        let valid = !id.is_empty()
            && id.len() <= MAX_ID_LEN + 8
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !valid {
            return Err(ProjectError::InvalidId(id.to_owned()));
        }
        let dir = self.dir(id);
        if !dir.is_dir() {
            return Err(ProjectError::NotFound(id.to_owned()));
        }
        Ok(dir)
    }

    /// The folder the files of project `id` are in: its own, or the folder on the machine it
    /// was opened from (which must still be there).
    pub fn files_dir(&self, id: &str) -> Result<PathBuf, ProjectError> {
        let home = self.project_dir(id)?;
        match self.meta(id)?.folder {
            None => Ok(home),
            Some(folder) => {
                let dir = PathBuf::from(&folder);
                if dir.is_dir() {
                    Ok(dir)
                } else {
                    Err(ProjectError::NotFound(folder))
                }
            }
        }
    }

    /// `path` inside project `id`, refused if it could reach outside it or into `.paperz/`.
    fn resolve(&self, id: &str, path: &str) -> Result<PathBuf, ProjectError> {
        let meta = self.meta(id)?;
        self.resolve_in(&meta, path)
    }

    fn resolve_in(&self, meta: &ProjectMeta, path: &str) -> Result<PathBuf, ProjectError> {
        let dir = match &meta.folder {
            None => self.project_dir(&meta.id)?,
            Some(folder) => {
                let dir = PathBuf::from(folder);
                if !dir.is_dir() {
                    return Err(ProjectError::NotFound(folder.clone()));
                }
                dir
            }
        };
        let invalid = || ProjectError::InvalidPath(path.to_owned());
        let parts: Vec<&str> = path.split(['/', '\\']).collect();
        if parts.iter().any(|p| !valid_name(p)) || parts[0].eq_ignore_ascii_case(APP_DIR) {
            return Err(invalid());
        }
        let mut target = dir.clone();
        for part in &parts {
            target.push(part);
        }
        // Belt and braces: only plain names may have been added.
        if target
            .strip_prefix(&dir)
            .map_err(|_| invalid())?
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(invalid());
        }
        // Links: the nearest existing ancestor (or the path itself) must stay inside.
        let root = fs::canonicalize(&dir)?;
        let mut existing = target.as_path();
        while fs::symlink_metadata(existing).is_err() {
            existing = existing.parent().ok_or_else(invalid)?;
        }
        let real = fs::canonicalize(existing).map_err(|_| invalid())?;
        if !real.starts_with(&root) || real.starts_with(root.join(APP_DIR)) {
            return Err(invalid());
        }
        Ok(target)
    }
}

/// The PDF that belongs to `meta`'s main file, relative to the project folder.
fn folder_pdf(meta: &ProjectMeta) -> String {
    Path::new(&meta.main_file)
        .with_extension("pdf")
        .to_string_lossy()
        .into_owned()
}

/// [`Projects::read_text`] on `file`; errors name it `path`.
fn text_of(file: &Path, path: &str) -> Result<String, ProjectError> {
    let meta = fs::metadata(file).map_err(|e| not_found(e, path))?;
    if !meta.is_file() {
        return Err(ProjectError::NotText(path.to_owned()));
    }
    if meta.len() > MAX_TEXT_BYTES {
        return Err(ProjectError::TooLarge(path.to_owned()));
    }
    let bytes = fs::read(file)?;
    let text = String::from_utf8(bytes).map_err(|_| ProjectError::NotText(path.to_owned()))?;
    if text.contains('\0') {
        return Err(ProjectError::NotText(path.to_owned()));
    }
    Ok(text
        .strip_prefix('\u{feff}')
        .map(str::to_owned)
        .unwrap_or(text))
}

/// An absolute path as shown to the user and stored: without Windows' `\\?\` prefix.
pub fn display_path(path: &Path) -> String {
    let s = path.display().to_string();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => rest.to_owned(),
        Some(rest) => format!(r"\\{}", &rest[4..]),
        None => s,
    }
}

/// `path` in the form protected paths are compared in: links and `.`/`..` followed as far
/// as it exists (the missing rest is kept as written, so a deleted file still matches), and
/// without letter case on Windows.
fn compare_key(path: &Path) -> PathBuf {
    let real = path.ancestors().find_map(|existing| {
        let real = fs::canonicalize(existing).ok()?;
        let rest = path.strip_prefix(existing).ok()?;
        // Joining an empty path would add a separator.
        Some(if rest.as_os_str().is_empty() {
            real
        } else {
            real.join(rest)
        })
    });
    fold_case(real.as_deref().unwrap_or(path))
}

/// `path` without letter case where the file system ignores it (Windows).
fn fold_case(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

/// A file or folder name that is the same on every system: not empty, not `.`/`..`, no
/// characters Windows forbids, no trailing dot or space.
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<FileEntry>) -> Result<(), ProjectError> {
    let mut entries: Vec<(bool, String, u64)> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if prefix.is_empty() && name.eq_ignore_ascii_case(APP_DIR) {
            continue;
        }
        // Links are listed as what they point to, but never followed into folders.
        let meta = entry.metadata()?;
        let is_dir = meta.is_dir() && !entry.file_type()?.is_symlink();
        if is_dir && SKIPPED_DIRS.contains(&name.as_str()) {
            continue;
        }
        entries.push((is_dir, name, if is_dir { 0 } else { meta.len() }));
    }
    entries.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
            .then_with(|| a.1.cmp(&b.1))
    });
    for (is_dir, name, size) in entries {
        if out.len() >= MAX_TREE_ENTRIES {
            break;
        }
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        out.push(FileEntry {
            path: path.clone(),
            kind: if is_dir {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size,
            read_only: false,
        });
        if is_dir {
            walk(&dir.join(&name), &path, out)?;
        }
    }
    Ok(())
}

fn not_found(error: io::Error, what: &str) -> ProjectError {
    if error.kind() == io::ErrorKind::NotFound {
        ProjectError::NotFound(what.to_owned())
    } else {
        error.into()
    }
}

/// Writes `bytes` to a temporary file in `tmp_dir`, then moves it onto `target`.
fn write_atomic(tmp_dir: &Path, target: &Path, bytes: &[u8]) -> io::Result<()> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = tmp_dir.join(format!("write-{}-{nanos}.tmp", std::process::id()));
    // `tmp_dir` can be a folder of the user's: a file already of that name is not taken
    // over, nor removed on failure.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Files a LaTeX run writes next to the sources, left out of a zip export. `.bbl` is not
/// one of them: arXiv sources often ship it without the `.bib`.
fn is_build_leftover(path: &str) -> bool {
    const ENDS: [&str; 8] = [
        ".aux",
        ".log",
        ".synctex.gz",
        ".fls",
        ".fdb_latexmk",
        ".out",
        ".toc",
        ".xdv",
    ];
    let lower = path.to_ascii_lowercase();
    ENDS.iter().any(|end| lower.ends_with(end))
}

/// Characters kept of a project's name for the top folder of its zip.
const ZIP_FOLDER_MAX: usize = 60;

/// The top folder of a zip export: the project's name with the characters Windows forbids
/// in a file name as `_`, at most [`ZIP_FOLDER_MAX`] characters, without spaces or dots at
/// its ends; `project` when nothing is left.
fn zip_folder_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let end = |c: char| c == ' ' || c == '.';
    // Short enough that the folder and the PDF named after it stay well inside Windows'
    // 260-character path limit once extracted.
    let short: String = safe
        .trim_matches(end)
        .chars()
        .take(ZIP_FOLDER_MAX)
        .collect();
    let trimmed = short.trim_end_matches(end);
    if trimmed.is_empty() {
        "project".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn zip_error(error: zip::result::ZipError) -> ProjectError {
    ProjectError::Zip(error.to_string())
}

/// A project id from its name: ASCII letters (Vietnamese letters without their marks),
/// digits and `-`, at most 40 characters; `project` when nothing is left.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = fold_vietnamese(c);
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= MAX_ID_LEN {
            break;
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() {
        "project".to_owned()
    } else {
        out
    }
}

/// A lowercase Vietnamese letter without its marks; other characters unchanged.
fn fold_vietnamese(c: char) -> char {
    const GROUPS: [(char, &str); 6] = [
        ('a', "àáảãạăằắẳẵặâầấẩẫậ"),
        ('e', "èéẻẽẹêềếểễệ"),
        ('i', "ìíỉĩị"),
        ('o', "òóỏõọôồốổỗộơờớởỡợ"),
        ('u', "ùúủũụưừứửữự"),
        ('y', "ỳýỷỹỵ"),
    ];
    if c == 'đ' {
        return 'd';
    }
    GROUPS
        .iter()
        .find(|(_, marked)| marked.contains(c))
        .map_or(c, |(plain, _)| *plain)
}

/// Now in UTC, `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn now_utc() -> String {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = since.as_secs();
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil_from_days(i64::try_from(days).unwrap_or(0));
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60,
        since.subsec_millis()
    )
}

/// Year, month, day of a count of days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    // `d` is 1..=31 and `m` is 1..=12, so the casts cannot truncate.
    (
        y,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_from_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_437), (2025, 12, 15));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Luận văn — Chương 2"), "luan-van-chuong-2");
        assert_eq!(slug("Đồ án"), "do-an");
        assert_eq!(slug("!!"), "project");
        assert!(slug(&"x".repeat(100)).len() <= MAX_ID_LEN);
    }
}
