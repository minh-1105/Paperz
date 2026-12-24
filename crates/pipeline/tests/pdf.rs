//! Importing PDFs through a fake `pdf-parser` sidecar, over a real MCP connection in memory.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use paperz_core::arxiv::{self, ArxivClient, ArxivError, Fetch, FetchResponse};
use paperz_core::cache::hash_fields;
use paperz_core::labels::LabelMode;
use paperz_core::layout::{Layout, Region};
use paperz_core::library::Library;
use paperz_core::schema::{SCHEMA_VERSION, SourceKind};
use paperz_pipeline::arxiv::{ArxivImportError, ImportedPaper, import_arxiv};
use paperz_pipeline::pdf::{PageProgress, PdfError, PdfImport, Sidecar, SidecarError, import_pdf};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock,
    ProgressNotificationParam, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

const PDF: &[u8] = b"%PDF-1.5 a paper";

/// How the fake sidecar behaves.
#[derive(Clone)]
struct Fake {
    version: &'static str,
    schema_version: u32,
    /// Fails with this message.
    failure: Option<&'static str>,
    /// Reports this `doc_id` instead of the right one.
    doc_id: Option<&'static str>,
    parses: Arc<AtomicUsize>,
    /// The file the sidecar was asked to parse last.
    path: Arc<Mutex<PathBuf>>,
    /// Reads words in pictures: PNG figures have labels, and the PDF's figure has one.
    ocr: bool,
    /// The files `figure_labels` was asked about.
    read: Arc<Mutex<Vec<String>>>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            version: "1",
            schema_version: SCHEMA_VERSION,
            failure: None,
            doc_id: None,
            parses: Arc::default(),
            path: Arc::default(),
            ocr: false,
            read: Arc::default(),
        }
    }
}

impl Fake {
    async fn connect(&self) -> Result<Sidecar, SidecarError> {
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let server = self.clone();
        tokio::spawn(async move {
            if let Ok(running) = server.serve(theirs).await {
                let _ = running.waiting().await;
            }
        });
        Sidecar::connect(ours).await
    }

    fn parse(&self, arguments: &Value) -> Value {
        let path = Path::new(arguments["path"].as_str().unwrap_or_default());
        *self.path.lock().unwrap_or_else(|e| panic!("{e}")) = path.to_owned();
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{e}"));
        let assets = Path::new(arguments["assets_dir"].as_str().unwrap_or_default());
        std::fs::create_dir_all(assets).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(assets.join("figure-1.png"), b"png").unwrap_or_else(|e| panic!("{e}"));
        let doc_id = self.doc_id.map_or_else(
            || format!("sha256:{}", hash_fields(&[&bytes])),
            str::to_owned,
        );
        let mut answer = json!({
            "document": {
                "schema_version": SCHEMA_VERSION,
                "doc_id": doc_id,
                "source": { "kind": "pdf_basic", "ref": "source.pdf" },
                "title": "A Paper",
                "authors": ["Ada Example"],
                "sections": [{
                    "id": "s1", "heading": "Introduction", "level": 1,
                    "blocks": [
                        { "type": "paragraph", "id": "s1.b1", "text": "Some text.", "page": 1 },
                        { "type": "figure", "id": "s1.b2", "asset": "figure-1.png",
                          "caption": null, "page": 1 }
                    ]
                }],
                "placeholders": {},
                "references": []
            },
            "warnings": [{ "code": "empty_tables", "message": "1 table" }],
            "layout": {
                "pages": [{ "width": 612.0, "height": 792.0 }],
                "units": [{ "id": "s1.b1", "regions": [{ "page": 1, "x0": 72.0, "top": 100.0,
                    "x1": 300.0, "bottom": 130.0, "size": 10.0, "lines": 3 }] }]
            }
        });
        if self.ocr {
            answer["document"]["sections"][0]["blocks"][1]["labels"] = json!([{
                "id": "s1.b2.l1", "text": "Epoch", "kind": "raster",
                "bbox": { "page": 1, "x0": 200.0, "top": 400.0, "x1": 225.0, "bottom": 408.0 },
                "size": 8.0, "rotation": 0.0, "align": "center"
            }]);
            answer["layout"]["units"]
                .as_array_mut()
                .unwrap_or_else(|| panic!("units"))
                .push(
                    json!({ "id": "s1.b2.l1", "regions": [{ "page": 1, "x0": 200.0,
                    "top": 400.0, "x1": 225.0, "bottom": 408.0, "size": 8.0, "lines": 1 }],
                    "drawn": { "rotation": 0, "align": "center", "before": 40.0,
                               "after": 40.0, "in_form": false } }),
                );
        }
        answer
    }
}

impl ServerHandler for Fake {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if request.name == "capabilities" {
            return Ok(CallToolResult::structured(json!({
                "parser": "pdf_basic",
                "version": self.version,
                "schema_version": self.schema_version,
                "modes": ["basic"],
                "ocr": self.ocr,
            }))
            .into());
        }
        if request.name == "figure_labels" {
            let arguments = Value::Object(request.arguments.unwrap_or_default());
            let path = arguments["path"].as_str().unwrap_or_default();
            if !Path::new(path).is_file() {
                return Ok(CallToolResult::error(vec![ContentBlock::text("no such file")]).into());
            }
            self.read
                .lock()
                .unwrap_or_else(|e| panic!("{e}"))
                .push(path.to_owned());
            if path.ends_with(".png") {
                return Ok(CallToolResult::structured(json!({
                    "kind": "raster", "width": 100.0, "height": 80.0,
                    "labels": [
                        { "text": "Cat", "box": { "page": 1, "x0": 40.0, "top": 60.0, "x1": 52.0,
                          "bottom": 68.0 }, "size": 8.0,
                          "drawn": { "rotation": 0, "align": "center", "before": 20.0,
                                     "after": 20.0, "in_form": false } }
                    ]
                }))
                .into());
            }
            return Ok(CallToolResult::structured(json!({
                "width": 200.0, "height": 150.0,
                "labels": [
                    { "text": "Epoch", "box": { "page": 1, "x0": 90.0, "top": 135.0, "x1": 115.0,
                      "bottom": 143.0 }, "size": 8.0,
                      "drawn": { "rotation": 0, "align": "center", "before": 40.0, "after": 40.0,
                                 "in_form": false } },
                    { "text": "Loss value", "box": { "page": 1, "x0": 5.0, "top": 40.0, "x1": 13.0,
                      "bottom": 85.0 }, "size": 8.0,
                      "drawn": { "rotation": 90, "align": "center", "before": 10.0, "after": 10.0,
                                 "in_form": true } }
                ]
            }))
            .into());
        }
        if request.name == "raster_patches" || request.name == "clean_image" {
            if !self.ocr {
                return Ok(CallToolResult::error(vec![ContentBlock::text("no OCR")]).into());
            }
            let arguments = Value::Object(request.arguments.unwrap_or_default());
            let written = if let Some(patches) = arguments["patches"].as_array() {
                let dir = Path::new(arguments["out_dir"].as_str().unwrap_or_default());
                for patch in patches {
                    let name = patch["name"].as_str().unwrap_or_default();
                    std::fs::write(dir.join(format!("{name}.png")), b"png")
                        .unwrap_or_else(|e| panic!("{e}"));
                }
                patches.len()
            } else {
                let to = arguments["out_path"].as_str().unwrap_or_default();
                std::fs::write(to, b"cleaned").unwrap_or_else(|e| panic!("{e}"));
                1
            };
            return Ok(CallToolResult::structured(json!({ "written": written })).into());
        }
        if request.name == "strip_text" {
            let arguments = Value::Object(request.arguments.unwrap_or_default());
            let from = arguments["path"].as_str().unwrap_or_default();
            let to = arguments["out_path"].as_str().unwrap_or_default();
            std::fs::copy(from, to).unwrap_or_else(|e| panic!("{e}"));
            let regions = arguments["regions"].as_array().map_or(0, Vec::len);
            return Ok(
                CallToolResult::structured(json!({ "removed": regions, "pages": 1 })).into(),
            );
        }
        self.parses.fetch_add(1, Ordering::SeqCst);
        if let Some(message) = self.failure {
            return Ok(CallToolResult::error(vec![ContentBlock::text(message)]).into());
        }
        if let Some(token) = context.meta.get_progress_token() {
            for page in 1..=3 {
                let progress =
                    ProgressNotificationParam::new(token.clone(), f64::from(page)).with_total(3.0);
                let _ = context.peer.notify_progress(progress).await;
            }
        }
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        Ok(CallToolResult::structured(self.parse(&arguments)).into())
    }
}

struct Setup {
    dir: tempfile::TempDir,
    library: Library,
}

impl Setup {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let library = Library::open(dir.path().join("library"))
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        Self { dir, library }
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("{e}"));
        path
    }

    async fn import(&self, fake: &Fake, path: &Path) -> Result<PdfImport, PdfError> {
        let sidecar = fake.connect().await?;
        import_pdf(&self.library, &sidecar, path, |_| {}).await
    }

    fn papers(&self) -> usize {
        std::fs::read_dir(self.library.paths().papers()).map_or(0, Iterator::count)
    }
}

#[tokio::test]
async fn a_pdf_is_parsed_and_saved_with_its_pictures() {
    let setup = Setup::new().await;
    let fake = Fake::default();
    let sidecar = fake.connect().await.unwrap_or_else(|e| panic!("{e}"));
    let path = setup.file("My paper.pdf", PDF);
    let mut seen = Vec::new();
    let import = import_pdf(&setup.library, &sidecar, &path, |p| seen.push(p))
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let doc = &import.document;
    assert_eq!(doc.doc_id, format!("sha256:{}", hash_fields(&[PDF])));
    assert_eq!(doc.source.kind, SourceKind::PdfBasic);
    assert_eq!(doc.source.reference, "My paper.pdf");
    assert_eq!(import.warnings[0].code, "empty_tables");
    assert!(!import.from_parse_cache);
    let page = |done| PageProgress { done, total: 3 };
    assert_eq!(seen, [page(1), page(2), page(3)]);

    let stored = setup.library.load_document(&doc.doc_id).await;
    assert_eq!(&stored.unwrap_or_else(|e| panic!("{e}")), doc);
    let asset = setup.library.asset(&doc.doc_id, "figure-1.png");
    assert_eq!(asset.map(|a| a.media_type).ok(), Some("image/png"));
    // The library keeps its own copy, and nothing else.
    let source = setup.library.paths().source_dir(&doc.doc_id);
    let source = source.unwrap_or_else(|e| panic!("{e}")).join("source.pdf");
    assert_eq!(std::fs::read(&source).ok().as_deref(), Some(PDF));
    // The sidecar reads the user's file, so that its messages name that file.
    assert_eq!(*fake.path.lock().unwrap_or_else(|e| panic!("{e}")), path);
    let paper = source.ancestors().nth(2).unwrap_or(Path::new(""));
    let mut names: Vec<_> = std::fs::read_dir(paper)
        .unwrap_or_else(|e| panic!("{e}"))
        .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
        .collect();
    names.sort();
    assert_eq!(names, ["assets", "document.json", "layout.json", "source"]);
    let layout = setup.library.paths().layout(&doc.doc_id);
    let layout = Layout::load(&layout.unwrap_or_else(|e| panic!("{e}")));
    let layout = layout.ok().flatten().unwrap_or_else(|| panic!("no layout"));
    assert_eq!(layout.units[0].id, "s1.b1");
}

#[tokio::test]
async fn a_cached_parse_without_its_layout_is_made_again() {
    let setup = Setup::new().await;
    let fake = Fake::default();
    let path = setup.file("a.pdf", PDF);
    let first = setup.import(&fake, &path).await;
    let doc_id = first.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
    let layout = setup.library.paths().layout(&doc_id);
    let layout = layout.unwrap_or_else(|e| panic!("{e}"));
    std::fs::remove_file(&layout).unwrap_or_else(|e| panic!("{e}"));
    let second = setup.import(&fake, &path).await;
    assert_eq!(second.map(|i| i.from_parse_cache).ok(), Some(false));
    assert!(layout.is_file());
}

#[tokio::test]
async fn strip_text_sends_the_regions() {
    let setup = Setup::new().await;
    let sidecar = Fake::default()
        .connect()
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let from = setup.file("a.pdf", PDF);
    let to = setup.dir.path().join("out.pdf");
    let region = Region {
        page: 1,
        x0: 1.0,
        top: 2.0,
        x1: 3.0,
        bottom: 4.0,
        size: 10.0,
        indent: 0.0,
        color: None,
        lines: 1,
        bold: false,
    };
    let stripped = sidecar
        .strip_text(&from, &to, &[region.clone(), region])
        .await;
    assert_eq!(stripped.map(|s| s.removed).ok(), Some(2));
    assert!(to.is_file());
}

#[tokio::test]
async fn the_same_file_is_parsed_once_per_parser_version() {
    let setup = Setup::new().await;
    let fake = Fake::default();
    let first = setup.file("a.pdf", PDF);
    let again = setup.file("b.pdf", PDF);
    assert!(setup.import(&fake, &first).await.is_ok());
    let second = setup.import(&fake, &again).await;
    let second = second.unwrap_or_else(|e| panic!("{e}"));
    assert!(second.from_parse_cache);
    assert_eq!(second.document.source.reference, "b.pdf");
    assert_eq!(second.warnings[0].code, "empty_tables");
    assert_eq!(fake.parses.load(Ordering::SeqCst), 1);
    assert_eq!(setup.papers(), 1);

    let newer = Fake {
        version: "2",
        ..fake.clone()
    };
    let third = setup.import(&newer, &first).await;
    assert_eq!(third.map(|i| i.from_parse_cache).ok(), Some(false));
    assert_eq!(fake.parses.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_cached_parse_without_its_pictures_is_made_again() {
    let setup = Setup::new().await;
    let fake = Fake::default();
    let path = setup.file("a.pdf", PDF);
    let first = setup.import(&fake, &path).await;
    let doc_id = first.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
    let assets = setup.library.paths().assets_dir(&doc_id);
    std::fs::remove_dir_all(assets.unwrap_or_else(|e| panic!("{e}")))
        .unwrap_or_else(|e| panic!("{e}"));
    let second = setup.import(&fake, &path).await;
    assert_eq!(second.map(|i| i.from_parse_cache).ok(), Some(false));
    assert!(setup.library.asset(&doc_id, "figure-1.png").is_ok());
}

#[tokio::test]
async fn files_that_are_not_pdfs_do_not_reach_the_sidecar() {
    let setup = Setup::new().await;
    let fake = Fake::default();
    let text = setup.file("notes.pdf", b"plain text");
    let result = setup.import(&fake, &text).await;
    assert!(
        matches!(result, Err(PdfError::NotAPdf { .. })),
        "{result:?}"
    );
    let result = setup
        .import(&fake, &setup.dir.path().join("none.pdf"))
        .await;
    assert!(matches!(result, Err(PdfError::Io { .. })), "{result:?}");
    assert_eq!(fake.parses.load(Ordering::SeqCst), 0);
    assert_eq!(setup.papers(), 0);
}

#[tokio::test]
async fn the_sidecars_message_is_reported_and_nothing_is_saved() {
    let setup = Setup::new().await;
    let fake = Fake {
        failure: Some("a.pdf has no text"),
        ..Fake::default()
    };
    let result = setup.import(&fake, &setup.file("a.pdf", PDF)).await;
    let error = result.err().map(|e| e.to_string());
    assert_eq!(error.as_deref(), Some("a.pdf has no text"));
    assert_eq!(setup.papers(), 0);
}

#[tokio::test]
async fn a_failed_import_keeps_the_paper_already_there() {
    let setup = Setup::new().await;
    let path = setup.file("a.pdf", PDF);
    let first = setup.import(&Fake::default(), &path).await;
    let doc_id = first.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
    let broken = Fake {
        version: "2",
        failure: Some("no"),
        ..Fake::default()
    };
    assert!(setup.import(&broken, &path).await.is_err());
    assert!(setup.library.load_document(&doc_id).await.is_ok());
    assert!(setup.library.asset(&doc_id, "figure-1.png").is_ok());
}

#[tokio::test]
async fn a_sidecar_for_another_schema_is_refused() {
    let fake = Fake {
        schema_version: SCHEMA_VERSION + 1,
        ..Fake::default()
    };
    let result = fake.connect().await.map(|_| ());
    assert!(
        matches!(result, Err(SidecarError::SchemaVersion { .. })),
        "{result:?}"
    );
}

#[tokio::test]
async fn an_answer_about_another_file_is_refused() {
    let setup = Setup::new().await;
    let fake = Fake {
        doc_id: Some("sha256:00"),
        ..Fake::default()
    };
    let result = setup.import(&fake, &setup.file("a.pdf", PDF)).await;
    assert!(
        matches!(result, Err(PdfError::Sidecar(SidecarError::Answer(_)))),
        "{result:?}"
    );
    assert_eq!(setup.papers(), 0);
}

#[tokio::test]
async fn a_missing_program_is_an_error() {
    let command = tokio::process::Command::new("no-such-pdf-parser");
    let result = Sidecar::spawn(command).await.map(|_| ());
    assert!(matches!(result, Err(SidecarError::Start(_))), "{result:?}");
}

/// arXiv with one paper, whose source download is this.
struct Arxiv(&'static [u8]);

impl Fetch for Arxiv {
    async fn get(&self, url: &str, _max_bytes: u64) -> Result<FetchResponse, ArxivError> {
        let urls = |id: &str| arxiv::urls(&id.parse().unwrap_or_else(|e| panic!("{e}")));
        let body = if url == urls("2401.00001").0 {
            let feed = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/arxiv/feed-2401.00001v2.xml");
            std::fs::read(feed).unwrap_or_else(|e| panic!("{e}"))
        } else if url == urls("2401.00001v2").1 {
            self.0.to_vec()
        } else {
            return Err(ArxivError::NotFound);
        };
        Ok(FetchResponse { status: 200, body })
    }
}

impl Setup {
    async fn import_arxiv(
        &self,
        fake: &Fake,
        source: &'static [u8],
    ) -> Result<ImportedPaper, ArxivImportError> {
        let client = ArxivClient::with_fetch(Arxiv(source), Duration::ZERO);
        let start = || fake.connect();
        import_arxiv(&self.library, &client, "2401.00001", start, |_| {}).await
    }
}

#[tokio::test]
async fn an_arxiv_paper_without_latex_is_imported_from_its_pdf() {
    let setup = Setup::new().await;
    let fake = Fake::default();
    let paper = setup.import_arxiv(&fake, PDF).await;
    let Ok(ImportedPaper::Pdf { import, metadata }) = paper else {
        panic!("{paper:?}");
    };
    let doc = &import.document;
    assert_eq!(doc.doc_id, format!("sha256:{}", hash_fields(&[PDF])));
    assert_eq!(doc.source.kind, SourceKind::PdfBasic);
    assert_eq!(doc.source.reference, "2401.00001v2");
    // arXiv knows these; the parser only guesses them from the layout.
    assert_eq!(doc.title, "FastAttn: Linear-Time Attention & Friends");
    assert_eq!(doc.authors, ["Ada Example", "Alan O'Sample"]);
    assert_eq!(metadata.id.to_string(), "2401.00001v2");
    assert_eq!(import.warnings[0].code, "empty_tables");
    let stored = setup.library.load_document(&doc.doc_id).await;
    assert_eq!(&stored.unwrap_or_else(|e| panic!("{e}")), doc);
    assert!(setup.library.asset(&doc.doc_id, "figure-1.png").is_ok());
    let source = setup.library.paths().source_dir(&doc.doc_id);
    let source = source.unwrap_or_else(|e| panic!("{e}")).join("source.pdf");
    assert_eq!(std::fs::read(source).ok().as_deref(), Some(PDF));
    // The sidecar's messages name the file it read, so it has the paper's name.
    let path = fake.path.lock().unwrap_or_else(|e| panic!("{e}")).clone();
    assert!(path.ends_with("2401.00001v2.pdf"), "{}", path.display());
    assert_eq!(setup.papers(), 1);

    let again = setup.import_arxiv(&fake, PDF).await;
    let Ok(ImportedPaper::Pdf { import: again, .. }) = again else {
        panic!("{again:?}");
    };
    assert!(again.from_parse_cache);
    assert_eq!(again.document, import.document);
}

#[tokio::test]
async fn an_arxiv_paper_with_latex_does_not_start_the_sidecar() {
    let setup = Setup::new().await;
    // One gzipped TeX file.
    const TEX: &[u8] = include_bytes!("data/hello.tex.gz");
    let client = ArxivClient::with_fetch(Arxiv(TEX), Duration::ZERO);
    let start = || async { panic!("the sidecar was started") };
    let paper = import_arxiv(&setup.library, &client, "2401.00001", start, |_| {}).await;
    let Ok(ImportedPaper::Latex(import)) = paper else {
        panic!("{paper:?}");
    };
    assert_eq!(import.document.source.kind, SourceKind::ArxivLatex);
}

#[tokio::test]
async fn a_failed_import_of_an_arxiv_pdf_leaves_nothing_behind() {
    let setup = Setup::new().await;
    let fake = Fake {
        failure: Some("2401.00001v2.pdf has no text"),
        ..Fake::default()
    };
    let error = setup.import_arxiv(&fake, PDF).await.err();
    let error = error.map(|e| e.to_string());
    assert_eq!(error.as_deref(), Some("2401.00001v2.pdf has no text"));
    assert_eq!(setup.papers(), 0);
}

/// The real sidecar on the fixture. Needs `uv`; CI runs it with `-- --ignored`.
#[tokio::test]
#[ignore = "starts the Python sidecar with uv"]
async fn the_real_sidecar_parses_the_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut command = tokio::process::Command::new("uv");
    command
        .args(["run", "--project"])
        .arg(root.join("sidecars/pdf-parser"))
        .arg("pdf-parser");
    let setup = Setup::new().await;
    let sidecar = Sidecar::spawn(command)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let pdf = root.join("tests/fixtures/pdf/synthetic-two-column/main.pdf");
    let mut seen = Vec::new();
    let import = import_pdf(&setup.library, &sidecar, &pdf, |p| seen.push(p)).await;
    let doc = import.unwrap_or_else(|e| panic!("{e}")).document;
    assert_eq!(doc.title, "Linear-Time Attention for Long Documents");
    assert_eq!(doc.sections.len(), 7);
    assert_eq!(seen.last(), Some(&PageProgress { done: 2, total: 2 }));
    assert!(setup.library.asset(&doc.doc_id, "figure-1.png").is_ok());
    let layout = setup.library.paths().layout(&doc.doc_id);
    let layout = Layout::load(&layout.unwrap_or_else(|e| panic!("{e}")));
    let layout = layout.ok().flatten().unwrap_or_else(|| panic!("no layout"));
    let unit = layout
        .units
        .iter()
        .find(|u| u.id.ends_with(".b1"))
        .unwrap_or_else(|| panic!("no paragraph"));
    let out = setup.dir.path().join("stripped.pdf");
    let stripped = sidecar.strip_text(&pdf, &out, &unit.regions).await;
    assert!(stripped.map(|s| s.removed).unwrap_or_default() > 0);
    sidecar.close().await;
}

// ---------- a project in the PDF's own layout ----------

mod overlay_project {
    use std::time::Duration;

    use paperz_core::library::{self, MachineTranslation};
    use paperz_core::projects::{OriginalPdf, Projects};
    use paperz_core::translation::{TranslationMode, TranslationStatus};
    use std::collections::BTreeSet;

    use paperz_core::edits::{HumanSave, HumanTranslation, save_human_translation};
    use paperz_core::translation::TranslationOrigin;
    use paperz_pipeline::pdf_project::{
        EditProblem, EditRejected, FromPdfError, project_from_pdf, read_edits,
    };

    use super::*;

    async fn translate(setup: &Setup, doc_id: &str, block_id: &str, text: &str) {
        let translation = MachineTranslation {
            doc_id,
            block_id,
            text,
            model: "test",
            prompt_version: "test",
            mode: TranslationMode::Draft,
            status: TranslationStatus::Ok,
        };
        library::save_machine_translation(setup.library.store(), &translation, false)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }

    #[tokio::test]
    async fn translated_units_are_stripped_and_set_over_the_pages() {
        let setup = Setup::new().await;
        let fake = Fake::default();
        let path = setup.file("a.pdf", PDF);
        let doc = setup.import(&fake, &path).await;
        let doc_id = doc.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
        translate(&setup, &doc_id, "s1.b1", "Một đoạn văn.").await;
        let projects = Projects::new(setup.library.paths().projects());
        let made = project_from_pdf(
            &setup.library,
            &projects,
            None,
            || fake.connect(),
            &doc_id,
            "",
            LabelMode::Place,
            Duration::from_secs(60),
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(made.translated, 1);
        assert_eq!(made.compile, None);
        assert!(made.project.untrusted);
        assert_eq!(made.project.source_doc.as_deref(), Some(doc_id.as_str()));
        assert_eq!(made.project.original_pdf, Some(OriginalPdf::Paper));
        let dir = projects.dir(&made.project.id);
        assert_eq!(
            std::fs::read(dir.join("original.pdf")).ok().as_deref(),
            Some(PDF)
        );
        let tex = std::fs::read_to_string(dir.join("main.tex")).unwrap_or_default();
        assert!(
            tex.contains("\\begin{pztext}{s1.b1}\nMột đoạn văn.\n\\end{pztext}"),
            "{tex}"
        );
        let layout = std::fs::read_to_string(dir.join("paperz-layout.tex")).unwrap_or_default();
        assert!(layout.contains("\\pzbox{s1.b1}{page=1, "), "{layout}");
        assert!(dir.join("paperz-overlay.sty").is_file());
        // What main.tex holds, for reading the user's edits back.
        let written = std::fs::read_to_string(dir.join(".paperz/overlay.json")).unwrap_or_default();
        assert!(written.contains("\"s1.b1\""), "{written}");
        assert!(dir.join("fonts").is_dir());
    }

    /// The fake paper with `s1.b1` translated, made into a project; returns the setup, the
    /// project's ID and the paper's.
    async fn edited_project() -> (Setup, Projects, String, String) {
        let setup = Setup::new().await;
        let fake = Fake::default();
        let path = setup.file("a.pdf", PDF);
        let doc = setup.import(&fake, &path).await;
        let doc_id = doc.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
        translate(&setup, &doc_id, "s1.b1", "Một đoạn văn.").await;
        let projects = Projects::new(setup.library.paths().projects());
        let made = project_from_pdf(
            &setup.library,
            &projects,
            None,
            || fake.connect(),
            &doc_id,
            "",
            LabelMode::Place,
            Duration::from_secs(60),
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
        (setup, projects, made.project.id, doc_id)
    }

    fn edit_main(projects: &Projects, id: &str, from: &str, to: &str) {
        let path = projects.dir(id).join("main.tex");
        let tex = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(tex.contains(from), "{tex}");
        std::fs::write(path, tex.replace(from, to)).unwrap_or_else(|e| panic!("{e}"));
    }

    async fn stored(setup: &Setup, doc_id: &str) -> library::StoredTranslation {
        library::get_translation(setup.library.store(), doc_id, "s1.b1")
            .await
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("no translation"))
    }

    #[tokio::test]
    async fn edits_in_main_tex_are_saved_as_your_translation() {
        let (setup, projects, id, doc_id) = edited_project().await;
        let none = BTreeSet::new();
        let read = read_edits(&setup.library, &projects, &id, &none).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((read.saved.len(), read.unchanged), (0, 1));

        edit_main(&projects, &id, "Một đoạn văn.", "Một đoạn\\% văn   đã sửa.");
        let read = read_edits(&setup.library, &projects, &id, &none).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.saved, ["s1.b1"]);
        let now = stored(&setup, &doc_id).await;
        assert_eq!(now.text, "Một đoạn% văn đã sửa.");
        assert_eq!(now.origin, TranslationOrigin::Human);
        // Read again, nothing is new.
        let read = read_edits(&setup.library, &projects, &id, &none).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((read.saved.len(), read.unchanged), (0, 1));
    }

    #[tokio::test]
    async fn a_translation_you_changed_since_is_not_overwritten_unless_asked() {
        let (setup, projects, id, doc_id) = edited_project().await;
        // The user writes their own translation in PaperZ after making the project.
        let own = HumanTranslation {
            doc_id: &doc_id,
            block_id: "s1.b1",
            text: "Bản của tôi.",
            replaces: None,
            from_set_aside: None,
        };
        let saved = save_human_translation(setup.library.store(), &own).await;
        assert_eq!(saved.ok(), Some(HumanSave::Saved));
        edit_main(&projects, &id, "Một đoạn văn.", "Bản trong main.tex.");
        let none = BTreeSet::new();
        let read = read_edits(&setup.library, &projects, &id, &none).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert!(read.saved.is_empty());
        assert_eq!(read.conflicts.len(), 1);
        assert_eq!(read.conflicts[0].current, "Bản của tôi.");
        assert_eq!(read.conflicts[0].edited, "Bản trong main.tex.");
        assert_eq!(stored(&setup, &doc_id).await.text, "Bản của tôi.");

        let overwrite = BTreeSet::from(["s1.b1".to_owned()]);
        let read = read_edits(&setup.library, &projects, &id, &overwrite).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read.saved, ["s1.b1"]);
        assert_eq!(stored(&setup, &doc_id).await.text, "Bản trong main.tex.");
    }

    #[tokio::test]
    async fn edits_that_cannot_be_read_back_are_reported() {
        let (setup, projects, id, doc_id) = edited_project().await;
        let none = BTreeSet::new();
        edit_main(&projects, &id, "Một đoạn văn.", "Một \\textit{đoạn} văn.");
        let read = read_edits(&setup.library, &projects, &id, &none).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert!(
            matches!(read.rejected.as_slice(), [EditRejected { problem: EditProblem::Unreadable { .. }, line, .. }] if *line > 1),
            "{read:?}"
        );
        assert_eq!(stored(&setup, &doc_id).await.text, "Một đoạn văn.");

        edit_main(
            &projects,
            &id,
            "\\begin{pztext}{s1.b1}",
            "\\begin{pztext}{s1.b9}",
        );
        let read = read_edits(&setup.library, &projects, &id, &none).await;
        let read = read.unwrap_or_else(|e| panic!("{e}"));
        assert!(
            matches!(
                read.rejected.as_slice(),
                [EditRejected {
                    problem: EditProblem::Missing { .. },
                    ..
                }]
            ),
            "{read:?}"
        );
    }

    /// Imports the fake paper with a label read by OCR, translated, and makes its project
    /// with `fake`.
    /// Returns whether the label's patch was written, and `main.tex`.
    async fn raster_project(fake: &Fake, labels: LabelMode) -> (bool, String) {
        let setup = Setup::new().await;
        let reader = Fake {
            ocr: true,
            ..Fake::default()
        };
        let path = setup.file("a.pdf", PDF);
        let doc = setup.import(&reader, &path).await;
        let doc_id = doc.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
        translate(&setup, &doc_id, "s1.b2.l1", "Số vòng").await;
        let projects = Projects::new(setup.library.paths().projects());
        let made = project_from_pdf(
            &setup.library,
            &projects,
            None,
            || fake.connect(),
            &doc_id,
            "",
            labels,
            Duration::from_secs(60),
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
        let dir = projects.dir(&made.project.id);
        let tex = std::fs::read_to_string(dir.join("main.tex")).unwrap_or_default();
        let layout = std::fs::read_to_string(dir.join("paperz-layout.tex")).unwrap_or_default();
        (dir.join("pz-patches/s1-b2-l1.png").is_file(), tex + &layout)
    }

    #[tokio::test]
    async fn labels_read_by_ocr_are_set_over_a_painted_patch() {
        let fake = Fake {
            ocr: true,
            ..Fake::default()
        };
        let (patched, tex) = raster_project(&fake, LabelMode::Place).await;
        assert!(patched);
        assert!(tex.contains("file=pz-patches/s1-b2-l1.png}"), "{tex}");
        assert!(tex.contains("Số vòng"), "{tex}");
    }

    #[tokio::test]
    async fn without_ocr_labels_read_by_it_keep_their_words() {
        let (patched, tex) = raster_project(&Fake::default(), LabelMode::Place).await;
        assert!(!patched);
        assert!(!tex.contains("pz-patches"), "{tex}");
        assert!(!tex.contains("Số vòng"), "{tex}");
    }

    #[tokio::test]
    async fn label_modes_that_leave_the_figure_alone_paint_nothing() {
        let fake = Fake {
            ocr: true,
            ..Fake::default()
        };
        for labels in [LabelMode::KeyOnly, LabelMode::Keep] {
            let (patched, tex) = raster_project(&fake, labels).await;
            assert!(!patched);
            assert!(!tex.contains("pz-patches"), "{tex}");
        }
    }

    #[tokio::test]
    async fn papers_without_a_layout_or_not_from_a_pdf_are_refused() {
        let setup = Setup::new().await;
        let fake = Fake::default();
        let path = setup.file("a.pdf", PDF);
        let doc = setup.import(&fake, &path).await;
        let doc_id = doc.unwrap_or_else(|e| panic!("{e}")).document.doc_id;
        let layout = setup.library.paths().layout(&doc_id);
        std::fs::remove_file(layout.unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|e| panic!("{e}"));
        let projects = Projects::new(setup.library.paths().projects());
        let made = project_from_pdf(
            &setup.library,
            &projects,
            None,
            || fake.connect(),
            &doc_id,
            "",
            LabelMode::Place,
            Duration::from_secs(60),
        )
        .await;
        assert!(matches!(made, Err(FromPdfError::NoLayout)), "{made:?}");
        assert!(projects.list().map(|l| l.is_empty()).unwrap_or(false));

        let missing = project_from_pdf(
            &setup.library,
            &projects,
            None,
            || fake.connect(),
            "sha256:00",
            "",
            LabelMode::Place,
            Duration::from_secs(60),
        )
        .await;
        assert!(missing.is_err());
    }
}

mod figure_files {
    use paperz_core::latex::{DirSource, LatexMeta, parse_project};
    use paperz_core::schema::{Block, LabelKind};
    use paperz_pipeline::figure_files::finish_import;

    use super::*;

    const MAIN: &str = "\\documentclass{article}\n\\usepackage{graphicx}\n\\begin{document}\n\
\\section{Results}\n\\begin{figure}\n\\begin{subfigure}{\\linewidth}\n\
\\includegraphics{figs/plot}\n\
\\begin{tikzpicture}\\node{Input layer};\\end{tikzpicture}\n\
\\caption{A plot.}\n\\end{subfigure}\n\\end{figure}\n\
\\begin{figure}\\includegraphics{photo.png}\\caption{A photo.}\\end{figure}\n\
\\end{document}\n";

    fn source(setup: &Setup, with_pdf: bool) -> (PathBuf, paperz_core::schema::Document) {
        source_in(setup.dir.path().join("source"), with_pdf)
    }

    fn source_in(dir: PathBuf, with_pdf: bool) -> (PathBuf, paperz_core::schema::Document) {
        std::fs::create_dir_all(dir.join("figs")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dir.join("main.tex"), MAIN).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(dir.join("photo.png"), b"png").unwrap_or_else(|e| panic!("{e}"));
        if with_pdf {
            std::fs::write(dir.join("figs/plot.pdf"), PDF).unwrap_or_else(|e| panic!("{e}"));
        } else {
            std::fs::write(dir.join("figs/plot.png"), b"png").unwrap_or_else(|e| panic!("{e}"));
        }
        let meta = LatexMeta {
            doc_id: "sha256:abc".into(),
            source_ref: "test".into(),
        };
        let doc = parse_project(&DirSource::new(&dir), "main.tex", meta)
            .unwrap_or_else(|e| panic!("{e}"))
            .document;
        (dir, doc)
    }

    #[tokio::test]
    async fn the_words_of_included_pdf_figures_become_vector_labels() {
        let setup = Setup::new().await;
        let (dir, doc) = source(&setup, true);
        let fake = Fake::default();
        let doc = finish_import(&setup.library, || fake.connect(), &dir, doc).await;
        let figures: Vec<&Block> = doc
            .sections
            .iter()
            .flat_map(|s| &s.blocks)
            .filter(|b| matches!(b, Block::Figure { .. }))
            .collect();
        let plot = figures
            .iter()
            .find(|b| matches!(b, Block::Figure { asset: Some(a), .. } if a == "figs/plot.pdf"))
            .unwrap_or_else(|| panic!("{figures:?}"));
        let labels: Vec<(&str, &str, LabelKind)> = plot
            .labels()
            .iter()
            .map(|l| (l.id.as_str(), l.text.as_str(), l.kind))
            .collect();
        let id = plot.id();
        // After the TikZ label of the same figure.
        assert_eq!(
            labels,
            vec![
                (format!("{id}.l1").as_str(), "Input layer", LabelKind::Tikz),
                (format!("{id}.l2").as_str(), "Epoch", LabelKind::Vector),
                (format!("{id}.l3").as_str(), "Loss value", LabelKind::Vector),
            ]
        );
        let layout = Layout::load(
            &setup
                .library
                .paths()
                .layout("sha256:abc")
                .unwrap_or_else(|e| panic!("{e}")),
        )
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("no layout"));
        let file = layout.figure(id).unwrap_or_else(|| panic!("{layout:?}"));
        assert_eq!(
            (file.asset.as_str(), file.width, file.height),
            ("figs/plot.pdf", 200.0, 150.0)
        );
        let loss = layout
            .unit(&format!("{id}.l3"))
            .unwrap_or_else(|| panic!("{layout:?}"));
        assert_eq!(
            loss.drawn.as_ref().map(|d| (d.rotation, d.in_form)),
            Some((90, true))
        );
        assert_eq!(loss.regions[0].page, 1);
        assert!(layout.unit(&format!("{id}.l1")).is_none());
    }

    #[tokio::test]
    async fn without_figure_files_the_parser_is_not_started() {
        let setup = Setup::new().await;
        let dir = setup.dir.path().join("plain");
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            dir.join("main.tex"),
            "\\documentclass{article}\n\\begin{document}\nText.\n\\end{document}\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let meta = LatexMeta {
            doc_id: "sha256:abc".into(),
            source_ref: "test".into(),
        };
        let doc = parse_project(&DirSource::new(&dir), "main.tex", meta)
            .unwrap_or_else(|e| panic!("{e}"))
            .document;
        let before = doc.clone();
        let start = || -> std::future::Ready<Result<Sidecar, SidecarError>> {
            panic!("the sidecar was started")
        };
        let doc = finish_import(&setup.library, start, &dir, doc).await;
        assert_eq!(doc, before);
    }

    #[tokio::test]
    async fn pictures_are_read_only_with_ocr() {
        let setup = Setup::new().await;
        let (dir, doc) = source(&setup, false);
        let before = doc.clone();
        let fake = Fake::default();
        let doc = finish_import(&setup.library, || fake.connect(), &dir, doc).await;
        assert_eq!(doc, before);
        assert!(fake.read.lock().map(|r| r.is_empty()).unwrap_or(false));

        let fake = Fake {
            ocr: true,
            ..Fake::default()
        };
        let doc = finish_import(&setup.library, || fake.connect(), &dir, before).await;
        let photo = doc
            .sections
            .iter()
            .flat_map(|s| &s.blocks)
            .find(|b| matches!(b, Block::Figure { asset: Some(a), .. } if a == "photo.png"))
            .unwrap_or_else(|| panic!("no photo"));
        let labels: Vec<(&str, LabelKind)> = photo
            .labels()
            .iter()
            .map(|l| (l.text.as_str(), l.kind))
            .collect();
        assert_eq!(labels, [("Cat", LabelKind::Raster)]);
        assert_eq!(fake.read.lock().map(|r| r.len()).unwrap_or(0), 2);
    }

    #[tokio::test]
    async fn without_the_parser_the_paper_keeps_its_other_labels() {
        let setup = Setup::new().await;
        let (dir, doc) = source(&setup, true);
        let before = doc.clone();
        let start = || async { Err(SidecarError::NotSetUp) };
        let doc = finish_import(&setup.library, start, &dir, doc).await;
        assert_eq!(doc, before);
    }

    #[tokio::test]
    async fn a_project_from_source_sets_label_translations_over_copies_without_them() {
        use paperz_core::library::{self, MachineTranslation};
        use paperz_core::projects::Projects;
        use paperz_core::translation::{TranslationMode, TranslationStatus};
        use paperz_pipeline::source_project::project_from_source;

        let setup = Setup::new().await;
        let source_dir = setup
            .library
            .paths()
            .source_dir("sha256:abc")
            .unwrap_or_else(|e| panic!("{e}"));
        let (dir, doc) = source_in(source_dir, true);
        let fake = Fake {
            ocr: true,
            ..Fake::default()
        };
        let doc = finish_import(&setup.library, || fake.connect(), &dir, doc).await;
        setup
            .library
            .save_document(&doc)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let vector: Vec<String> = doc
            .sections
            .iter()
            .flat_map(|s| &s.blocks)
            .flat_map(|b| b.labels())
            .filter(|l| l.kind != LabelKind::Tikz)
            .map(|l| l.id.clone())
            .collect();
        assert_eq!(vector.len(), 3);
        for (id, text) in vector.iter().zip(["Số vòng", "Giá trị mất mát", "Con mèo"]) {
            let t = MachineTranslation {
                doc_id: "sha256:abc",
                block_id: id,
                text,
                model: "mock::m",
                prompt_version: "1",
                mode: TranslationMode::Draft,
                status: TranslationStatus::Ok,
            };
            library::save_machine_translation(setup.library.store(), &t, false)
                .await
                .unwrap_or_else(|e| panic!("{e}"));
        }
        let projects = Projects::new(setup.dir.path().join("projects"));
        let made = project_from_source(
            &setup.library,
            &projects,
            None,
            "sha256:abc",
            "",
            LabelMode::Place,
            Duration::from_secs(30),
            || fake.connect(),
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
        let project = projects.dir(&made.project.id);
        let main =
            std::fs::read_to_string(project.join("main.tex")).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            main.contains("\\pzfigure{}{pz-figures/figs-plot.pdf}{20000}"),
            "{main}"
        );
        assert!(main.contains("{Số vòng}"), "{main}");
        assert!(project.join("pz-figures/figs-plot.pdf").is_file());
        // The picture's word is painted over on a PNG copy.
        assert!(main.contains("{pz-figures/photo.png}"), "{main}");
        assert!(main.contains("{Con mèo}"), "{main}");
        assert_eq!(
            std::fs::read(project.join("pz-figures/photo.png"))
                .ok()
                .as_deref(),
            Some(&b"cleaned"[..])
        );
        assert_eq!(made.translated, 3);

        // All in the key: no copies to make, so the parser is not started.
        let caption = MachineTranslation {
            doc_id: "sha256:abc",
            block_id: vector[2].trim_end_matches(".l1"),
            text: "Một bức ảnh.",
            model: "mock::m",
            prompt_version: "1",
            mode: TranslationMode::Draft,
            status: TranslationStatus::Ok,
        };
        library::save_machine_translation(setup.library.store(), &caption, false)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let made = project_from_source(
            &setup.library,
            &projects,
            None,
            "sha256:abc",
            "",
            LabelMode::KeyOnly,
            Duration::from_secs(30),
            || async { panic!("the parser was started") },
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
        let project = projects.dir(&made.project.id);
        let main =
            std::fs::read_to_string(project.join("main.tex")).unwrap_or_else(|e| panic!("{e}"));
        assert!(main.contains("Một bức ảnh. Chữ trong hình: "), "{main}");
        assert!(main.contains(": Con mèo.}"), "{main}");
        assert!(!project.join("pz-figures").exists());
    }
}
