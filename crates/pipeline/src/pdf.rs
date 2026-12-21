//! Importing PDFs through the `pdf-parser` sidecar (architecture.md, sections 5.1 and 6.7).
//!
//! [`Sidecar`] is the connection to the Python program, over MCP stdio. [`import_pdf`]
//! parses a file with it and saves the Document and the pictures cut out of the PDF.
//! The sidecar only gets paths: no API keys and no library access.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use paperz_core::arxiv::{ArxivId, ArxivMetadata};
use paperz_core::assets;
use paperz_core::cache::{self, CachedParse, ParseKey, hash_fields};
use paperz_core::carry_over::CarryOver;
use paperz_core::layout::{Layout, Region};
use paperz_core::library::{Library, LibraryError};
use paperz_core::schema::{Block, Document, SCHEMA_VERSION};
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CallToolResult, ClientRequest,
    ProgressNotificationParam, ServerResult,
};
use rmcp::service::{NotificationContext, PeerRequestOptions, RunningService};
use rmcp::transport::{IntoTransport, TokioChildProcess};
use rmcp::{ClientHandler, RoleClient, ServiceError, ServiceExt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, mpsc};

/// The largest PDF that is imported, the same as for arXiv downloads.
pub const MAX_PDF_BYTES: u64 = 256 * 1024 * 1024;
/// How long the sidecar may be silent. It reports progress after every page.
const SILENCE: Duration = Duration::from_secs(180);
/// How long it may take to start: Python and its libraries, possibly from a slow disk.
const START: Duration = Duration::from_secs(120);
/// A whole Document is one line of JSON.
const MAX_ANSWER_BYTES: usize = 256 * 1024 * 1024;
/// A PDF starts with this, possibly after some other bytes.
const MAGIC: &[u8] = b"%PDF-";
const MAGIC_WITHIN: usize = 1024;

/// Errors from the sidecar.
#[derive(Debug, thiserror::Error)]
pub enum SidecarError {
    /// No `pdf-parser` program is configured.
    #[error("this paper is only available as a PDF, and no PDF parser is set up")]
    NotSetUp,
    #[error("could not start the PDF parser: {0}")]
    Start(#[source] io::Error),
    #[error("could not connect to the PDF parser: {0}")]
    Connect(String),
    #[error("the PDF parser uses Document schema {found}, not {SCHEMA_VERSION}")]
    SchemaVersion { found: u32 },
    #[error("the PDF parser stopped: {0}")]
    Call(#[from] ServiceError),
    /// The file cannot be parsed; the message is for the user.
    #[error("{0}")]
    Refused(String),
    #[error("unexpected answer from the PDF parser: {0}")]
    Answer(String),
}

/// Errors importing a PDF.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("{path} is not a PDF file")]
    NotAPdf { path: PathBuf },
    #[error("{path} is larger than {} MiB", MAX_PDF_BYTES / 1024 / 1024)]
    TooLarge { path: PathBuf },
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Sidecar(#[from] SidecarError),
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Pages parsed so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct PageProgress {
    pub done: u32,
    pub total: u32,
}

/// Something the parser could not read well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfWarning {
    /// Such as `garbled_text` or `many_formulas`.
    pub code: String,
    pub message: String,
}

/// The result of importing one PDF.
#[derive(Debug, Clone, Serialize)]
pub struct PdfImport {
    pub document: Document,
    pub warnings: Vec<PdfWarning>,
    /// The parse came from `parse_cache` (same file, same parser version).
    pub from_parse_cache: bool,
    /// What happened to the translations of an earlier import.
    pub translations: CarryOver,
}

#[derive(Debug, Deserialize)]
struct Capabilities {
    parser: String,
    version: String,
    schema_version: u32,
    /// Whether it reads words in pictures (the parser's `full` extra).
    #[serde(default)]
    ocr: bool,
}

#[derive(Debug, Deserialize)]
struct Parse {
    document: Document,
    warnings: Vec<PdfWarning>,
    /// Not cached: it is kept in the paper's folder instead (`layout.json`).
    #[serde(default)]
    layout: Option<Layout>,
}

/// What [`Sidecar::strip_text`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Stripped {
    /// Text objects taken off the pages.
    pub removed: u32,
    /// Pages that changed.
    pub pages: u32,
}

/// Receives the sidecar's progress notifications.
#[derive(Debug)]
struct Handler {
    progress: mpsc::UnboundedSender<ProgressNotificationParam>,
}

impl ClientHandler for Handler {
    async fn on_progress(
        &self,
        params: ProgressNotificationParam,
        _: NotificationContext<RoleClient>,
    ) {
        // Nobody listens once the sidecar is dropped.
        let _ = self.progress.send(params);
    }
}

/// The `pdf-parser` the installed app ships, in the folder of that name next to the running
/// program (`cargo run -p xtask -- build-sidecar`, `src-tauri/tauri.bundle.json`).
pub fn bundled_parser() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let program = exe
        .parent()?
        .join("pdf-parser")
        .join(format!("pdf-parser{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

/// A running `pdf-parser`. It parses one file at a time; further calls wait.
/// The program is stopped when this is dropped.
#[derive(Debug)]
pub struct Sidecar {
    service: RunningService<RoleClient, Handler>,
    progress: Mutex<mpsc::UnboundedReceiver<ProgressNotificationParam>>,
    parser: String,
    version: String,
    ocr: bool,
}

/// What [`Sidecar::clean_image`] and [`Sidecar::raster_patches`] wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Written {
    pub written: u32,
}

impl Sidecar {
    /// Starts `command`, which must speak MCP over stdio.
    pub async fn spawn(mut command: tokio::process::Command) -> Result<Self, SidecarError> {
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command.kill_on_drop(true);
        let (transport, _) = TokioChildProcess::builder(command)
            .max_line_length(MAX_ANSWER_BYTES)
            .spawn()
            .map_err(SidecarError::Start)?;
        Self::connect(transport).await
    }

    /// Connects over `transport` and checks that the sidecar writes our Document schema.
    pub async fn connect<T, E, A>(transport: T) -> Result<Self, SidecarError>
    where
        T: IntoTransport<RoleClient, E, A>,
        E: std::error::Error + Send + Sync + 'static,
    {
        let (sender, receiver) = mpsc::unbounded_channel();
        let handler = Handler { progress: sender };
        let service = tokio::time::timeout(START, handler.serve(transport))
            .await
            .map_err(|_| SidecarError::Connect("it did not answer".to_owned()))?
            .map_err(|e| SidecarError::Connect(e.to_string()))?;
        let mut sidecar = Self {
            service,
            progress: Mutex::new(receiver),
            parser: String::new(),
            version: String::new(),
            ocr: false,
        };
        let found: Capabilities = sidecar.call("capabilities", Map::new(), |_| {}).await?;
        if found.schema_version != SCHEMA_VERSION {
            return Err(SidecarError::SchemaVersion {
                found: found.schema_version,
            });
        }
        sidecar.parser = found.parser;
        // The cache key must change with everything that changes the output.
        // Reading pictures adds labels.
        let ocr = if found.ocr { "+ocr" } else { "" };
        sidecar.version = format!("{}+schema{SCHEMA_VERSION}{ocr}", found.version);
        sidecar.ocr = found.ocr;
        Ok(sidecar)
    }

    /// Stops the program and waits for it to end.
    pub async fn close(self) {
        if let Err(error) = self.service.cancel().await {
            tracing::warn!(%error, "the PDF parser did not stop cleanly");
        }
    }

    async fn parse(
        &self,
        path: &Path,
        assets_dir: &Path,
        on_progress: impl FnMut(PageProgress),
    ) -> Result<Parse, SidecarError> {
        let arguments = Map::from_iter([
            ("path".to_owned(), json!(path_text(path)?)),
            ("assets_dir".to_owned(), json!(path_text(assets_dir)?)),
        ]);
        self.call("parse_pdf", arguments, on_progress).await
    }

    /// Writes a copy of the PDF at `path` to `out` without the text inside `regions`.
    pub async fn strip_text(
        &self,
        path: &Path,
        out: &Path,
        regions: &[Region],
    ) -> Result<Stripped, SidecarError> {
        let arguments = Map::from_iter([
            ("path".to_owned(), json!(path_text(path)?)),
            ("out_path".to_owned(), json!(path_text(out)?)),
            ("regions".to_owned(), json!(regions)),
        ]);
        self.call("strip_text", arguments, |_| {}).await
    }

    /// Whether the parser reads words in pictures (OCR, its `full` extra).
    pub fn ocr(&self) -> bool {
        self.ocr
    }

    /// Writes a PNG copy of the picture at `path` to `out` with the words inside `regions`
    /// painted over. Needs [`Self::ocr`].
    pub async fn clean_image(
        &self,
        path: &Path,
        out: &Path,
        regions: &[Region],
    ) -> Result<Written, SidecarError> {
        let arguments = Map::from_iter([
            ("path".to_owned(), json!(path_text(path)?)),
            ("out_path".to_owned(), json!(path_text(out)?)),
            ("regions".to_owned(), json!(regions)),
        ]);
        self.call("clean_image", arguments, |_| {}).await
    }

    /// Writes each patch of the PDF at `path` into `out_dir`, its label painted over.
    /// Needs [`Self::ocr`].
    pub async fn raster_patches(
        &self,
        path: &Path,
        out_dir: &Path,
        patches: &[paperz_core::export::overlay::Patch],
    ) -> Result<Written, SidecarError> {
        let arguments = Map::from_iter([
            ("path".to_owned(), json!(path_text(path)?)),
            ("out_dir".to_owned(), json!(path_text(out_dir)?)),
            ("patches".to_owned(), json!(patches)),
        ]);
        self.call("raster_patches", arguments, |_| {}).await
    }

    pub(crate) async fn call<T: DeserializeOwned>(
        &self,
        tool: &'static str,
        arguments: Map<String, Value>,
        mut on_progress: impl FnMut(PageProgress),
    ) -> Result<T, SidecarError> {
        let mut progress = self.progress.lock().await;
        let request = ClientRequest::CallToolRequest(CallToolRequest::new(
            CallToolRequestParams::new(tool).with_arguments(arguments),
        ));
        let options = PeerRequestOptions::with_timeout(SILENCE).reset_timeout_on_progress();
        let handle = self
            .service
            .send_cancellable_request(request, options)
            .await?;
        let token = handle.progress_token.clone();
        let mut report = |p: ProgressNotificationParam| {
            // Others belong to an earlier call that was given up.
            if p.progress_token == token {
                on_progress(PageProgress {
                    done: pages(p.progress),
                    total: pages(p.total.unwrap_or_default()),
                });
            }
        };
        let response = handle.await_response();
        tokio::pin!(response);
        let response = loop {
            tokio::select! {
                biased;
                Some(p) = progress.recv() => report(p),
                response = &mut response => break response?,
            }
        };
        while let Ok(p) = progress.try_recv() {
            report(p);
        }
        match response {
            ServerResult::CallToolResult(result) => answer(result),
            _ => Err(SidecarError::Answer("not a tool result".to_owned())),
        }
    }
}

pub(crate) fn path_text(path: &Path) -> Result<String, SidecarError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| SidecarError::Refused(format!("{}: unsupported file name", path.display())))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn pages(number: f64) -> u32 {
    // Saturates; pages are small whole numbers.
    number as u32
}

fn answer<T: DeserializeOwned>(result: CallToolResult) -> Result<T, SidecarError> {
    if result.is_error == Some(true) {
        let text: Vec<&str> = result
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.as_str()))
            .collect();
        return Err(SidecarError::Refused(text.join("\n")));
    }
    let value = result
        .structured_content
        .ok_or_else(|| SidecarError::Answer("no structured content".to_owned()))?;
    serde_json::from_value(value).map_err(|e| SidecarError::Answer(e.to_string()))
}

/// Imports the PDF at `path` into `library`.
///
/// The `doc_id` is `sha256:` of the file, so importing the same file again replaces the
/// Document and keeps its translations. The library keeps a copy of the PDF as
/// `source/source.pdf`. The parse is cached by file hash and parser version. If the
/// import fails, the library is left as it was.
pub async fn import_pdf(
    library: &Library,
    sidecar: &Sidecar,
    path: &Path,
    on_progress: impl FnMut(PageProgress),
) -> Result<PdfImport, PdfError> {
    let path = std::path::absolute(path).map_err(io_error(path))?;
    let bytes = read_pdf(&path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let identify = |document: &mut Document| document.source.reference = name.into_owned();
    import_file(library, sidecar, &path, &bytes, identify, on_progress).await
}

/// Imports a PDF downloaded from arXiv. Title and authors come from arXiv, because the
/// parser can only guess them from the layout.
pub(crate) async fn import_arxiv_pdf(
    library: &Library,
    sidecar: &Sidecar,
    id: &ArxivId,
    metadata: &ArxivMetadata,
    bytes: &[u8],
    on_progress: impl FnMut(PageProgress),
) -> Result<PdfImport, PdfError> {
    // Next to the papers, and named after the paper, for the sidecar's messages.
    let name = format!("{}.download.tmp", hash_fields(&[bytes]));
    let staging = Staging::new(library.paths().papers().join(name))?;
    let path = staging
        .0
        .join(format!("{}.pdf", id.to_string().replace('/', "_")));
    std::fs::write(&path, bytes).map_err(io_error(&path))?;
    let identify = |document: &mut Document| {
        document.source.reference = id.to_string();
        if !metadata.title.is_empty() {
            document.title.clone_from(&metadata.title);
        }
        if !metadata.authors.is_empty() {
            document.authors.clone_from(&metadata.authors);
        }
    };
    import_file(library, sidecar, &path, bytes, identify, on_progress).await
}

/// Imports the PDF at `path`, which holds `bytes`. `identify` fills in what does not come
/// from the file's content, so it is not cached: the same file can be imported under
/// another name.
async fn import_file(
    library: &Library,
    sidecar: &Sidecar,
    path: &Path,
    bytes: &[u8],
    identify: impl FnOnce(&mut Document),
    on_progress: impl FnMut(PageProgress),
) -> Result<PdfImport, PdfError> {
    let file_hash = hash_fields(&[bytes]);
    let doc_id = format!("sha256:{file_hash}");
    let paths = library.paths();
    let assets_dir = paths.assets_dir(&doc_id).map_err(LibraryError::from)?;
    let source_dir = paths.source_dir(&doc_id).map_err(LibraryError::from)?;
    let layout_path = paths.layout(&doc_id).map_err(LibraryError::from)?;
    let key = ParseKey {
        file_sha256: &file_hash,
        parser: &sidecar.parser,
        parser_version: &sidecar.version,
    };

    // The layout is not in the cache: without it in the paper's folder, parse again.
    let cached = if layout_path.is_file() {
        cached_parse(library, &key, &doc_id, &assets_dir).await?
    } else {
        None
    };
    let from_parse_cache = cached.is_some();
    let mut parse = match cached {
        Some(hit) => hit,
        None => {
            // Next to the papers, so that nothing is left in the library on failure.
            let staging = Staging::new(paths.papers().join(format!("{file_hash}.tmp")))?;
            let parse = sidecar.parse(path, &staging.0, on_progress).await?;
            if parse.document.doc_id != doc_id {
                return Err(SidecarError::Answer("it parsed another file".to_owned()).into());
            }
            assets::collect(&parse.document, &staging.0, &assets_dir)
                .map_err(io_error(&assets_dir))?;
            parse
                .layout
                .clone()
                .unwrap_or_default()
                .save(&layout_path)
                .map_err(io_error(&layout_path))?;
            store_parse(library, &key, &parse).await?;
            parse
        }
    };
    identify(&mut parse.document);
    std::fs::create_dir_all(&source_dir).map_err(io_error(&source_dir))?;
    let copy = source_dir.join("source.pdf");
    std::fs::write(&copy, bytes).map_err(io_error(&copy))?;
    let translations = library.save_document(&parse.document).await?;
    tracing::info!(doc_id, from_parse_cache, "imported a PDF");
    Ok(PdfImport {
        document: parse.document,
        warnings: parse.warnings,
        from_parse_cache,
        translations,
    })
}

/// A directory that is removed again, whatever happens.
struct Staging(PathBuf);

impl Staging {
    fn new(path: PathBuf) -> Result<Self, PdfError> {
        if path.exists() {
            std::fs::remove_dir_all(&path).map_err(io_error(&path))?;
        }
        std::fs::create_dir_all(&path).map_err(io_error(&path))?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(path = %self.0.display(), %error, "could not remove a temporary directory");
        }
    }
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> PdfError + '_ {
    move |source| PdfError::Io {
        path: path.to_owned(),
        source,
    }
}

fn read_pdf(path: &Path) -> Result<Vec<u8>, PdfError> {
    let size = std::fs::metadata(path).map_err(io_error(path))?.len();
    if size > MAX_PDF_BYTES {
        return Err(PdfError::TooLarge {
            path: path.to_owned(),
        });
    }
    let bytes = std::fs::read(path).map_err(io_error(path))?;
    let start = &bytes[..bytes.len().min(MAGIC_WITHIN)];
    if !start.windows(MAGIC.len()).any(|w| w == MAGIC) {
        return Err(PdfError::NotAPdf {
            path: path.to_owned(),
        });
    }
    Ok(bytes)
}

/// A cached parse for `key`. An entry that cannot be read any more, or whose pictures
/// are gone (only the sidecar can make them again), counts as a miss.
async fn cached_parse(
    library: &Library,
    key: &ParseKey<'_>,
    doc_id: &str,
    assets_dir: &Path,
) -> Result<Option<Parse>, sqlx::Error> {
    let Some(hit) = cache::get_parse(library.store(), key).await? else {
        return Ok(None);
    };
    let document = serde_json::from_str::<Document>(&hit.document_json);
    let warnings = serde_json::from_str(&hit.warnings_json);
    let (Ok(document), Ok(warnings)) = (document, warnings) else {
        tracing::warn!(doc_id, "ignoring unreadable parse cache entry");
        return Ok(None);
    };
    let blocks = document.sections.iter().flat_map(|s| &s.blocks);
    let complete = blocks
        .filter_map(|b| match b {
            Block::Figure { asset, .. } => asset.as_deref(),
            _ => None,
        })
        .all(|asset| assets::locate(assets_dir, asset).is_some());
    Ok((complete && document.doc_id == doc_id).then_some(Parse {
        document,
        warnings,
        layout: None,
    }))
}

async fn store_parse(
    library: &Library,
    key: &ParseKey<'_>,
    parse: &Parse,
) -> Result<(), sqlx::Error> {
    let (Ok(document_json), Ok(warnings_json)) = (
        serde_json::to_string(&parse.document),
        serde_json::to_string(&parse.warnings),
    ) else {
        // Cannot happen for these types; the import would still succeed, just uncached.
        tracing::warn!("could not serialize the parse result; not cached");
        return Ok(());
    };
    let parse = CachedParse {
        document_json,
        warnings_json,
    };
    cache::put_parse(library.store(), key, &parse).await
}
