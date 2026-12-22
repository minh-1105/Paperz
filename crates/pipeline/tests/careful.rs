//! Careful mode: the Reviewer checks every translation before it is saved.

use std::sync::Arc;

use paperz_agents::{Reviewer, ReviewerConfig, Translator, TranslatorConfig};
use paperz_core::library::{self, Library, StoredTranslation};
use paperz_core::schema::{Block, Document, SCHEMA_VERSION, Section, Source, SourceKind};
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_llm::{LlmError, MockProvider};
use paperz_pipeline::{BlockResult, Pipeline, PipelineError, TranslateOptions};

const DOC_ID: &str = "sha256:test";
const TRANSLATED: &str = r#"{"translation": "Chúng tôi dùng ⟦M1⟧."}"#;
const APPROVED: &str = r#"{"issues": [], "corrected_translation": null}"#;
const CORRECTED: &str = r#"{"issues": [{"kind": "wrong_meaning", "explanation": "Thiếu phủ định."}],
    "corrected_translation": "Chúng tôi không dùng ⟦M1⟧."}"#;
const BAD_FIX: &str = r#"{"issues": [{"kind": "wrong_meaning", "explanation": "Thiếu phủ định."}],
    "corrected_translation": "Chúng tôi không dùng."}"#;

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
    let doc = Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "A Synthetic Paper".into(),
        authors: vec![],
        sections: vec![Section {
            id: "s1".into(),
            heading: String::new(),
            level: 1,
            blocks: vec![Block::Paragraph {
                id: "s1.b1".into(),
                text: "We do not use ⟦M1⟧.".into(),
                page: None,
            }],
        }],
        placeholders: Default::default(),
        references: vec![],
    };
    library
        .save_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    Fixture {
        _dir: dir,
        library,
        mock: Arc::new(MockProvider::new()),
    }
}

impl Fixture {
    fn script(&self, answers: &[&str]) {
        for answer in answers {
            self.mock.push_text(*answer);
        }
    }

    fn pipeline(&self, reviewer_model: Option<&str>) -> Pipeline<Arc<MockProvider>> {
        let config = TranslatorConfig::new("test-model", TranslationMode::Careful);
        let translator =
            Translator::new(Arc::clone(&self.mock), config).unwrap_or_else(|e| panic!("{e}"));
        let pipeline = Pipeline::new(self.library.clone(), translator);
        match reviewer_model {
            Some(model) => pipeline.with_reviewer(
                Reviewer::new(Arc::clone(&self.mock), ReviewerConfig::new(model))
                    .unwrap_or_else(|e| panic!("{e}")),
            ),
            None => pipeline,
        }
    }

    async fn try_translate(
        &self,
        reviewer_model: Option<&str>,
    ) -> Result<BlockResult, PipelineError> {
        let options = TranslateOptions {
            retranslate: true,
            ..TranslateOptions::default()
        };
        let mut reports = self
            .pipeline(reviewer_model)
            .translate_section(DOC_ID, "s1", options)
            .await?;
        assert_eq!(reports.len(), 1);
        Ok(reports.remove(0).result)
    }

    /// Returns `(status, from_cache, attempts, number of issues)`.
    async fn translate(&self, reviewer: Option<&str>) -> (TranslationStatus, bool, u32, usize) {
        match self.try_translate(reviewer).await {
            Ok(BlockResult::Translated {
                status,
                from_cache,
                attempts,
                issues,
            }) => (status, from_cache, attempts, issues.len()),
            other => panic!("not translated: {other:?}"),
        }
    }

    async fn stored(&self) -> Option<StoredTranslation> {
        library::get_translation(self.library.store(), DOC_ID, "s1.b1")
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }

    async fn stored_text(&self) -> String {
        self.stored().await.map(|t| t.text).unwrap_or_default()
    }

    async fn usage_rows(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM llm_usage")
            .fetch_one(self.library.store().pool())
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }
}

use TranslationStatus::{NeedsReview, Ok as StatusOk};

#[tokio::test]
async fn a_corrected_translation_is_saved_and_cached() {
    let f = fixture().await;
    f.script(&[TRANSLATED, CORRECTED]);
    assert_eq!(
        f.translate(Some("test-model")).await,
        (StatusOk, false, 2, 1)
    );
    assert_eq!(f.stored_text().await, "Chúng tôi không dùng ⟦M1⟧.");
    assert_eq!(f.usage_rows().await, 2);

    // Again: from the cache, with neither agent called.
    assert_eq!(
        f.translate(Some("test-model")).await,
        (StatusOk, true, 0, 0)
    );
    assert_eq!(f.stored_text().await, "Chúng tôi không dùng ⟦M1⟧.");
    assert_eq!(f.mock.requests().len(), 2);
}

#[tokio::test]
async fn an_approved_translation_is_saved_as_it_is() {
    let f = fixture().await;
    f.script(&[TRANSLATED, APPROVED]);
    assert_eq!(
        f.translate(Some("test-model")).await,
        (StatusOk, false, 2, 0)
    );
    assert_eq!(f.stored_text().await, "Chúng tôi dùng ⟦M1⟧.");
}

#[tokio::test]
async fn an_unusable_correction_is_marked_and_not_cached() {
    let f = fixture().await;
    f.script(&[TRANSLATED, BAD_FIX, BAD_FIX, BAD_FIX]);
    assert_eq!(
        f.translate(Some("test-model")).await,
        (NeedsReview, false, 4, 1)
    );
    let stored = f.stored().await.unwrap_or_else(|| panic!("nothing saved"));
    assert_eq!(stored.text, "Chúng tôi dùng ⟦M1⟧.");
    assert_eq!(stored.status, NeedsReview);

    f.script(&[TRANSLATED, APPROVED]);
    assert_eq!(
        f.translate(Some("test-model")).await,
        (StatusOk, false, 2, 0)
    );
}

#[tokio::test]
async fn a_rejected_translation_is_not_reviewed() {
    let f = fixture().await;
    let dropped = r#"{"translation": "Chúng tôi dùng."}"#;
    f.script(&[dropped, dropped, dropped]);
    assert_eq!(
        f.translate(Some("test-model")).await,
        (NeedsReview, false, 3, 0)
    );
}

#[tokio::test]
async fn the_cache_tells_reviewed_translations_and_reviewers_apart() {
    let f = fixture().await;
    f.script(&[TRANSLATED]);
    assert_eq!(f.translate(None).await, (StatusOk, false, 1, 0));
    for model in ["test-model", "other-model"] {
        f.script(&[TRANSLATED, CORRECTED]);
        assert_eq!(f.translate(Some(model)).await, (StatusOk, false, 2, 1));
    }
}

#[tokio::test]
async fn a_failed_review_saves_nothing_but_records_the_translation_cost() {
    let f = fixture().await;
    f.script(&[TRANSLATED]);
    f.mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    assert!(f.try_translate(Some("test-model")).await.is_err());
    assert!(f.stored().await.is_none());
    assert_eq!(f.usage_rows().await, 1);
}

#[tokio::test]
async fn terms_from_the_review_are_proposed_never_approved_and_never_twice() {
    use paperz_core::glossary::storage::{self, TermInput, TermStatus};
    let f = fixture().await;
    let store = f.library.store();
    // Already decided by the user: not proposed again.
    storage::propose_term(store, &TermInput::translated("use", "dùng"), "agent:test")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let rejected = storage::list_terms(store, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    storage::reject_term(store, rejected[0].id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let with_terms = r#"{"issues": [], "corrected_translation": null, "terms": [
        {"source_term": "use", "target_term": "sử dụng", "keep_english": false},
        {"source_term": "We", "target_term": "chúng tôi", "keep_english": false}
    ]}"#;
    f.script(&[TRANSLATED, with_terms]);
    f.translate(Some("strong-model")).await;

    let terms = storage::list_terms(store, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let pending: Vec<&str> = terms
        .iter()
        .filter(|t| t.status == TermStatus::Pending)
        .map(|t| t.source_term.as_str())
        .collect();
    assert_eq!(pending, ["We"]);
    assert_eq!(
        terms
            .iter()
            .find(|t| t.source_term == "We")
            .map(|t| t.proposed_by.as_str()),
        Some("agent:reviewer")
    );
}
