//! arXiv import tests. No network: every response is recorded.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use paperz_core::arxiv::{
    self, ArxivClient, ArxivError, ArxivId, Fetch, FetchResponse, UnpackLimits, Unpacked,
};
use paperz_core::library::Library;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures");

fn fixture(path: &str) -> Vec<u8> {
    let full = Path::new(FIXTURES).join(path);
    std::fs::read(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

fn id(s: &str) -> ArxivId {
    s.parse().unwrap_or_else(|e| panic!("{e}"))
}

// ---------- recorded responses ----------

#[derive(Default)]
struct Recorded {
    responses: HashMap<String, FetchResponse>,
    requests: Mutex<Vec<String>>,
}

impl Recorded {
    fn with(mut self, url: String, status: u16, body: Vec<u8>) -> Self {
        self.responses.insert(url, FetchResponse { status, body });
        self
    }

    fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

impl Fetch for Recorded {
    async fn get(&self, url: &str, max_bytes: u64) -> Result<FetchResponse, ArxivError> {
        self.requests
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(url.to_owned());
        let response = self
            .responses
            .get(url)
            .cloned()
            .ok_or_else(|| ArxivError::Network(format!("unrecorded URL {url}")))?;
        if response.body.len() as u64 > max_bytes {
            return Err(ArxivError::TooLarge);
        }
        Ok(response)
    }
}

fn client(recorded: Recorded) -> ArxivClient<Recorded> {
    ArxivClient::with_fetch(recorded, Duration::ZERO)
}

// ---------- archives ----------

fn tar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (path, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        builder
            .append_data(&mut header, path, *data)
            .unwrap_or_else(|e| panic!("tar {path}: {e}"));
    }
    builder.into_inner().unwrap_or_else(|e| panic!("tar: {e}"))
}

/// A tar entry with a raw name the `tar` builder would refuse to write.
fn tar_with_raw_name(name: &[u8], data: &[u8]) -> Vec<u8> {
    let mut header = tar::Header::new_old();
    {
        let old = header.as_old_mut();
        old.name[..name.len()].copy_from_slice(name);
    }
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_entry_type(tar::EntryType::Regular);
    header.set_cksum();
    let mut builder = tar::Builder::new(Vec::new());
    builder
        .append(&header, data)
        .unwrap_or_else(|e| panic!("tar: {e}"));
    let mut bytes = builder.into_inner().unwrap_or_else(|e| panic!("tar: {e}"));
    // Old-style headers have no "ustar" magic; add it so the archive is recognized.
    bytes[257..263].copy_from_slice(b"ustar\0");
    bytes[263..265].copy_from_slice(b"00");
    let mut header_bytes = [0u8; 512];
    header_bytes.copy_from_slice(&bytes[..512]);
    header_bytes[148..156].copy_from_slice(b"        ");
    let sum: u32 = header_bytes.iter().map(|&b| u32::from(b)).sum();
    let cksum = format!("{sum:06o}\0 ");
    bytes[148..156].copy_from_slice(cksum.as_bytes());
    bytes
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder
        .write_all(bytes)
        .unwrap_or_else(|e| panic!("gzip: {e}"));
    encoder.finish().unwrap_or_else(|e| panic!("gzip: {e}"))
}

fn synthetic_source() -> Vec<u8> {
    let main = fixture("latex/synthetic-short/main.tex");
    let bbl = fixture("latex/synthetic-short/main.bbl");
    let method = fixture("latex/synthetic-short/sections/method.tex");
    gzip(&tar_of(&[
        ("main.tex", &main),
        ("main.bbl", &bbl),
        ("sections/method.tex", &method),
        ("figures/README.txt", b"not latex"),
    ]))
}

async fn open_library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("open library: {e}"));
    (dir, library)
}

fn recorded_paper(source: Vec<u8>) -> Recorded {
    let (api, _) = arxiv::urls(&id("2401.00001"));
    let (_, eprint) = arxiv::urls(&id("2401.00001v2"));
    Recorded::default()
        .with(api, 200, fixture("arxiv/feed-2401.00001v2.xml"))
        .with(eprint, 200, source)
}

// ---------- metadata ----------

#[test]
fn parses_the_atom_feed() {
    let xml =
        String::from_utf8(fixture("arxiv/feed-2401.00001v2.xml")).unwrap_or_else(|e| panic!("{e}"));
    let meta = arxiv::parse_feed(&xml).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(meta.id.to_string(), "2401.00001v2");
    assert_eq!(meta.title, "FastAttn: Linear-Time Attention & Friends");
    assert_eq!(meta.authors, ["Ada Example", "Alan O'Sample"]);
    assert_eq!(
        meta.summary,
        "We present FastAttn, an attention mechanism with linear complexity."
    );
    assert_eq!(meta.published, "2024-01-01T09:00:00Z");
}

#[test]
fn empty_and_error_feeds_are_errors() {
    let empty = String::from_utf8(fixture("arxiv/feed-empty.xml")).unwrap_or_default();
    assert!(matches!(
        arxiv::parse_feed(&empty),
        Err(ArxivError::NotFound)
    ));
    let error = String::from_utf8(fixture("arxiv/feed-error.xml")).unwrap_or_default();
    assert!(matches!(
        arxiv::parse_feed(&error),
        Err(ArxivError::Api(msg)) if msg == "incorrect id format for bad"
    ));
    assert!(matches!(
        arxiv::parse_feed("<feed><entry>"),
        Err(ArxivError::Feed(_)) | Err(ArxivError::NotFound)
    ));
}

#[tokio::test]
async fn http_statuses_map_to_errors() {
    let (api, _) = arxiv::urls(&id("2401.00002"));
    let (api3, _) = arxiv::urls(&id("2401.00003"));
    let (api4, _) = arxiv::urls(&id("2401.00004"));
    let client = client(
        Recorded::default()
            .with(api, 404, vec![])
            .with(api3, 503, vec![])
            .with(api4, 500, vec![]),
    );
    assert!(matches!(
        client.metadata(&id("2401.00002")).await,
        Err(ArxivError::NotFound)
    ));
    assert!(matches!(
        client.metadata(&id("2401.00003")).await,
        Err(ArxivError::RateLimited)
    ));
    assert!(matches!(
        client.metadata(&id("2401.00004")).await,
        Err(ArxivError::Http { status: 500 })
    ));
}

#[tokio::test]
async fn requests_are_rate_limited() {
    let (api, _) = arxiv::urls(&id("2401.00001"));
    let feed = fixture("arxiv/feed-2401.00001v2.xml");
    let client = ArxivClient::with_fetch(
        Recorded::default().with(api, 200, feed),
        Duration::from_millis(150),
    );
    let start = std::time::Instant::now();
    for _ in 0..3 {
        client
            .metadata(&id("2401.00001"))
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }
    assert!(
        start.elapsed() >= Duration::from_millis(300),
        "{:?}",
        start.elapsed()
    );
}

// ---------- import ----------

#[tokio::test]
async fn imports_a_paper_end_to_end() {
    let (_dir, library) = open_library().await;
    let client = client(recorded_paper(synthetic_source()));
    let result = arxiv::import(&library, &client, "https://arxiv.org/abs/2401.00001")
        .await
        .unwrap_or_else(|e| panic!("import: {e}"));

    // Metadata first, then the exact version it describes.
    let (api, _) = arxiv::urls(&id("2401.00001"));
    let (_, eprint) = arxiv::urls(&id("2401.00001v2"));
    assert_eq!(client.fetch().requests(), [api, eprint]);

    let doc = &result.document;
    assert!(doc.doc_id.starts_with("sha256:"));
    assert_eq!(doc.source.reference, "2401.00001v2");
    assert_eq!(result.main_file, "main.tex");
    assert!(!doc.sections.is_empty());
    assert_eq!(
        result.metadata.title,
        "FastAttn: Linear-Time Attention & Friends"
    );

    let source_dir = library
        .paths()
        .source_dir(&doc.doc_id)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(source_dir.join("sections").join("method.tex").exists());
    assert!(!source_dir.with_extension("tmp").exists());
    let loaded = library
        .load_document(&doc.doc_id)
        .await
        .unwrap_or_else(|e| panic!("load: {e}"));
    assert_eq!(&loaded, doc);
}

#[tokio::test]
async fn reimporting_the_same_version_replaces_the_source() {
    let (_dir, library) = open_library().await;
    let client = client(recorded_paper(synthetic_source()));
    let first = arxiv::import(&library, &client, "2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let second = arxiv::import(&library, &client, "arXiv:2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(first.document.doc_id, second.document.doc_id);
    let papers = paperz_core::library::list_papers(library.store())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(papers.len(), 1);

    // The second import reused the parse.
    assert!(!first.from_parse_cache);
    assert!(second.from_parse_cache);
    assert_eq!(first.document, second.document);
    assert_eq!(first.warnings, second.warnings);
    let source_dir = library
        .paths()
        .source_dir(&second.document.doc_id)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(source_dir.join("main.tex").exists());
}

#[tokio::test]
async fn unreadable_parse_cache_entries_are_ignored_and_replaced() {
    let (_dir, library) = open_library().await;
    let client = client(recorded_paper(synthetic_source()));
    let first = arxiv::import(&library, &client, "2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let pool = library.store().pool();
    sqlx::query("UPDATE parse_cache SET document_json = '{'")
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let second = arxiv::import(&library, &client, "2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!second.from_parse_cache);
    assert_eq!(first.document, second.document);
    let (count, version): (i64, String) = sqlx::query_as(
        "SELECT COUNT(*), MAX(parser_version) FROM parse_cache WHERE parser = 'latex'",
    )
    .fetch_one(pool)
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(count, 1);
    assert_eq!(
        version,
        format!(
            "{}+schema{}",
            paperz_core::latex::PARSER_VERSION,
            paperz_core::schema::SCHEMA_VERSION
        )
    );
    let third = arxiv::import(&library, &client, "2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(third.from_parse_cache);
}

#[tokio::test]
async fn single_gzipped_tex_without_title_uses_arxiv_metadata() {
    let (_dir, library) = open_library().await;
    let tex = b"\\documentclass{article}\n\\begin{document}\nHello world.\n\\end{document}\n";
    let client = client(recorded_paper(gzip(tex)));
    let result = arxiv::import(&library, &client, "2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(result.main_file, "main.tex");
    assert_eq!(
        result.document.title,
        "FastAttn: Linear-Time Attention & Friends"
    );
    assert_eq!(result.document.authors, ["Ada Example", "Alan O'Sample"]);
    assert!(
        !result
            .warnings
            .contains(&paperz_core::latex::LatexWarning::MissingTitle)
    );

    // A cached parse gets the same metadata fallbacks.
    let again = arxiv::import(&library, &client, "2401.00001")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(again.from_parse_cache);
    assert_eq!(again.document, result.document);
    assert_eq!(again.warnings, result.warnings);
}

#[tokio::test]
async fn figure_files_are_copied_into_assets() {
    let (_dir, library) = open_library().await;
    let tex = concat!(
        "\\documentclass{article}\n\\begin{document}\n\\begin{figure}",
        "\\includegraphics{fig/a}\\includegraphics{gone.png}\\includegraphics{../document.json}",
        "\\end{figure}\n\\end{document}\n"
    );
    let source = gzip(&tar_of(&[
        ("main.tex", tex.as_bytes()),
        ("fig/a.png", b"png bytes"),
        ("fig/unused.png", b"unused"),
    ]));
    let client = client(recorded_paper(source));
    // The second import takes the parse from the cache; the result is the same.
    for cached in [false, true] {
        let result = arxiv::import(&library, &client, "2401.00001")
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(result.from_parse_cache, cached);
        let dir = library
            .paths()
            .assets_dir(&result.document.doc_id)
            .unwrap_or_else(|e| panic!("{e}"));
        let copied = std::fs::read(dir.join("fig").join("a.png"));
        assert_eq!(copied.ok().as_deref(), Some(b"png bytes".as_slice()));
        assert!(!dir.join("fig").join("unused.png").exists());
        assert!(!dir.join("gone.png").exists());
        assert!(!dir.join("document.json").exists());
        assert!(!dir.with_extension("tmp").exists());
        // Stale files from an earlier import do not survive the next one.
        assert!(!dir.join("stale.png").exists());
        std::fs::write(dir.join("stale.png"), b"old").unwrap_or_else(|e| panic!("{e}"));
    }
}

#[tokio::test]
async fn pdf_only_papers_are_reported_and_leave_no_source() {
    let (dir, library) = open_library().await;
    let client = client(recorded_paper(b"%PDF-1.5 fake".to_vec()));
    let result = arxiv::import(&library, &client, "2401.00001").await;
    assert!(matches!(result, Err(ArxivError::PdfOnly { id }) if id == "2401.00001v2"));
    assert_eq!(files_in_papers(dir.path()), [""; 0]);
}

/// What the directories of the papers hold.
fn files_in_papers(data_dir: &Path) -> Vec<String> {
    std::fs::read_dir(data_dir.join("papers"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten())
        .filter_map(Result::ok)
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect()
}

#[tokio::test]
async fn a_download_knows_whether_it_is_a_pdf() {
    let pdf = b"%PDF-1.5 fake";
    let cases: [(Vec<u8>, Option<&[u8]>); 4] = [
        (pdf.to_vec(), Some(pdf)),
        (gzip(pdf), Some(pdf)),
        (synthetic_source(), None),
        (b"garbage".to_vec(), None),
    ];
    for (source, expected) in cases {
        let client = client(recorded_paper(source));
        let download = arxiv::download(&client, "2401.00001")
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(download.id.to_string(), "2401.00001v2");
        assert_eq!(download.metadata.authors, ["Ada Example", "Alan O'Sample"]);
        let found = download.pdf().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(found.as_deref(), expected);
    }
}

#[tokio::test]
async fn archives_with_escaping_paths_are_refused() {
    let (dir, library) = open_library().await;
    let evil = gzip(&tar_with_raw_name(b"../../evil.tex", b"pwned"));
    let client = client(recorded_paper(evil));
    let result = arxiv::import(&library, &client, "2401.00001").await;
    assert!(matches!(result, Err(ArxivError::UnsafePath(p)) if p == "../../evil.tex"));
    assert!(!dir.path().join("evil.tex").exists());
    assert!(!dir.path().join("papers").join("evil.tex").exists());
    // No half-unpacked staging directory is left behind.
    assert_eq!(files_in_papers(dir.path()), [""; 0]);
}

#[test]
fn links_are_skipped_and_limits_enforced() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let mut builder = tar::Builder::new(Vec::new());
    let mut link = tar::Header::new_gnu();
    link.set_entry_type(tar::EntryType::Symlink);
    link.set_size(0);
    builder
        .append_link(&mut link, "secrets.tex", "/etc/passwd")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut file = tar::Header::new_gnu();
    file.set_size(5);
    file.set_mode(0o644);
    builder
        .append_data(&mut file, "main.tex", &b"hello"[..])
        .unwrap_or_else(|e| panic!("{e}"));
    let bytes = builder.into_inner().unwrap_or_else(|e| panic!("{e}"));

    let out = arxiv::unpack(&bytes, &dir.path().join("a"), UnpackLimits::default())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        out,
        Unpacked::Files {
            files: vec!["main.tex".into()],
            skipped: vec!["secrets.tex".into()],
        }
    );
    assert!(!dir.path().join("a").join("secrets.tex").exists());

    let small = UnpackLimits {
        max_bytes: 4,
        max_files: 10,
    };
    assert!(matches!(
        arxiv::unpack(&bytes, &dir.path().join("b"), small),
        Err(ArxivError::TooLarge)
    ));
    let bomb = gzip(&vec![b'a'; 10_000]);
    assert!(matches!(
        arxiv::unpack(
            &bomb,
            &dir.path().join("c"),
            UnpackLimits {
                max_bytes: 100,
                max_files: 10
            }
        ),
        Err(ArxivError::TooLarge)
    ));
    assert!(matches!(
        arxiv::unpack(b"garbage", &dir.path().join("d"), UnpackLimits::default()),
        Err(ArxivError::UnknownFormat)
    ));
}

#[test]
fn main_tex_detection_prefers_real_documents() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join("sub")).unwrap_or_else(|e| panic!("{e}"));
    let doc = "\\documentclass{article}\n\\begin{document}\nx\n\\end{document}\n";
    let write = |p: &str, s: &str| {
        std::fs::write(root.join(p), s).unwrap_or_else(|e| panic!("{e}"));
    };
    write("section.tex", "Just a section.");
    write(
        "commented.tex",
        "% \\documentclass{article}\n% \\begin{document}\n",
    );
    write("sub/other.tex", doc);
    write("paper.tex", doc);
    let files: Vec<String> = ["section.tex", "commented.tex", "sub/other.tex", "paper.tex"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        arxiv::find_main_tex(root, &files).as_deref(),
        Some("paper.tex")
    );
    assert_eq!(
        arxiv::find_main_tex(root, &files[..3]).as_deref(),
        Some("sub/other.tex")
    );
    assert_eq!(arxiv::find_main_tex(root, &files[..2]), None);
}
