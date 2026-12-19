//! Tools called through a real MCP client over an in-memory transport, on a
//! temporary library. No network: arXiv responses are recorded.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use paperz_core::academic::{AcademicClient, urls};
use paperz_core::arxiv::{self, ArxivClient, ArxivError, Fetch, FetchResponse};
use paperz_core::glossary::storage::{self as glossary_storage, TermInput, TermStatus};
use paperz_core::library::Library;
use paperz_core::translation::TranslationMode;
use paperz_llm::MemoryKeys;
use paperz_llm::testing::{FakeResponse, FakeServer};
use paperz_pipeline::config;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};

use crate::server::PaperzServer;

const PAPER: &str = "\\documentclass{article}\\title{Tiny Paper}\\author{A. Doe}\n\\begin{document}\n\\section{Intro}\nAttention is $x$.\n\n\\section{Method}\nWe measure $y$.\n\\end{document}\n";

struct Recorded;

impl Fetch for Recorded {
    async fn get(&self, url: &str, _max_bytes: u64) -> Result<FetchResponse, ArxivError> {
        let id = |s: &str| s.parse().unwrap_or_else(|e| panic!("{e}"));
        let (api, _) = arxiv::urls(&id("2401.00001"));
        let (_, source) = arxiv::urls(&id("2401.00001v2"));
        let body = if url == api {
            let feed = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/arxiv/feed-2401.00001v2.xml");
            std::fs::read(feed).unwrap_or_else(|e| panic!("{e}"))
        } else if url == source {
            tar_of("main.tex", PAPER.as_bytes())
        } else if url == arxiv::urls(&id("2401.00001v7")).0 {
            b"<feed><entry><id>http://arxiv.org/abs/2401.00001v7</id><title>Only a PDF</title></entry></feed>".to_vec()
        } else if url == arxiv::urls(&id("2401.00001v7")).1 {
            b"%PDF-1.5 a paper".to_vec()
        } else if let Some(body) = pmc(url) {
            body
        } else {
            return Err(ArxivError::NotFound);
        };
        Ok(FetchResponse { status: 200, body })
    }
}

const PMCID: &str = "PMC13624498";

/// PubMed Central's copy of the PMC fixture, without its figures.
fn pmc(url: &str) -> Option<Vec<u8>> {
    let fixture = |name: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/pmc-13624498")
            .join(name);
        std::fs::read(path).unwrap_or_else(|e| panic!("{e}"))
    };
    let folder = format!("{PMCID}.1");
    if url == urls::pmc_versions(PMCID) {
        let listing = format!("<CommonPrefixes><Prefix>{folder}/</Prefix></CommonPrefixes>");
        Some(listing.into_bytes())
    } else if url == urls::pmc_file(&format!("{folder}/{folder}.json")) {
        Some(fixture("version.json"))
    } else if url == urls::pmc_file(&format!("{folder}/{folder}.xml")) {
        Some(fixture("article.xml"))
    } else {
        None
    }
}

/// A one-file ustar archive.
fn tar_of(name: &str, data: &[u8]) -> Vec<u8> {
    let mut header = [0u8; 512];
    header[..name.len()].copy_from_slice(name.as_bytes());
    header[100..108].copy_from_slice(b"0000644\0");
    header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[148..156].copy_from_slice(b"        ");
    header[156] = b'0';
    header[257..265].copy_from_slice(b"ustar\x0000");
    let sum: u32 = header.iter().map(|&b| u32::from(b)).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut out = header.to_vec();
    out.extend_from_slice(data);
    out.resize(out.len().next_multiple_of(512) + 1024, 0);
    out
}

struct Fixture {
    _dir: tempfile::TempDir,
    library: Library,
    client: RunningService<RoleClient, ()>,
}

async fn fixture() -> Fixture {
    fixture_with(None).await
}

async fn fixture_with(pdf_parser: Option<PathBuf>) -> Fixture {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("open: {e}"));
    let arxiv = ArxivClient::with_fetch(Recorded, Duration::ZERO);
    let server = PaperzServer::new(
        library.clone(),
        arxiv,
        AcademicClient::with_fetch(Recorded),
        Arc::new(MemoryKeys::default()),
        pdf_parser,
    );
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    tokio::spawn(async move {
        if let Ok(running) = server.serve(theirs).await {
            let _ = running.waiting().await;
        }
    });
    let client = ().serve(ours).await.unwrap_or_else(|e| panic!("{e}"));
    Fixture {
        _dir: dir,
        library,
        client,
    }
}

impl Fixture {
    async fn raw(&self, tool: &'static str, args: Value) -> CallToolResult {
        let mut params = CallToolRequestParams::new(tool);
        if let Value::Object(map) = args {
            params = params.with_arguments(map);
        }
        self.client
            .call_tool(params)
            .await
            .unwrap_or_else(|e| panic!("{tool}: {e}"))
    }

    async fn call(&self, tool: &'static str, args: Value) -> Value {
        let result = self.raw(tool, args).await;
        assert_ne!(result.is_error, Some(true), "{tool}: {result:?}");
        result
            .structured_content
            .unwrap_or_else(|| panic!("{tool}: no structured content"))
    }

    /// The message of a call that must fail.
    async fn error(&self, tool: &'static str, args: Value) -> String {
        let result = self.raw(tool, args).await;
        assert_eq!(result.is_error, Some(true), "{tool}: {result:?}");
        format!("{:?}", result.content)
    }

    async fn import(&self) -> String {
        let imported = self.call("import_arxiv", json!({"id": "2401.00001"})).await;
        imported["doc_id"]
            .as_str()
            .unwrap_or_else(|| panic!("{imported}"))
            .to_owned()
    }
}

#[tokio::test]
async fn lists_the_tools_with_their_write_hints() {
    let f = fixture().await;
    let tools = f
        .client
        .list_all_tools()
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let summary: Vec<(String, bool)> = tools
        .iter()
        .map(|t| {
            assert!(t.description.is_some(), "{}", t.name);
            assert!(t.output_schema.is_some(), "{}", t.name);
            let hints = t.annotations.as_ref();
            assert_eq!(hints.and_then(|a| a.destructive_hint), Some(false));
            (
                t.name.to_string(),
                hints.and_then(|a| a.read_only_hint) == Some(true),
            )
        })
        .collect();
    let expected = [
        ("export_paper", false),
        ("get_glossary", true),
        ("get_paper", true),
        ("get_section", true),
        ("get_translation_guide", true),
        ("import_arxiv", false),
        ("import_doi", false),
        ("list_papers", true),
        ("propose_terms", false),
        ("save_translations", false),
        ("search_papers", true),
        ("translate_section", false),
    ];
    assert_eq!(summary, expected.map(|(n, r)| (n.to_owned(), r)));
}

#[tokio::test]
async fn imports_then_reads_a_paper() {
    let f = fixture().await;
    assert_eq!(
        f.call("list_papers", json!({})).await,
        json!({"papers": []})
    );
    let doc_id = f.import().await;

    let papers = f.call("list_papers", json!({})).await;
    assert_eq!(papers["papers"][0]["title"], "Tiny Paper");
    let paper = f.call("get_paper", json!({"doc_id": doc_id})).await;
    assert_eq!(paper["sections"][1]["id"], "s2");
    assert_eq!(paper["sections"][1]["heading"], "Method");

    let section = f
        .call("get_section", json!({"doc_id": doc_id, "section_id": "s2"}))
        .await;
    assert_eq!(section["blocks"][0]["block"]["text"], "We measure ⟦M2⟧.");
    assert_eq!(
        section["placeholders"],
        json!({"M2": {"kind": "math_inline", "value": "y"}})
    );

    let found = f.call("search_papers", json!({"query": "ATTENTION"})).await;
    assert_eq!(found["total"], 1);
    assert_eq!(found["hits"][0]["block_id"], "s1.b1");
}

#[tokio::test]
async fn export_writes_a_file_in_the_library() {
    let f = fixture().await;
    let doc_id = f.import().await;
    let out = f
        .call(
            "export_paper",
            json!({"doc_id": doc_id, "language": "original"}),
        )
        .await;
    let path = out["path"].as_str().unwrap_or_default();
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert!(text.starts_with("# Tiny Paper"));
    assert!(Path::new(path).starts_with(f.library.paths().papers()));
}

#[tokio::test]
async fn proposed_terms_wait_for_the_user() {
    let f = fixture().await;
    glossary_storage::add_term(
        f.library.store(),
        &TermInput::translated("attention", "cơ chế chú ý"),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let out = f
        .call(
            "propose_terms",
            json!({"terms": [
                {"source_term": "dropout", "target_term": "bỏ ngẫu nhiên"},
                {"source_term": "Attention", "target_term": "sự chú ý"},
                {"source_term": "token"},
            ]}),
        )
        .await;
    let results = &out["results"];
    assert_eq!(results[0]["result"], "proposed");
    assert_eq!(results[1]["result"], "already_approved");
    assert_eq!(results[2]["result"], "invalid");
    assert!(results[2]["message"].to_string().contains("target_term"));

    // The approved term is unchanged, and the proposal names its client.
    let approved = f.call("get_glossary", json!({"status": "approved"})).await;
    assert_eq!(approved["terms"].as_array().map(Vec::len), Some(1));
    assert_eq!(approved["terms"][0]["target_term"], "cơ chế chú ý");
    let pending = glossary_storage::list_terms(f.library.store(), Some(TermStatus::Pending))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.len(), 1);
    assert!(pending[0].proposed_by.starts_with("mcp:"), "{pending:?}");
}

#[tokio::test]
async fn failures_are_tool_errors_the_agent_can_read() {
    let f = fixture().await;
    let missing = json!({"doc_id": "sha256:nope"});
    assert!(
        f.error("get_paper", missing)
            .await
            .contains("not in the library")
    );
    let escape = json!({"doc_id": "../../x"});
    assert!(f.error("export_paper", escape).await.contains("doc_id"));
    let doc_id = f.import().await;
    let section = json!({"doc_id": doc_id, "section_id": "s9"});
    assert!(f.error("get_section", section).await.contains("s9"));
    f.error("import_arxiv", json!({"id": "not an id"})).await;
    f.error("search_papers", json!({"query": " "})).await;
}

#[tokio::test]
async fn pdf_only_papers_need_the_pdf_parser() {
    let paper = json!({"id": "2401.00001v7"});
    let error = fixture().await.error("import_arxiv", paper.clone()).await;
    assert!(error.contains("--pdf-parser"), "{error}");
    let f = fixture_with(Some("no-such-pdf-parser".into())).await;
    let error = f.error("import_arxiv", paper).await;
    assert!(error.contains("could not start the PDF parser"), "{error}");
    // Papers with LaTeX do not need it.
    f.import().await;
}

/// Makes both modes use `responses` from a fake Ollama.
async fn use_fake_ollama(f: &Fixture, responses: Vec<FakeResponse>) -> FakeServer {
    let server = FakeServer::start(responses).await;
    let store = f.library.store();
    config::set_ollama_url(store, server.url())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let model = "ollama::tiny".parse().unwrap_or_else(|e| panic!("{e}"));
    for mode in [TranslationMode::Draft, TranslationMode::Careful] {
        config::set_model(store, mode, &model)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }
    server
}

fn translation(text: &str) -> FakeResponse {
    FakeResponse::ollama(&json!({"translation": text}).to_string())
}

#[tokio::test]
async fn translates_a_section_and_keeps_human_edits() {
    let f = fixture().await;
    let doc_id = f.import().await;
    let server = use_fake_ollama(
        &f,
        vec![
            translation("Phương pháp"),
            translation("Chúng tôi đo ⟦M2⟧."),
            translation("Cách làm"),
            FakeResponse::ollama(
                r#"{"issues": [{"kind": "wrong_term", "explanation": "Sai thuật ngữ."}],
                    "corrected_translation": "Phương pháp nghiên cứu"}"#,
            ),
        ],
    )
    .await;
    let args = json!({"doc_id": doc_id, "section_id": "s2", "mode": "draft"});
    let out = f.call("translate_section", args.clone()).await;
    assert_eq!(out["model"], "ollama::tiny");
    assert_eq!(out["blocks"][0]["block_id"], "s2.h");
    assert_eq!(out["blocks"][1]["result"]["result"], "translated");
    assert_eq!(out["blocks"][1]["result"]["status"], "ok");

    let again = f.call("translate_section", args).await;
    assert_eq!(again["blocks"][1]["result"]["result"], "already_translated");
    assert_eq!(server.requests().len(), 2);

    // The user edits the paragraph; only the heading may be translated again. `careful`
    // has its own cache entries.
    sqlx::query(
        "UPDATE translations SET origin = 'human', text = 'Sửa tay' WHERE block_id = 's2.b1'",
    )
    .execute(f.library.store().pool())
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let args =
        json!({"doc_id": doc_id, "section_id": "s2", "mode": "careful", "retranslate": true});
    let out = f.call("translate_section", args).await;
    assert_eq!(out["blocks"][0]["result"]["result"], "translated");
    assert_eq!(
        out["blocks"][0]["result"]["issues"][0]["kind"],
        "wrong_term"
    );
    assert_eq!(out["blocks"][1]["result"]["result"], "kept_human");
    let text: String = sqlx::query_scalar("SELECT text FROM translations WHERE block_id = 's2.b1'")
        .fetch_one(f.library.store().pool())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(text, "Sửa tay");
}

#[tokio::test]
async fn translation_errors_say_what_to_do() {
    let f = fixture().await;
    let doc_id = f.import().await;
    let args = json!({"doc_id": doc_id, "section_id": "s2", "mode": "draft"});
    let error = f.error("translate_section", args.clone()).await;
    assert!(error.contains("mcp-server set-model draft"), "{error}");

    let model = "openai::m".parse().unwrap_or_else(|e| panic!("{e}"));
    config::set_model(f.library.store(), TranslationMode::Draft, &model)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let error = f.error("translate_section", args.clone()).await;
    assert!(error.contains("mcp-server set-key openai"), "{error}");

    // The provider fails after the heading, which stays saved.
    let gone = FakeResponse::new(404, json!({"error": "no such model"}));
    let _server = use_fake_ollama(&f, vec![translation("Phương pháp"), gone]).await;
    let error = f.error("translate_section", args).await;
    assert!(error.contains("ollama pull"), "{error}");
    let section = json!({"doc_id": doc_id, "section_id": "s2"});
    let section = f.call("get_section", section).await;
    assert!(section.to_string().contains("Phương pháp"), "{section}");
}

#[tokio::test]
async fn imports_a_paper_by_pmcid() {
    let f = fixture().await;
    let imported = f.call("import_doi", json!({"id": "PMC13624498"})).await;
    assert_eq!(imported["source_ref"], PMCID);
    assert_eq!(imported["from_pdf"], false);
    let title = imported["title"].as_str().unwrap_or_default();
    assert!(title.starts_with("Surveillance-Driven"), "{title}");
    let warnings = imported["warnings"].to_string();
    assert!(warnings.contains("could not be downloaded"), "{warnings}");
    let papers = f.call("list_papers", json!({})).await;
    assert_eq!(papers["papers"].as_array().map(Vec::len), Some(1));

    let error = f.error("import_doi", json!({"id": "not a doi"})).await;
    assert!(error.contains("not a DOI or PMCID"), "{error}");
}

#[tokio::test]
async fn the_translation_guide_gives_the_rules_without_the_answer_format() {
    let f = fixture().await;
    let guide = f.call("get_translation_guide", json!({})).await;
    let rules = guide["rules"].as_str().unwrap_or_default();
    assert!(rules.starts_with("Rules:"), "{rules}");
    assert!(rules.contains("Placeholders"), "{rules}");
    assert!(rules.contains("get_glossary"), "{rules}");
    assert!(!rules.contains("JSON"), "{rules}");
    assert!(!rules.contains("<glossary>"), "{rules}");
    assert!(guide["version"].as_str().is_some_and(|v| !v.is_empty()));
}

#[tokio::test]
async fn saves_translations_an_agent_wrote_and_keeps_human_edits() {
    let f = fixture().await;
    let doc_id = f.import().await;
    let out = f
        .call(
            "save_translations",
            json!({"doc_id": doc_id, "translations": [
                {"block_id": "s2.h", "text": "Phương pháp"},
                {"block_id": "s2.b1", "text": "Chúng tôi đo."},
                {"block_id": "s9.b1", "text": "Không có."},
            ]}),
        )
        .await;
    assert_eq!(out["saved"], 1);
    assert_eq!(out["results"][0]["block_id"], "s2.h");
    assert_eq!(out["results"][0]["result"]["outcome"], "saved");
    assert_eq!(out["results"][1]["result"]["outcome"], "rejected");
    assert_eq!(out["results"][1]["result"]["issues"][0]["kind"], "missing");
    assert_eq!(out["results"][2]["result"]["outcome"], "error");

    // The fixed paragraph is saved; the heading is kept unless replacing is asked for.
    let fixed = json!({"doc_id": doc_id, "translations": [
        {"block_id": "s2.h", "text": "Cách làm"},
        {"block_id": "s2.b1", "text": "Chúng tôi đo ⟦M2⟧."},
    ]});
    let out = f.call("save_translations", fixed).await;
    assert_eq!(out["results"][0]["result"]["outcome"], "kept_machine");
    assert_eq!(out["results"][1]["result"]["outcome"], "saved");

    let section = f
        .call("get_section", json!({"doc_id": doc_id, "section_id": "s2"}))
        .await;
    assert_eq!(section["heading_translation"]["text"], "Phương pháp");
    let translation = &section["blocks"][0]["translation"];
    assert_eq!(translation["text"], "Chúng tôi đo ⟦M2⟧.");
    assert_eq!(translation["origin"], "machine");
    assert!(
        translation["model"]
            .as_str()
            .is_some_and(|m| m.starts_with("mcp:")),
        "{translation}"
    );

    // A human edit is never replaced.
    sqlx::query("UPDATE translations SET origin = 'human' WHERE block_id = 's2.b1'")
        .execute(f.library.store().pool())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let again = json!({"doc_id": doc_id, "replace_machine": true, "translations": [
        {"block_id": "s2.h", "text": "Cách làm"},
        {"block_id": "s2.b1", "text": "Ta đo ⟦M2⟧."},
    ]});
    let out = f.call("save_translations", again).await;
    assert_eq!(out["results"][0]["result"]["outcome"], "saved");
    assert_eq!(out["results"][1]["result"]["outcome"], "kept_human");
}

#[tokio::test]
async fn save_translations_refuses_unknown_papers_and_empty_lists() {
    let f = fixture().await;
    let unknown =
        json!({"doc_id": "sha256:nope", "translations": [{"block_id": "s1.b1", "text": "x"}]});
    assert!(
        f.error("save_translations", unknown)
            .await
            .contains("not in the library")
    );
    let doc_id = f.import().await;
    f.error(
        "save_translations",
        json!({"doc_id": doc_id, "translations": []}),
    )
    .await;
}

const DRAWN: &str = "\\documentclass{article}\\title{Drawn}\n\\begin{document}\n\\section{Model}\n\
See the model.\n\n\\begin{figure}\\begin{tikzpicture}\\node {Encoder}; \\node {hidden $h$};\
\\end{tikzpicture}\\caption{The model.}\\end{figure}\n\\end{document}\n";

/// A paper with a TikZ figure of two labels, saved straight into the library.
async fn drawn_paper(f: &Fixture) -> String {
    let meta = paperz_core::latex::LatexMeta {
        doc_id: "sha256:drawn".into(),
        source_ref: "drawn".into(),
    };
    let doc = paperz_core::latex::parse_str(DRAWN, meta)
        .unwrap_or_else(|e| panic!("{e}"))
        .document;
    f.library
        .save_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    doc.doc_id
}

#[tokio::test]
async fn figure_labels_are_read_and_saved_by_their_id() {
    let f = fixture().await;
    let doc_id = drawn_paper(&f).await;
    let section = f
        .call("get_section", json!({"doc_id": doc_id, "section_id": "s1"}))
        .await;
    let figure = &section["blocks"][1];
    assert_eq!(figure["block"]["labels"][0]["id"], "s1.b2.l1");
    assert_eq!(figure["block"]["labels"][0]["text"], "Encoder");
    assert_eq!(figure["block"]["labels"][1]["text"], "hidden ⟦M1⟧");
    assert_eq!(figure["labels"][0]["id"], "s1.b2.l1");
    assert!(figure["labels"][0]["translation"].is_null());
    // The label's placeholder is there to restore its token.
    assert_eq!(section["placeholders"]["M1"]["value"], "h");

    let out = f
        .call(
            "save_translations",
            json!({"doc_id": doc_id, "translations": [
                {"block_id": "s1.b2.l1", "text": "Bộ mã hoá"},
                {"block_id": "s1.b2.l2", "text": "ẩn"},
                {"block_id": "s1.b2.l9", "text": "Không có"},
            ]}),
        )
        .await;
    assert_eq!(out["saved"], 1);
    assert_eq!(out["results"][0]["result"]["outcome"], "saved");
    assert_eq!(out["results"][1]["result"]["outcome"], "rejected");
    assert_eq!(out["results"][2]["result"]["outcome"], "error");

    let section = f
        .call("get_section", json!({"doc_id": doc_id, "section_id": "s1"}))
        .await;
    let labels = &section["blocks"][1]["labels"];
    assert_eq!(labels[0]["translation"]["text"], "Bộ mã hoá");
    assert_eq!(labels[0]["translation"]["origin"], "machine");
    assert!(labels[1]["translation"].is_null());
    // Other blocks have no label views.
    assert!(section["blocks"][0].get("labels").is_none());
}

#[tokio::test]
async fn the_translation_guide_has_rules_for_figure_labels() {
    let f = fixture().await;
    let guide = f.call("get_translation_guide", json!({})).await;
    let rules = guide["label_rules"].as_str().unwrap_or_default();
    assert!(rules.starts_with("Rules:"), "{rules}");
    assert!(rules.contains("Labels are terse"), "{rules}");
    assert!(rules.contains("get_glossary"), "{rules}");
    assert!(!rules.contains("<glossary>"), "{rules}");
    assert!(!rules.contains("JSON"), "{rules}");
    assert!(
        guide["label_version"]
            .as_str()
            .is_some_and(|v| !v.is_empty())
    );
}
