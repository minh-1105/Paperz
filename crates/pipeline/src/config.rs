//! Which LLM translates in which mode, and building a [`Pipeline`] for it.
//!
//! Models and the Ollama address are rows of the `settings` table; API keys come from a
//! [`KeyStore`]. There is no default model: paper text goes only where the user chose.

use std::sync::Arc;

use paperz_agents::{
    FigureTranslator, FigureTranslatorConfig, Reviewer, ReviewerConfig, Terminology,
    TerminologyConfig, Translator, TranslatorConfig, TranslatorError,
};
use paperz_core::library::Library;
use paperz_core::settings;
use paperz_core::store::Store;
use paperz_core::translation::TranslationMode;
use paperz_llm::gateway::normalize_base_url;
use paperz_llm::{
    GenaiProvider, KeyError, KeyStore, LlmError, ModelRef, ModelRefError, OnWait, ProviderKind,
};

use schemars::JsonSchema;
use serde::Serialize;

use crate::Pipeline;

/// Where Ollama listens unless the user says otherwise.
pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434/";

const OLLAMA_URL: &str = "llm.ollama.base_url";

/// The model that reviews careful translations; unset, the translation model does.
const REVIEW_MODEL: &str = "llm.model.review";

fn model_key(mode: TranslationMode) -> &'static str {
    match mode {
        TranslationMode::Draft => "llm.model.draft",
        TranslationMode::Careful => "llm.model.careful",
    }
}

/// Errors from reading the LLM configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("no model is set for {} translations", .0.as_str())]
    ModelNotSet(TranslationMode),
    /// Does not show the name: it is a secret.
    #[error("that looks like an API key, not a model name")]
    ModelIsKey,
    #[error(transparent)]
    Model(#[from] ModelRefError),
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error(transparent)]
    Llm(#[from] LlmError),
    #[error(transparent)]
    Translator(#[from] TranslatorError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("reading the API key was interrupted")]
    Interrupted,
}

/// The model chosen for `mode`.
pub async fn model(store: &Store, mode: TranslationMode) -> Result<Option<ModelRef>, ConfigError> {
    let value = settings::get(store, model_key(mode)).await?;
    let model: Option<ModelRef> = value.map(|v| v.parse()).transpose()?;
    // Saved before names were checked: as good as none, and not to be sent or shown.
    Ok(model.filter(|m| !looks_like_key(m.name())))
}

/// The model chosen to review careful translations, if one apart from the translation
/// model is.
pub async fn review_model(store: &Store) -> Result<Option<ModelRef>, ConfigError> {
    let value = settings::get(store, REVIEW_MODEL).await?;
    let model: Option<ModelRef> = value.map(|v| v.parse()).transpose()?;
    Ok(model.filter(|m| !looks_like_key(m.name())))
}

/// Chooses the model that reviews careful translations; `None`: the translation model.
pub async fn set_review_model(store: &Store, model: Option<&ModelRef>) -> Result<(), ConfigError> {
    match model {
        Some(model) if looks_like_key(model.name()) => Err(ConfigError::ModelIsKey),
        Some(model) => Ok(settings::set(store, REVIEW_MODEL, &model.to_string()).await?),
        None => Ok(settings::remove(store, REVIEW_MODEL).await?),
    }
}

/// Whether a model name is an API key pasted into the wrong field, by the providers' prefixes.
fn looks_like_key(name: &str) -> bool {
    ["sk-", "AIza", "AQ."].iter().any(|p| name.starts_with(p)) && name.len() >= 20
}

/// Chooses the model for `mode`.
pub async fn set_model(
    store: &Store,
    mode: TranslationMode,
    model: &ModelRef,
) -> Result<(), ConfigError> {
    if looks_like_key(model.name()) {
        return Err(ConfigError::ModelIsKey);
    }
    Ok(settings::set(store, model_key(mode), &model.to_string()).await?)
}

/// The address of the Ollama server.
pub async fn ollama_url(store: &Store) -> Result<String, ConfigError> {
    let url = settings::get(store, OLLAMA_URL).await?;
    Ok(url.unwrap_or_else(|| DEFAULT_OLLAMA_URL.to_owned()))
}

/// Changes the address of the Ollama server.
pub async fn set_ollama_url(store: &Store, url: &str) -> Result<(), ConfigError> {
    Ok(settings::set(store, OLLAMA_URL, &normalize_base_url(url)?).await?)
}

/// What the user has set up, for a settings screen. Holds whether each key is set, never a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LlmSettings {
    /// `provider::model` for drafts, if chosen.
    pub draft: Option<String>,
    /// `provider::model` for careful translations, if chosen.
    pub careful: Option<String>,
    /// `provider::model` that reviews careful translations, if one apart from the
    /// translation model is chosen.
    pub review: Option<String>,
    pub ollama_url: String,
    /// The providers that need a key, in a fixed order.
    pub keys: Vec<KeyState>,
}

/// Whether a provider's API key is in the key store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct KeyState {
    pub provider: String,
    pub set: bool,
}

/// The models, the Ollama address and which keys are set. A key that cannot be read counts
/// as not set.
pub async fn llm_settings(
    store: &Store,
    keys: &Arc<dyn KeyStore>,
) -> Result<LlmSettings, ConfigError> {
    let draft = model(store, TranslationMode::Draft).await?;
    let careful = model(store, TranslationMode::Careful).await?;
    let review = review_model(store).await?;
    let ollama_url = ollama_url(store).await?;
    // Keychains block, and on Linux must not be called from an async task.
    let keys = Arc::clone(keys);
    let states = tokio::task::spawn_blocking(move || {
        ProviderKind::ALL
            .into_iter()
            .filter(|kind| kind.needs_key())
            .map(|kind| KeyState {
                provider: kind.as_str().to_owned(),
                set: matches!(keys.get(kind), Ok(Some(_))),
            })
            .collect()
    })
    .await
    .map_err(|_| ConfigError::Interrupted)?;
    Ok(LlmSettings {
        draft: draft.map(|m| m.to_string()),
        careful: careful.map(|m| m.to_string()),
        review: review.map(|m| m.to_string()),
        ollama_url,
        keys: states,
    })
}

/// The model to use for `mode`: the one chosen for it, or the one chosen for the other mode.
/// The app asks for one model only, so a library may have either.
async fn model_or_other(store: &Store, mode: TranslationMode) -> Result<ModelRef, ConfigError> {
    let other = match mode {
        TranslationMode::Draft => TranslationMode::Careful,
        TranslationMode::Careful => TranslationMode::Draft,
    };
    if let Some(chosen) = model(store, mode).await? {
        return Ok(chosen);
    }
    model(store, other)
        .await?
        .ok_or(ConfigError::ModelNotSet(mode))
}

/// The model the user set for `mode`, and its provider with the user's key.
async fn provider_for(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
    mode: TranslationMode,
) -> Result<(ModelRef, GenaiProvider), ConfigError> {
    let store = library.store();
    let model = model_or_other(store, mode).await?;
    let provider = provider_of(library, keys, model.provider()).await?;
    Ok((model, provider))
}

/// `kind` with the user's key, or at the user's address.
async fn provider_of(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
    kind: ProviderKind,
) -> Result<GenaiProvider, ConfigError> {
    Ok(if kind == ProviderKind::Ollama {
        let store = library.store();
        GenaiProvider::new(kind, None, Some(&ollama_url(store).await?))?
    } else {
        // Keychains block, and on Linux must not be called from an async task.
        let keys = Arc::clone(keys);
        let key = tokio::task::spawn_blocking(move || keys.get(kind))
            .await
            .map_err(|_| ConfigError::Interrupted)??;
        GenaiProvider::new(kind, key, None)?
    })
}

/// The models `kind` offers with the user's key.
pub async fn list_models(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
    kind: ProviderKind,
) -> Result<Vec<String>, ConfigError> {
    Ok(provider_of(library, keys, kind).await?.models().await?)
}

/// Asks `model` for one word, to see that it works with the user's key. No paper text is sent.
pub async fn check_model(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
    model: &ModelRef,
) -> Result<(), ConfigError> {
    if looks_like_key(model.name()) {
        return Err(ConfigError::ModelIsKey);
    }
    let provider = provider_of(library, keys, model.provider()).await?;
    Ok(provider.check(model.name()).await?)
}

/// The Terminology agent, with the model the app translates with.
pub async fn terminology_for(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
) -> Result<Terminology<GenaiProvider>, ConfigError> {
    let (model, provider) = provider_for(library, keys, TranslationMode::Careful).await?;
    Ok(Terminology::new(
        provider,
        TerminologyConfig::new(model.name()),
    )?)
}

/// A pipeline that translates with the model and key the user set for `mode`.
/// In careful mode the review model, or the same model if none is set, reviews each
/// translation.
pub async fn pipeline_for(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
    mode: TranslationMode,
) -> Result<Pipeline<Arc<GenaiProvider>>, ConfigError> {
    pipeline_with_waits(library, keys, mode, None).await
}

/// [`pipeline_for`], calling `on_wait` before each wait between retries of a request.
pub async fn pipeline_with_waits(
    library: &Library,
    keys: &Arc<dyn KeyStore>,
    mode: TranslationMode,
    on_wait: Option<OnWait>,
) -> Result<Pipeline<Arc<GenaiProvider>>, ConfigError> {
    let (model, provider) = provider_for(library, keys, mode).await?;
    let waiting = |provider: GenaiProvider| match &on_wait {
        Some(on_wait) => Arc::new(provider.with_on_wait(Arc::clone(on_wait))),
        None => Arc::new(provider),
    };
    let provider = waiting(provider);
    let translator = Translator::new(
        Arc::clone(&provider),
        TranslatorConfig::new(model.name(), mode),
    )?;
    let figure = FigureTranslator::new(
        Arc::clone(&provider),
        FigureTranslatorConfig::new(model.name(), mode),
    )?;
    let pipeline = Pipeline::new(library.clone(), translator).with_figure_translator(figure);
    Ok(match mode {
        TranslationMode::Draft => pipeline,
        TranslationMode::Careful => {
            let (review, reviewing) = match review_model(library.store()).await? {
                Some(review) if review.provider() != model.provider() => {
                    let other = provider_of(library, keys, review.provider()).await?;
                    (review, waiting(other))
                }
                Some(review) => (review, provider),
                None => (model, provider),
            };
            pipeline.with_reviewer(Reviewer::new(
                reviewing,
                ReviewerConfig::new(review.name()),
            )?)
        }
    })
}
