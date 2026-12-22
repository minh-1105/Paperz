//! Choosing the LLM from the settings, against a fake Ollama server.

use std::sync::Arc;

use paperz_agents::{Translator, TranslatorConfig};
use paperz_core::library::{self, Library};
use paperz_core::schema::{Block, Document, SCHEMA_VERSION, Section, Source, SourceKind};
use paperz_core::translation::TranslationMode::{Careful, Draft};
use paperz_llm::testing::{FakeResponse, FakeServer};
use paperz_llm::{
    GenaiProvider, KeyStore, LlmError, LlmProvider, MemoryKeys, ModelRef, ProviderKind,
};
use paperz_pipeline::config::{self, ConfigError};
use paperz_pipeline::{BlockResult, Pipeline, TranslateOptions};
use serde_json::json;
use sqlx::Row;

const DOC_ID: &str = "sha256:test";
const ANSWER: &str = r#"{"translation": "Xin chào."}"#;

fn document() -> Document {
    Document {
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
                text: "Hello.".into(),
                page: None,
            }],
        }],
        placeholders: Default::default(),
        references: vec![],
    }
}

async fn open() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("open library: {e}"));
    library
        .save_document(&document())
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    (dir, library)
}

fn model(text: &str) -> ModelRef {
    text.parse().unwrap_or_else(|e| panic!("{e}"))
}

async fn translate<P: LlmProvider>(pipeline: &Pipeline<P>) -> BlockResult {
    let options = TranslateOptions {
        retranslate: true,
        ..TranslateOptions::default()
    };
    let mut reports = pipeline
        .translate_section(DOC_ID, "s1", options)
        .await
        .unwrap_or_else(|e| panic!("translate: {e}"));
    assert_eq!(reports.len(), 1);
    reports.remove(0).result
}

#[tokio::test]
async fn each_mode_uses_its_own_model() {
    let (_dir, library) = open().await;
    let store = library.store();
    let memory = Arc::new(MemoryKeys::default());
    let keys: Arc<dyn KeyStore> = memory.clone();

    let unset = config::pipeline_for(&library, &keys, Draft).await;
    assert!(matches!(unset, Err(ConfigError::ModelNotSet(Draft))));

    let server = FakeServer::start([FakeResponse::ollama(ANSWER)]).await;
    let set = async {
        // Without the trailing slash.
        config::set_ollama_url(store, server.url().trim_end_matches('/')).await?;
        config::set_model(store, Draft, &model("ollama::tiny")).await?;
        config::set_model(store, Careful, &model("anthropic::claude-opus-5-5")).await
    };
    set.await.unwrap_or_else(|e| panic!("{e}"));

    let draft = config::pipeline_for(&library, &keys, Draft)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(draft.model_id(), "ollama::tiny");
    assert!(matches!(
        translate(&draft).await,
        BlockResult::Translated {
            from_cache: false,
            ..
        }
    ));
    assert_eq!(server.requests()[0].body["model"], "tiny");
    let usage =
        sqlx::query("SELECT provider, input_tokens, output_tokens, cost_usd FROM llm_usage")
            .fetch_one(store.pool())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(usage.get::<String, _>("provider"), "ollama");
    assert_eq!(usage.get::<i64, _>("input_tokens"), 11);
    assert_eq!(usage.get::<i64, _>("output_tokens"), 7);
    assert_eq!(usage.get::<Option<f64>, _>("cost_usd"), Some(0.0));

    // The other mode has no key yet, and does not fall back to Ollama.
    let no_key = config::pipeline_for(&library, &keys, Careful).await;
    assert!(matches!(
        no_key,
        Err(ConfigError::Llm(LlmError::MissingKey {
            provider: ProviderKind::Anthropic
        }))
    ));
    memory
        .set(ProviderKind::Anthropic, "k")
        .unwrap_or_else(|e| panic!("{e}"));
    let careful = config::pipeline_for(&library, &keys, Careful)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(careful.model_id(), "anthropic::claude-opus-5-5");
}

#[tokio::test]
async fn a_mode_without_a_model_uses_the_other_ones() {
    for (chosen, other) in [(Draft, Careful), (Careful, Draft)] {
        let (_dir, library) = open().await;
        let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeys::default());
        config::set_model(library.store(), chosen, &model("ollama::tiny"))
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let pipeline = config::pipeline_for(&library, &keys, other)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pipeline.model_id(), "ollama::tiny");
    }
}

#[tokio::test]
async fn an_api_key_is_no_model_name() {
    let (_dir, library) = open().await;
    let store = library.store();
    for name in [
        "gemini::AQ.not-a-real-key-000000",
        "gemini::AIzaNotARealKey0000000",
        "openai::sk-not-a-real-key-0000",
    ] {
        let error = config::set_model(store, Careful, &model(name)).await;
        let Err(error @ ConfigError::ModelIsKey) = error else {
            panic!("{name}: {error:?}");
        };
        assert!(!error.to_string().contains("real"), "{error}");
        // One saved by an earlier version counts as no model.
        paperz_core::settings::set(store, "llm.model.careful", name)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let kept = config::model(store, Careful)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(kept, None);
    }
}

#[tokio::test]
async fn only_careful_mode_reviews() {
    const CORRECTED: &str = r#"{"issues": [{"kind": "language", "explanation": "x"}],
        "corrected_translation": "Chào bạn."}"#;
    let (_dir, library) = open().await;
    let store = library.store();
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeys::default());
    let server = FakeServer::start([
        FakeResponse::ollama(ANSWER),
        FakeResponse::ollama(ANSWER),
        FakeResponse::ollama(CORRECTED),
    ])
    .await;
    config::set_ollama_url(store, server.url())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    for (mode, calls, text) in [(Draft, 1, "Xin chào."), (Careful, 3, "Chào bạn.")] {
        config::set_model(store, mode, &model("ollama::tiny"))
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let pipeline = config::pipeline_for(&library, &keys, mode)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        translate(&pipeline).await;
        assert_eq!(server.requests().len(), calls);
        let saved = library::get_translation(store, DOC_ID, "s1.b1")
            .await
            .unwrap_or_else(|e| panic!("{e}"))
            .map(|t| t.text);
        assert_eq!(saved.as_deref(), Some(text));
    }
}

#[tokio::test]
async fn providers_do_not_share_cached_translations() {
    let (_dir, library) = open().await;
    let openai = json!({
        "model": "gpt-4o",
        "choices": [{"index": 0, "finish_reason": "stop",
            "message": {"role": "assistant", "content": ANSWER}}],
        "usage": {"prompt_tokens": 1_000, "completion_tokens": 100}
    });
    let server =
        FakeServer::start([FakeResponse::ollama(ANSWER), FakeResponse::new(200, openai)]).await;
    for (kind, cost) in [(ProviderKind::Ollama, 0.0), (ProviderKind::OpenAi, 0.0035)] {
        let provider = GenaiProvider::new(kind, Some("k".to_owned()), Some(server.url()))
            .unwrap_or_else(|e| panic!("{e}"));
        // The same model name at both.
        let translator = Translator::new(provider, TranslatorConfig::new("gpt-4o", Draft))
            .unwrap_or_else(|e| panic!("{e}"));
        let pipeline = Pipeline::new(library.clone(), translator);
        for cached in [false, true] {
            let BlockResult::Translated { from_cache, .. } = translate(&pipeline).await else {
                panic!("not translated");
            };
            assert_eq!(from_cache, cached, "{kind}");
        }
        let saved = library::get_translation(library.store(), DOC_ID, "s1.b1")
            .await
            .unwrap_or_else(|e| panic!("{e}"))
            .and_then(|t| t.model);
        assert_eq!(saved, Some(format!("{kind}::gpt-4o")));
        let recorded: Option<f64> =
            sqlx::query_scalar("SELECT cost_usd FROM llm_usage ORDER BY id DESC LIMIT 1")
                .fetch_one(library.store().pool())
                .await
                .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            recorded.is_some_and(|c| (c - cost).abs() < 1e-9),
            "{recorded:?}"
        );
    }
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn settings_show_models_and_which_keys_are_set_never_the_keys() {
    let (_dir, library) = open().await;
    let store = library.store();
    let memory = Arc::new(MemoryKeys::default());
    memory
        .set(ProviderKind::OpenAi, "sk-secret")
        .unwrap_or_else(|e| panic!("{e}"));
    let keys: Arc<dyn KeyStore> = memory;

    let empty = config::llm_settings(store, &keys)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(empty.draft, None);
    assert_eq!(empty.careful, None);
    assert_eq!(empty.ollama_url, config::DEFAULT_OLLAMA_URL);

    config::set_model(store, Draft, &model("openai::gpt-x"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let settings = config::llm_settings(store, &keys)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(settings.draft.as_deref(), Some("openai::gpt-x"));
    let states: Vec<(&str, bool)> = settings
        .keys
        .iter()
        .map(|k| (k.provider.as_str(), k.set))
        .collect();
    assert_eq!(
        states,
        [("anthropic", false), ("openai", true), ("gemini", false)]
    );
    let json = serde_json::to_string(&settings).unwrap_or_else(|e| panic!("{e}"));
    assert!(!json.contains("sk-secret"), "{json}");
}

#[tokio::test]
async fn a_review_model_of_its_own_reviews_and_keeps_the_cache_apart() {
    const APPROVED: &str = r#"{"issues": [], "corrected_translation": null}"#;
    let (_dir, library) = open().await;
    let store = library.store();
    let keys: Arc<dyn KeyStore> = Arc::new(MemoryKeys::default());
    let server = FakeServer::start([
        FakeResponse::ollama(ANSWER),
        FakeResponse::ollama(APPROVED),
        FakeResponse::ollama(ANSWER),
        FakeResponse::ollama(APPROVED),
        FakeResponse::ollama(ANSWER),
        FakeResponse::ollama(APPROVED),
    ])
    .await;
    config::set_ollama_url(store, server.url())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    config::set_model(store, Careful, &model("ollama::tiny"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let settings = config::llm_settings(store, &keys)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(settings.review, None);

    for (review, reviewed_by) in [(Some("ollama::big"), "big"), (None, "tiny")] {
        config::set_review_model(store, review.map(model).as_ref())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let settings = config::llm_settings(store, &keys)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(settings.review.as_deref(), review);
        let pipeline = config::pipeline_for(&library, &keys, Careful)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let BlockResult::Translated { from_cache, .. } = translate(&pipeline).await else {
            panic!("not translated");
        };
        // Reviewed by another model: not the translation cached before.
        assert!(!from_cache);
        let requests = server.requests();
        let last = &requests[requests.len() - 2..];
        assert_eq!(last[0].body["model"], "tiny");
        assert_eq!(last[1].body["model"], reviewed_by);
    }

    // Drafts are not reviewed, by either model.
    config::set_review_model(store, Some(&model("ollama::big")))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let before = server.requests().len();
    let draft = config::pipeline_for(&library, &keys, Draft)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    translate(&draft).await;
    assert_eq!(server.requests().len(), before + 1);
}

#[tokio::test]
async fn an_api_key_is_no_review_model_either() {
    let (_dir, library) = open().await;
    let error = config::set_review_model(
        library.store(),
        Some(&model("gemini::AIzaNotARealKey0000000")),
    )
    .await;
    assert!(matches!(error, Err(ConfigError::ModelIsKey)), "{error:?}");
}
