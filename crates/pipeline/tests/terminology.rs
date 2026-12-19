//! Proposing glossary terms for a whole paper.

use std::sync::Arc;

use paperz_agents::terminology::{Terminology, TerminologyConfig};
use paperz_core::glossary::storage::{self, StoredTerm, TermInput, TermStatus};
use paperz_core::library::Library;
use paperz_core::schema::{
    Block, Document, FigureLabel, LabelKind, SCHEMA_VERSION, Section, Source, SourceKind,
};
use paperz_core::translation::TranslationMode;
use paperz_llm::testing::{FakeResponse, FakeServer};
use paperz_llm::{KeyStore, LlmError, MemoryKeys, MockProvider};
use paperz_pipeline::PipelineError;
use paperz_pipeline::config;
use paperz_pipeline::terminology::{
    PART_BYTES, PROPOSED_BY, TermsReport, propose_section_terms, propose_terms,
};

const DOC_ID: &str = "sha256:test";

/// Two sections, each long enough for a part of its own.
fn document() -> Document {
    let section = |id: &str, heading: &str, text: &str| Section {
        id: id.into(),
        heading: heading.into(),
        level: 1,
        blocks: vec![
            Block::Equation {
                id: format!("{id}.b1"),
                latex: "secret = 1".into(),
                page: None,
            },
            Block::Paragraph {
                id: format!("{id}.b2"),
                text: format!("{text} {}", "filler ".repeat(PART_BYTES / 10)),
                page: None,
            },
            Block::Figure {
                id: format!("{id}.b3"),
                caption: None,
                asset: None,
                page: None,
                labels: vec![FigureLabel {
                    id: format!("{id}.b3.l1"),
                    text: format!("{heading} encoder"),
                    kind: LabelKind::Tikz,
                    bbox: None,
                    size: None,
                    rotation: None,
                    align: None,
                }],
            },
        ],
    };
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "A Synthetic Paper".into(),
        authors: vec![],
        sections: vec![
            section("s1", "Beam search", "We use dropout."),
            section("s2", "Results", "We use dropout and BLEU."),
        ],
        placeholders: Default::default(),
        references: vec![],
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    library: Library,
    mock: Arc<MockProvider>,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    library
        .save_document(&document())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    Fixture {
        _dir: dir,
        library,
        mock: Arc::new(MockProvider::new()),
    }
}

impl Fixture {
    async fn run(&self) -> Result<(TermsReport, Vec<(usize, usize)>), PipelineError> {
        let agent = Terminology::new(Arc::clone(&self.mock), TerminologyConfig::new("m"))
            .unwrap_or_else(|e| panic!("{e}"));
        let mut progress = Vec::new();
        let report = propose_terms(&self.library, &agent, DOC_ID, |done, total| {
            progress.push((done, total));
        })
        .await?;
        Ok((report, progress))
    }

    async fn terms(&self, status: Option<TermStatus>) -> Vec<StoredTerm> {
        storage::list_terms(self.library.store(), status)
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }

    async fn usage_rows(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM llm_usage WHERE doc_id = ?")
            .bind(DOC_ID)
            .fetch_one(self.library.store().pool())
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }
}

fn answer(terms: &[(&str, &str)]) -> String {
    let terms: Vec<_> = terms
        .iter()
        .map(|(s, t)| serde_json::json!({"source_term": s, "target_term": t}))
        .collect();
    serde_json::json!({ "terms": terms }).to_string()
}

fn names(terms: &[StoredTerm]) -> Vec<&str> {
    terms.iter().map(|t| t.source_term.as_str()).collect()
}

#[tokio::test]
async fn the_whole_paper_is_read_in_parts_and_terms_wait_for_the_user() {
    let f = fixture().await;
    f.mock.push_text(answer(&[
        ("beam search", "tìm kiếm chùm"),
        ("dropout", "bỏ ngẫu nhiên"),
    ]));
    // Proposed for the first part already.
    f.mock
        .push_text(answer(&[("dropout", "cách khác"), ("BLEU", "điểm BLEU")]));
    let (report, progress) = f.run().await.unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(names(&report.proposed), ["beam search", "dropout", "BLEU"]);
    assert_eq!((report.parts, report.failed_parts), (2, 0));
    assert_eq!(progress, [(0, 2), (1, 2), (2, 2)]);
    let stored = f.terms(None).await;
    assert_eq!(stored.len(), 3);
    for term in &stored {
        assert_eq!(term.status, TermStatus::Pending);
        assert_eq!(term.proposed_by, PROPOSED_BY);
    }
    assert_eq!(f.usage_rows().await, 2);

    let requests = f.mock.requests();
    let sent = |i: usize| requests[i].messages[0].content.as_str();
    assert!(sent(0).contains("Beam search\n\nWe use dropout."));
    assert!(!sent(0).contains("BLEU"));
    assert!(sent(1).contains("\"dropout\" → \"bỏ ngẫu nhiên\""));
    // Equations are never sent.
    assert!(!sent(0).contains("secret") && !sent(1).contains("secret"));
}

#[tokio::test]
async fn terms_the_user_decided_on_are_not_proposed_again() {
    let f = fixture().await;
    let store = f.library.store();
    storage::add_term(store, &TermInput::translated("Dropout", "bỏ ngẫu nhiên"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    f.mock.push_text(answer(&[
        ("dropout", "x"),
        ("beam search", "tìm kiếm chùm"),
    ]));
    f.mock.push_text(answer(&[]));
    let (report, _) = f.run().await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(names(&report.proposed), ["beam search"]);

    storage::reject_term(store, report.proposed[0].id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    f.mock
        .push_text(answer(&[("Beam search", "tìm kiếm theo chùm")]));
    f.mock.push_text(answer(&[]));
    let (report, _) = f.run().await.unwrap_or_else(|e| panic!("{e}"));
    assert!(report.proposed.is_empty());
    assert!(f.terms(Some(TermStatus::Pending)).await.is_empty());
    // The rejected translation is not shown to the model as an example.
    let requests = f.mock.requests();
    assert!(
        !requests[2].messages[0]
            .content
            .contains("\"tìm kiếm chùm\"")
    );
}

#[tokio::test]
async fn a_part_without_a_usable_answer_is_counted_and_skipped() {
    let f = fixture().await;
    for _ in 0..3 {
        f.mock.push_text("no");
    }
    f.mock.push_text(answer(&[("BLEU", "điểm BLEU")]));
    let (report, _) = f.run().await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((report.parts, report.failed_parts), (2, 1));
    assert_eq!(names(&report.proposed), ["BLEU"]);
}

#[tokio::test]
async fn terms_found_before_a_provider_error_are_kept() {
    let f = fixture().await;
    f.mock.push_text(answer(&[("dropout", "bỏ ngẫu nhiên")]));
    f.mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    assert!(f.run().await.is_err());
    assert_eq!(names(&f.terms(None).await), ["dropout"]);
}

#[tokio::test]
async fn the_draft_model_is_used() {
    let f = fixture().await;
    let empty = || FakeResponse::ollama(r#"{"terms": []}"#);
    let server = FakeServer::start([empty(), empty()]).await;
    let store = f.library.store();
    config::set_ollama_url(store, server.url())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let model = "ollama::tiny".parse().unwrap_or_else(|e| panic!("{e}"));
    config::set_model(store, TranslationMode::Draft, &model)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeys::default());
    let agent = config::terminology_for(&f.library, &keys)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    propose_terms(&f.library, &agent, DOC_ID, |_, _| {})
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(server.requests()[0].body["model"], "tiny");
}

fn agent(mock: &Arc<MockProvider>) -> Terminology<Arc<MockProvider>> {
    Terminology::new(Arc::clone(mock), TerminologyConfig::new("m"))
        .unwrap_or_else(|e| panic!("{e}"))
}

#[tokio::test]
async fn only_the_section_is_read() {
    let f = fixture().await;
    f.mock.push_text(answer(&[("BLEU", "điểm BLEU")]));
    let mut progress = Vec::new();
    let report = propose_section_terms(&f.library, &agent(&f.mock), DOC_ID, "s2", |d, t| {
        progress.push((d, t));
    })
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(names(&report.proposed), ["BLEU"]);
    assert_eq!(report.parts, 1);
    assert_eq!(progress, [(0, 1), (1, 1)]);
    let requests = f.mock.requests();
    assert_eq!(requests.len(), 1);
    let sent = requests[0].messages[0].content.as_str();
    assert!(sent.contains("Results\n\nWe use dropout and BLEU."));
    // Figure labels are read too.
    assert!(sent.contains("Results encoder"), "{sent}");
    assert!(!sent.contains("Beam search"));
    assert_eq!(f.terms(Some(TermStatus::Pending)).await.len(), 1);
}

#[tokio::test]
async fn unknown_section_is_an_error() {
    let f = fixture().await;
    let result = propose_section_terms(&f.library, &agent(&f.mock), DOC_ID, "s9", |_, _| {}).await;
    assert!(matches!(result, Err(PipelineError::SectionNotFound(id)) if id == "s9"));
    assert!(f.mock.requests().is_empty());
}
