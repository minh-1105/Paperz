//! Figure labels in the translate-section flow (`Pipeline::with_figure_translator`).

use std::sync::Arc;

use paperz_agents::{FigureTranslator, FigureTranslatorConfig, Translator, TranslatorConfig};
use paperz_core::library::{self, Library};
use paperz_core::schema::{
    Block, Document, FigureLabel, LabelKind, SCHEMA_VERSION, Section, Source, SourceKind,
};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};
use paperz_llm::MockProvider;
use paperz_pipeline::{BlockReport, BlockResult, Pipeline, TranslateEvent, TranslateOptions};

const DOC_ID: &str = "sha256:figures";

fn label(id: &str, text: &str) -> FigureLabel {
    FigureLabel {
        id: id.into(),
        text: text.into(),
        kind: LabelKind::Tikz,
        bbox: None,
        size: None,
        rotation: None,
        align: None,
    }
}

fn document() -> Document {
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00002".into(),
        },
        title: "A Paper With Figures".into(),
        authors: vec![],
        sections: vec![Section {
            id: "s1".into(),
            heading: "Model".into(),
            level: 1,
            blocks: vec![
                Block::Paragraph {
                    id: "s1.b1".into(),
                    text: "Figure 1 shows the model.".into(),
                    page: None,
                },
                Block::Figure {
                    id: "s1.b2".into(),
                    caption: Some("The model.".into()),
                    asset: None,
                    page: None,
                    labels: vec![
                        label("s1.b2.l1", "Encoder"),
                        label("s1.b2.l2", "hidden state ⟦M1⟧"),
                    ],
                },
                Block::Figure {
                    id: "s1.b3".into(),
                    caption: None,
                    asset: None,
                    page: None,
                    labels: vec![label("s1.b3.l1", "Standalone box")],
                },
            ],
        }],
        placeholders: Default::default(),
        references: vec![],
    }
}

fn answer(translation: &str) -> String {
    format!(r#"{{"translation": "{translation}"}}"#)
}

const LABELS: &str = r#"{"labels": [
    {"id": "s1.b2.l1", "translation": "Bộ mã hoá"},
    {"id": "s1.b2.l2", "translation": "trạng thái ẩn ⟦M1⟧"}
]}"#;
const STANDALONE: &str = r#"{"labels": [{"id": "s1.b3.l1", "translation": "Hộp riêng"}]}"#;

struct Fixture {
    _dir: tempfile::TempDir,
    mock: Arc<MockProvider>,
    pipeline: Pipeline<Arc<MockProvider>>,
}

async fn fixture(with_figures: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("open library: {e}"));
    let mock = Arc::new(MockProvider::new());
    let translator = Translator::new(
        Arc::clone(&mock),
        TranslatorConfig::new("test-model", TranslationMode::Draft),
    )
    .unwrap_or_else(|e| panic!("translator: {e}"));
    let mut pipeline = Pipeline::new(library, translator);
    if with_figures {
        let figure = FigureTranslator::new(
            Arc::clone(&mock),
            FigureTranslatorConfig::new("test-model", TranslationMode::Draft),
        )
        .unwrap_or_else(|e| panic!("figure: {e}"));
        pipeline = pipeline.with_figure_translator(figure);
    }
    pipeline
        .import_document(&document())
        .await
        .unwrap_or_else(|e| panic!("import: {e}"));
    Fixture {
        _dir: dir,
        mock,
        pipeline,
    }
}

impl Fixture {
    async fn translate(&self, options: TranslateOptions) -> Vec<BlockReport> {
        self.pipeline
            .translate_section(DOC_ID, "s1", options)
            .await
            .unwrap_or_else(|e| panic!("translate: {e}"))
    }

    async fn text(&self, block_id: &str) -> Option<String> {
        library::get_translation(self.pipeline.library().store(), DOC_ID, block_id)
            .await
            .unwrap_or_else(|e| panic!("get: {e}"))
            .map(|t| t.text)
    }

    fn push_all(&self) {
        for text in [
            answer("Mô hình"),
            answer("Hình 1 cho thấy mô hình."),
            answer("Mô hình."),
            LABELS.to_owned(),
            STANDALONE.to_owned(),
        ] {
            self.mock.push_text(text);
        }
    }
}

fn ids(reports: &[BlockReport]) -> Vec<&str> {
    reports.iter().map(|r| r.block_id.as_str()).collect()
}

#[tokio::test]
async fn labels_follow_their_figure_and_are_saved() {
    let f = fixture(true).await;
    f.push_all();
    let reports = f.translate(TranslateOptions::default()).await;
    assert_eq!(
        ids(&reports),
        ["s1.h", "s1.b1", "s1.b2", "s1.b2.l1", "s1.b2.l2", "s1.b3.l1"]
    );
    assert!(reports.iter().all(|r| matches!(
        r.result,
        BlockResult::Translated {
            status: TranslationStatus::Ok,
            ..
        }
    )));
    assert_eq!(f.text("s1.b2.l1").await.as_deref(), Some("Bộ mã hoá"));
    assert_eq!(
        f.text("s1.b2.l2").await.as_deref(),
        Some("trạng thái ẩn ⟦M1⟧")
    );
    assert_eq!(f.text("s1.b3.l1").await.as_deref(), Some("Hộp riêng"));

    // The figure request has its caption and the paragraph before it as context.
    let requests = f.mock.requests();
    assert_eq!(requests.len(), 5);
    let figure = &requests[3].messages[0].content;
    assert!(figure.contains("<figure_caption>\nThe model.\n</figure_caption>"));
    assert!(figure.contains("<figure_context>\nFigure 1 shows the model.\n</figure_context>"));
    let standalone = &requests[4].messages[0].content;
    assert!(standalone.contains("<figure_caption>\n(none)\n</figure_caption>"));
}

#[tokio::test]
async fn translated_labels_are_skipped_and_retranslation_uses_the_cache() {
    let f = fixture(true).await;
    f.push_all();
    f.translate(TranslateOptions::default()).await;
    let again = f.translate(TranslateOptions::default()).await;
    assert!(
        again
            .iter()
            .all(|r| r.result == BlockResult::AlreadyTranslated)
    );
    let retranslated = f
        .translate(TranslateOptions {
            retranslate: true,
            user_confirmed_overwrite: false,
        })
        .await;
    assert!(retranslated.iter().all(|r| matches!(
        r.result,
        BlockResult::Translated {
            from_cache: true,
            ..
        }
    )));
    assert_eq!(f.mock.requests().len(), 5);
}

#[tokio::test]
async fn a_human_label_is_kept_and_only_the_others_are_sent() {
    let f = fixture(true).await;
    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin) VALUES (?, ?, ?, 'human')",
    )
    .bind(DOC_ID)
    .bind("s1.b2.l1")
    .bind("Bộ mã hoá (sửa tay)")
    .execute(f.pipeline.library().store().pool())
    .await
    .unwrap_or_else(|e| panic!("insert human: {e}"));
    for text in [
        answer("Mô hình"),
        answer("Hình 1 cho thấy mô hình."),
        answer("Mô hình."),
        r#"{"labels": [{"id": "s1.b2.l2", "translation": "trạng thái ẩn ⟦M1⟧"}]}"#.to_owned(),
        STANDALONE.to_owned(),
    ] {
        f.mock.push_text(text);
    }
    let reports = f.translate(TranslateOptions::default()).await;
    let l1 = reports.iter().find(|r| r.block_id == "s1.b2.l1");
    assert_eq!(l1.map(|r| &r.result), Some(&BlockResult::KeptHuman));
    let sent = &f.mock.requests()[3].messages[0].content;
    assert!(!sent.contains("s1.b2.l1"), "{sent}");
    let stored = library::get_translation(f.pipeline.library().store(), DOC_ID, "s1.b2.l1")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"));
    assert_eq!(stored.map(|t| t.origin), Some(TranslationOrigin::Human));
}

#[tokio::test]
async fn a_label_that_never_passes_is_saved_for_review_and_nothing_is_cached() {
    let f = fixture(true).await;
    let bad = r#"{"labels": [
        {"id": "s1.b2.l1", "translation": "Bộ mã hoá"},
        {"id": "s1.b2.l2", "translation": "trạng thái ẩn"}
    ]}"#;
    for text in [
        answer("Mô hình"),
        answer("Hình 1 cho thấy mô hình."),
        answer("Mô hình."),
        bad.to_owned(),
        bad.to_owned(),
        bad.to_owned(),
        STANDALONE.to_owned(),
    ] {
        f.mock.push_text(text);
    }
    let reports = f.translate(TranslateOptions::default()).await;
    let l2 = reports.iter().find(|r| r.block_id == "s1.b2.l2");
    assert!(matches!(
        l2.map(|r| &r.result),
        Some(BlockResult::Translated {
            status: TranslationStatus::NeedsReview,
            attempts: 3,
            ..
        })
    ));
    assert_eq!(f.text("s1.b2.l2").await.as_deref(), Some("trạng thái ẩn"));
    // Retranslating calls the LLM again: the figure was not cached.
    for text in [LABELS, STANDALONE] {
        f.mock.push_text(text);
    }
    let options = TranslateOptions {
        retranslate: true,
        user_confirmed_overwrite: false,
    };
    f.pipeline
        .translate_section(DOC_ID, "s1", options)
        .await
        .unwrap_or_else(|e| panic!("again: {e}"));
    assert_eq!(
        f.text("s1.b2.l2").await.as_deref(),
        Some("trạng thái ẩn ⟦M1⟧")
    );
}

#[tokio::test]
async fn progress_counts_labels_and_without_a_figure_agent_they_are_left() {
    let f = fixture(true).await;
    f.push_all();
    let mut events = Vec::new();
    f.pipeline
        .translate_section_with_progress(DOC_ID, "s1", TranslateOptions::default(), |e| {
            events.push(e)
        })
        .await
        .unwrap_or_else(|e| panic!("translate: {e}"));
    assert_eq!(events[0], TranslateEvent::SectionStarted { total: 6 });
    let finished = events
        .iter()
        .filter(|e| matches!(e, TranslateEvent::BlockFinished { .. }))
        .count();
    assert_eq!(finished, 6);

    let plain = fixture(false).await;
    for text in [
        answer("Mô hình"),
        answer("Hình 1 cho thấy mô hình."),
        answer("Mô hình."),
    ] {
        plain.mock.push_text(text);
    }
    let reports = plain.translate(TranslateOptions::default()).await;
    assert_eq!(ids(&reports), ["s1.h", "s1.b1", "s1.b2"]);
    assert_eq!(plain.text("s1.b2.l1").await, None);
}

/// The document with a table in place of its figures, whose cells are `texts`.
fn with_table(texts: &[String]) -> Document {
    let mut doc = document();
    let labels = texts.iter().enumerate();
    doc.sections[0].blocks = vec![Block::Table {
        id: "s1.b1".into(),
        markdown: "| Model |".into(),
        caption: None,
        page: None,
        labels: labels
            .map(|(i, text)| label(&format!("s1.b1.l{}", i + 1), text))
            .collect(),
    }];
    doc
}

async fn import(f: &Fixture, doc: &Document) {
    f.pipeline
        .import_document(doc)
        .await
        .unwrap_or_else(|e| panic!("import: {e}"));
}

#[tokio::test]
async fn cells_with_the_same_words_are_sent_once() {
    let f = fixture(true).await;
    let texts = ["Model", "Size", "Model"].map(str::to_owned);
    import(&f, &with_table(&texts)).await;
    f.mock.push_text(answer("Mô hình"));
    f.mock.push_text(
        r#"{"labels": [
            {"id": "s1.b1.l1", "translation": "Mô hình"},
            {"id": "s1.b1.l2", "translation": "Kích thước"}
        ]}"#,
    );
    let reports = f.translate(TranslateOptions::default()).await;
    let mut done = ids(&reports);
    done.sort_unstable();
    assert_eq!(done, ["s1.b1.l1", "s1.b1.l2", "s1.b1.l3", "s1.h"]);
    assert_eq!(f.text("s1.b1.l1").await.as_deref(), Some("Mô hình"));
    assert_eq!(f.text("s1.b1.l3").await.as_deref(), Some("Mô hình"));
    let request = &f.mock.requests()[1].messages[0].content;
    assert!(!request.contains("s1.b1.l3"), "{request}");
}

#[tokio::test]
async fn a_large_table_is_sent_in_parts() {
    let f = fixture(true).await;
    let texts: Vec<String> = (1..=100).map(|i| format!("Cell number {i}")).collect();
    import(&f, &with_table(&texts)).await;
    f.mock.push_text(answer("Mô hình"));
    for part in [1..=80, 81..=100] {
        let labels: Vec<serde_json::Value> = part
            .map(|i| serde_json::json!({"id": format!("s1.b1.l{i}"), "translation": format!("Ô số {i}")}))
            .collect();
        f.mock
            .push_text(serde_json::json!({ "labels": labels }).to_string());
    }
    let reports = f.translate(TranslateOptions::default()).await;
    assert_eq!(reports.len(), 101);
    assert_eq!(f.mock.requests().len(), 3);
    assert_eq!(f.text("s1.b1.l100").await.as_deref(), Some("Ô số 100"));
}
