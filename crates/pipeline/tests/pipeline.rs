use std::sync::Arc;

use paperz_agents::{Translator, TranslatorConfig, TranslatorError};
use paperz_core::glossary::storage::{self as glossary_storage, TermInput};
use paperz_core::library::{self, Library};
use paperz_core::schema::{Block, Document, SCHEMA_VERSION, Section, Source, SourceKind};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};
use paperz_llm::{LlmError, MockProvider};
use paperz_pipeline::{
    BlockReport, BlockResult, Pipeline, PipelineError, TranslateEvent, TranslateOptions,
};

const DOC_ID: &str = "sha256:test";

fn paragraph(id: &str, text: &str) -> Block {
    Block::Paragraph {
        id: id.into(),
        text: text.into(),
        page: None,
    }
}

fn section(id: &str, heading: &str, blocks: Vec<Block>) -> Section {
    Section {
        id: id.into(),
        heading: heading.into(),
        level: 1,
        blocks,
    }
}

fn document() -> Document {
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "A Synthetic Paper".into(),
        authors: vec!["A. Author".into()],
        sections: vec![
            section(
                "s0",
                "Abstract",
                vec![paragraph("s0.b1", "We study attention.")],
            ),
            section(
                "s1",
                "Introduction",
                vec![
                    paragraph("s1.b1", "Attention is used ⟦C1⟧."),
                    Block::Equation {
                        id: "s1.b2".into(),
                        latex: "E = mc^2".into(),
                        page: None,
                    },
                    paragraph("s1.b3", "A second paragraph."),
                ],
            ),
            section(
                "s2",
                "Method",
                vec![paragraph("s2.b1", "We apply attention and dropout ⟦M1⟧.")],
            ),
        ],
        placeholders: Default::default(),
        references: vec![],
    }
}

fn glossary() -> Vec<TermInput> {
    vec![
        TermInput::translated("attention", "cơ chế chú ý"),
        TermInput::translated("dropout", "bỏ ngẫu nhiên"),
    ]
}

fn answer(translation: &str) -> String {
    format!(r#"{{"translation": "{translation}"}}"#)
}

struct Fixture {
    _dir: tempfile::TempDir,
    mock: Arc<MockProvider>,
    pipeline: Pipeline<Arc<MockProvider>>,
    doc: Document,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("open library: {e}"));
    for term in glossary() {
        glossary_storage::add_term(library.store(), &term)
            .await
            .unwrap_or_else(|e| panic!("add term: {e}"));
    }
    let mock = Arc::new(MockProvider::new());
    let translator = Translator::new(
        Arc::clone(&mock),
        TranslatorConfig::new("test-model", TranslationMode::Draft),
    )
    .unwrap_or_else(|e| panic!("translator: {e}"));
    let pipeline = Pipeline::new(library, translator);
    let doc = document();
    pipeline
        .import_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("import: {e}"));
    Fixture {
        _dir: dir,
        mock,
        pipeline,
        doc,
    }
}

impl Fixture {
    async fn translate(&self, section_id: &str, options: TranslateOptions) -> Vec<BlockReport> {
        self.pipeline
            .translate_section(DOC_ID, section_id, options)
            .await
            .unwrap_or_else(|e| panic!("translate {section_id}: {e}"))
    }

    async fn count(&self, table: &str) -> i64 {
        // `table` is always a literal from these tests.
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
            .fetch_one(self.pipeline.library().store().pool())
            .await
            .unwrap_or_else(|e| panic!("count {table}: {e}"))
    }

    async fn stored(&self, block_id: &str) -> Option<library::StoredTranslation> {
        library::get_translation(self.pipeline.library().store(), DOC_ID, block_id)
            .await
            .unwrap_or_else(|e| panic!("get translation: {e}"))
    }

    /// Answers for section `s1`: its heading, then its two paragraphs.
    fn script_intro(&self) {
        self.mock.push_text(answer("Giới thiệu"));
        self.mock.push_text(answer("Cơ chế chú ý được dùng ⟦C1⟧."));
        self.mock.push_text(answer("Một đoạn thứ hai."));
    }
}

fn translated(from_cache: bool, attempts: u32) -> BlockResult {
    BlockResult::Translated {
        status: TranslationStatus::Ok,
        from_cache,
        attempts,
        issues: vec![],
    }
}

fn results(reports: &[BlockReport]) -> Vec<(&str, BlockResult)> {
    reports
        .iter()
        .map(|r| (r.block_id.as_str(), r.result.clone()))
        .collect()
}

const RETRANSLATE: TranslateOptions = TranslateOptions {
    retranslate: true,
    user_confirmed_overwrite: false,
};

// ---------- happy path ----------

#[tokio::test]
async fn translates_a_section_and_saves_everything() {
    let f = fixture().await;
    f.script_intro();
    let reports = f.translate("s1", TranslateOptions::default()).await;

    // The heading comes first; the equation block is never sent and not reported.
    assert_eq!(
        results(&reports),
        [
            ("s1.h", translated(false, 1)),
            ("s1.b1", translated(false, 1)),
            ("s1.b3", translated(false, 1))
        ]
    );
    assert_eq!(f.mock.requests().len(), 3);
    let heading = f.stored("s1.h").await.unwrap_or_else(|| panic!("heading"));
    assert_eq!(heading.text, "Giới thiệu");
    let heading_prompt = &f.mock.requests()[0].messages[0].content;
    assert!(heading_prompt.contains("<source_text>\nIntroduction\n</source_text>"));
    assert!(heading_prompt.contains("<previous_paragraph>\n(none)\n</previous_paragraph>"));

    let stored = f.stored("s1.b1").await.unwrap_or_else(|| panic!("saved"));
    assert_eq!(stored.text, "Cơ chế chú ý được dùng ⟦C1⟧.");
    assert_eq!(stored.origin, TranslationOrigin::Machine);
    assert_eq!(stored.status, TranslationStatus::Ok);
    assert_eq!(stored.mode, Some(TranslationMode::Draft));
    assert_eq!(stored.model.as_deref(), Some("mock::mock-model"));
    assert_eq!(
        stored.prompt_version.as_deref(),
        Some(f.pipeline.translator().prompt_version())
    );

    assert_eq!(f.count("translations").await, 3);
    assert_eq!(f.count("revisions").await, 3);
    assert_eq!(f.count("translation_cache").await, 3);
    assert_eq!(f.count("llm_usage").await, 3);
    let tokens: i64 = sqlx::query_scalar(
        "SELECT SUM(input_tokens) FROM llm_usage WHERE provider = 'mock' AND doc_id = ?",
    )
    .bind(DOC_ID)
    .fetch_one(f.pipeline.library().store().pool())
    .await
    .unwrap_or_else(|e| panic!("usage: {e}"));
    assert_eq!(tokens, 30);
}

#[tokio::test]
async fn translated_blocks_are_skipped_and_retranslation_uses_the_cache() {
    let f = fixture().await;
    f.script_intro();
    f.translate("s1", TranslateOptions::default()).await;

    let again = f.translate("s1", TranslateOptions::default()).await;
    assert_eq!(
        results(&again),
        [
            ("s1.h", BlockResult::AlreadyTranslated),
            ("s1.b1", BlockResult::AlreadyTranslated),
            ("s1.b3", BlockResult::AlreadyTranslated)
        ]
    );

    let cached = f.translate("s1", RETRANSLATE).await;
    assert_eq!(
        results(&cached),
        [
            ("s1.h", translated(true, 0)),
            ("s1.b1", translated(true, 0)),
            ("s1.b3", translated(true, 0))
        ]
    );
    // No further LLM call, and no revision for an unchanged text.
    assert_eq!(f.mock.requests().len(), 3);
    assert_eq!(f.count("revisions").await, 3);
    assert_eq!(f.count("llm_usage").await, 3);
}

// ---------- human translations ----------

async fn insert_human(f: &Fixture, block_id: &str, text: &str) {
    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin) VALUES (?, ?, ?, 'human')",
    )
    .bind(DOC_ID)
    .bind(block_id)
    .bind(text)
    .execute(f.pipeline.library().store().pool())
    .await
    .unwrap_or_else(|e| panic!("insert human: {e}"));
}

#[tokio::test]
async fn human_translations_are_kept_without_confirmation() {
    let f = fixture().await;
    insert_human(&f, "s1.h", "Phần mở đầu").await;
    insert_human(&f, "s1.b1", "Bản dịch của tôi ⟦C1⟧.").await;
    f.mock.push_text(answer("Một đoạn thứ hai."));

    let reports = f.translate("s1", RETRANSLATE).await;
    assert_eq!(
        results(&reports),
        [
            ("s1.h", BlockResult::KeptHuman),
            ("s1.b1", BlockResult::KeptHuman),
            ("s1.b3", translated(false, 1))
        ]
    );
    let stored = f.stored("s1.b1").await.unwrap_or_else(|| panic!("row"));
    assert_eq!(stored.origin, TranslationOrigin::Human);
    assert_eq!(stored.text, "Bản dịch của tôi ⟦C1⟧.");
    // The human heading and block were never sent.
    assert_eq!(f.mock.requests().len(), 1);
}

#[tokio::test]
async fn confirmed_overwrite_replaces_a_human_translation() {
    let f = fixture().await;
    insert_human(&f, "s1.b1", "Bản dịch của tôi ⟦C1⟧.").await;
    f.script_intro();

    let options = TranslateOptions {
        retranslate: true,
        user_confirmed_overwrite: true,
    };
    let reports = f.translate("s1", options).await;
    assert_eq!(reports[1].block_id, "s1.b1");
    assert_eq!(reports[1].result, translated(false, 1));
    let stored = f.stored("s1.b1").await.unwrap_or_else(|| panic!("row"));
    assert_eq!(stored.origin, TranslationOrigin::Machine);
}

// ---------- failures ----------

#[tokio::test]
async fn rejected_translation_is_saved_for_review_but_not_cached() {
    let f = fixture().await;
    f.mock.push_text(answer("Phương pháp"));
    let dropped = answer("Chúng tôi dùng cơ chế chú ý và bỏ ngẫu nhiên.");
    for _ in 0..3 {
        f.mock.push_text(dropped.clone());
    }
    let reports = f.translate("s2", TranslateOptions::default()).await;
    assert_eq!(
        results(&reports),
        [
            ("s2.h", translated(false, 1)),
            (
                "s2.b1",
                BlockResult::Translated {
                    status: TranslationStatus::NeedsReview,
                    from_cache: false,
                    attempts: 3,
                    issues: vec![],
                }
            )
        ]
    );
    let stored = f.stored("s2.b1").await.unwrap_or_else(|| panic!("row"));
    assert_eq!(stored.status, TranslationStatus::NeedsReview);
    // Only the heading was cached.
    assert_eq!(f.count("translation_cache").await, 1);
    assert_eq!(f.count("llm_usage").await, 2);
}

#[tokio::test]
async fn unusable_answers_save_nothing() {
    let f = fixture().await;
    f.mock.push_text(answer("Phương pháp"));
    for _ in 0..3 {
        f.mock.push_text("not json");
    }
    let reports = f.translate("s2", TranslateOptions::default()).await;
    assert!(matches!(
        &reports[1].result,
        BlockResult::Failed { problems } if problems[0].contains("not a JSON object")
    ));
    assert_eq!(f.stored("s2.b1").await, None);
    assert_eq!(f.count("translations").await, 1);
    // The tokens were still spent.
    assert_eq!(f.count("llm_usage").await, 2);
}

#[tokio::test]
async fn provider_errors_stop_the_section() {
    let f = fixture().await;
    f.mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    let result = f
        .pipeline
        .translate_section(DOC_ID, "s1", TranslateOptions::default())
        .await;
    assert!(matches!(
        result,
        Err(PipelineError::Translator(TranslatorError::Llm(
            LlmError::RateLimited { .. }
        )))
    ));
    assert_eq!(f.count("translations").await, 0);
}

#[tokio::test]
async fn unknown_section_is_an_error() {
    let f = fixture().await;
    let result = f
        .pipeline
        .translate_section(DOC_ID, "s9", TranslateOptions::default())
        .await;
    assert!(matches!(result, Err(PipelineError::SectionNotFound(id)) if id == "s9"));
}

// ---------- context ----------

#[tokio::test]
async fn first_mention_depends_on_paper_order_not_translation_order() {
    let f = fixture().await;
    // The abstract is the first place "attention" occurs.
    f.mock.push_text(answer("Tóm tắt"));
    f.mock
        .push_text(answer("Chúng tôi nghiên cứu cơ chế chú ý (attention)."));
    f.translate("s0", TranslateOptions::default()).await;
    let abstract_prompt = f.mock.requests()[1].messages[0].content.clone();
    assert!(abstract_prompt.contains("first mention in this paper"));

    // Method is translated before Introduction, but "attention" already occurred
    // earlier in the paper; "dropout" did not.
    f.mock.push_text(answer("Phương pháp"));
    f.mock.push_text(answer(
        "Chúng tôi áp dụng cơ chế chú ý và bỏ ngẫu nhiên ⟦M1⟧.",
    ));
    f.translate("s2", TranslateOptions::default()).await;
    let method_prompt = f.mock.requests()[3].messages[0].content.clone();
    assert!(method_prompt.contains("- \"attention\" → \"cơ chế chú ý\"\n"));
    assert!(method_prompt.contains(
        "- \"dropout\" → \"bỏ ngẫu nhiên\" (first mention in this paper: write \"bỏ ngẫu nhiên (dropout)\")"
    ));
    // Context: abstract and the previous translatable block (across sections).
    assert!(method_prompt.contains("<abstract>\nWe study attention.\n</abstract>"));
    assert!(
        method_prompt.contains("<previous_paragraph>\nA second paragraph.\n</previous_paragraph>")
    );
    assert!(method_prompt.contains("<section_heading>\nMethod\n</section_heading>"));
}

#[tokio::test]
async fn reimport_keeps_existing_translations() {
    let f = fixture().await;
    f.script_intro();
    f.translate("s1", TranslateOptions::default()).await;
    f.pipeline
        .import_document(&f.doc)
        .await
        .unwrap_or_else(|e| panic!("reimport: {e}"));
    assert_eq!(f.count("translations").await, 3);
    assert_eq!(f.count("papers").await, 1);
    // Five blocks plus three heading rows.
    assert_eq!(f.count("blocks").await, 8);
}

#[tokio::test]
async fn pending_glossary_terms_are_not_sent_and_unknown_papers_fail() {
    let f = fixture().await;
    glossary_storage::propose_term(
        f.pipeline.library().store(),
        &TermInput::translated("paragraph", "đoạn văn"),
        "agent",
    )
    .await
    .unwrap_or_else(|e| panic!("propose: {e}"));
    f.script_intro();
    f.translate("s1", TranslateOptions::default()).await;
    let second_block_prompt = f.mock.requests()[2].messages[0].content.clone();
    assert!(second_block_prompt.contains("<glossary>\n(none)\n</glossary>"));

    let missing = f
        .pipeline
        .translate_section("sha256:missing", "s1", TranslateOptions::default())
        .await;
    assert!(matches!(
        missing,
        Err(PipelineError::Library(
            library::LibraryError::PaperNotFound(_)
        ))
    ));
}

#[tokio::test]
async fn headings_use_the_glossary_and_count_as_earlier_mentions() {
    let f = fixture().await;
    let mut doc = document();
    doc.sections[2].heading = "Dropout ⟦M2⟧".into();
    f.pipeline
        .import_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("reimport: {e}"));

    // The heading must keep its placeholder; the first answer drops it.
    f.mock.push_text(answer("Bỏ ngẫu nhiên"));
    f.mock.push_text(answer("Bỏ ngẫu nhiên (dropout) ⟦M2⟧"));
    f.mock.push_text(answer(
        "Chúng tôi áp dụng cơ chế chú ý và bỏ ngẫu nhiên ⟦M1⟧.",
    ));
    let reports = f.translate("s2", TranslateOptions::default()).await;
    assert_eq!(
        results(&reports),
        [
            ("s2.h", translated(false, 2)),
            ("s2.b1", translated(false, 1))
        ]
    );
    let requests = f.mock.requests();
    assert!(
        requests[0].messages[0]
            .content
            .contains("- \"dropout\" → \"bỏ ngẫu nhiên\" (first mention in this paper")
    );
    // The heading introduced "dropout", so the paragraph uses the short form.
    assert!(
        requests[2].messages[0]
            .content
            .contains("- \"dropout\" → \"bỏ ngẫu nhiên\"\n")
    );
    let heading = f.stored("s2.h").await.unwrap_or_else(|| panic!("heading"));
    assert_eq!(heading.text, "Bỏ ngẫu nhiên (dropout) ⟦M2⟧");
}

// ---------- progress events ----------

#[tokio::test]
async fn progress_events_follow_the_units_in_order() {
    let f = fixture().await;
    f.script_intro();
    let mut events = Vec::new();
    let reports = f
        .pipeline
        .translate_section_with_progress(DOC_ID, "s1", TranslateOptions::default(), |event| {
            events.push(event);
        })
        .await
        .unwrap_or_else(|e| panic!("translate: {e}"));

    let mut expected = vec![TranslateEvent::SectionStarted { total: 3 }];
    for (index, report) in reports.iter().enumerate() {
        expected.push(TranslateEvent::BlockStarted {
            index,
            block_id: report.block_id.clone(),
        });
        expected.push(TranslateEvent::BlockFinished {
            index,
            report: report.clone(),
        });
    }
    assert_eq!(reports.len(), 3);
    assert_eq!(events, expected);
}

#[tokio::test]
async fn a_finished_block_is_already_saved_when_its_event_arrives_before_an_error() {
    let f = fixture().await;
    f.mock.push_text(answer("Giới thiệu"));
    f.mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    let mut events = Vec::new();
    let result = f
        .pipeline
        .translate_section_with_progress(DOC_ID, "s1", TranslateOptions::default(), |event| {
            events.push(event);
        })
        .await;
    assert!(matches!(result, Err(PipelineError::Translator(_))));
    // The heading finished; the first paragraph started and never finished.
    assert_eq!(
        events.last(),
        Some(&TranslateEvent::BlockStarted {
            index: 1,
            block_id: "s1.b1".into()
        })
    );
    assert_eq!(events.len(), 4);
    assert!(f.stored("s1.h").await.is_some());
}

#[tokio::test]
async fn progress_events_serialize_for_the_ui_and_the_future_is_send() {
    let f = fixture().await;
    f.script_intro();
    let (tx, rx) = std::sync::mpsc::channel();
    let pipeline = f.pipeline;
    // `tokio::spawn` requires a `Send` future, as Tauri commands do.
    tokio::spawn(async move {
        pipeline
            .translate_section_with_progress(DOC_ID, "s1", TranslateOptions::default(), |event| {
                let _ = tx.send(event);
            })
            .await
    })
    .await
    .unwrap_or_else(|e| panic!("join: {e}"))
    .unwrap_or_else(|e| panic!("translate: {e}"));
    let json: Vec<serde_json::Value> = rx
        .iter()
        .take(3)
        .map(|e| serde_json::to_value(e).unwrap_or_else(|e| panic!("json: {e}")))
        .collect();
    assert_eq!(
        json,
        [
            serde_json::json!({"event": "section_started", "total": 3}),
            serde_json::json!({"event": "block_started", "index": 0, "block_id": "s1.h"}),
            serde_json::json!({
                "event": "block_finished",
                "index": 0,
                "report": {
                    "block_id": "s1.h",
                    "result": {
                        "result": "translated",
                        "status": "ok",
                        "from_cache": false,
                        "attempts": 1,
                        "issues": []
                    }
                }
            }),
        ]
    );
}
