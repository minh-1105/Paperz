//! Tauri commands: a thin layer that checks input and calls the library or the pipeline
//! (agents.md: no business logic here). Errors reach the UI as their message.

use std::path::Path;

use paperz_core::library::{self, PaperOverview, PaperSummary, SectionView};
use paperz_core::translation::TranslationMode;
use std::future::Future;

use paperz_llm::{LlmError, ModelRef, ProviderKind};
use paperz_pipeline::arxiv::{ArxivImportError, import_arxiv as import_from_arxiv};
use paperz_pipeline::config::{self, ConfigError, LlmSettings};
use paperz_pipeline::pdf::{
    PageProgress, PdfError, Sidecar, SidecarError, import_pdf as import_file,
};
use paperz_pipeline::summary::ImportSummary;
use paperz_pipeline::{BlockReport, TranslateEvent, TranslateOptions};
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::watch;

use crate::state::AppState;

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Every paper in the library, most recently updated first.
#[tauri::command]
pub async fn list_papers(state: State<'_, AppState>) -> Result<Vec<PaperSummary>, String> {
    library::list_papers(state.library.store())
        .await
        .map_err(message)
}

/// A paper's metadata and table of contents.
#[tauri::command]
pub async fn paper_overview(
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<PaperOverview, String> {
    state.library.paper_overview(&doc_id).await.map_err(message)
}

/// One section with its translations.
#[tauri::command]
pub async fn section_view(
    state: State<'_, AppState>,
    doc_id: String,
    section_id: String,
) -> Result<SectionView, String> {
    state
        .library
        .section_view(&doc_id, &section_id)
        .await
        .map_err(message)
}

/// Starts the PDF reader, if the app found it.
async fn start_sidecar(state: &AppState) -> Result<Sidecar, SidecarError> {
    let program = state.pdf_parser.as_ref().ok_or(SidecarError::NotSetUp)?;
    Sidecar::spawn(tokio::process::Command::new(program)).await
}

fn sidecar_message(error: impl std::fmt::Display, not_set_up: bool) -> String {
    if not_set_up {
        // Read by the UI, which shows its own text for it.
        return "pdf_parser_missing".to_owned();
    }
    message(error)
}

/// Downloads a paper from arXiv (LaTeX, or the PDF if there is no source) and adds it to the
/// library. `on_progress` gets the pages read, for a PDF only.
#[tauri::command]
pub async fn import_arxiv(
    state: State<'_, AppState>,
    id: String,
    on_progress: Channel<PageProgress>,
) -> Result<ImportSummary, String> {
    let id = id.trim();
    if id.is_empty() {
        return Err("empty_id".to_owned());
    }
    let _one_at_a_time = state.writing.lock().await;
    let progress = |p: PageProgress| {
        // The window may be gone; the import goes on regardless.
        let _ = on_progress.send(p);
    };
    match import_from_arxiv(
        &state.library,
        &state.arxiv,
        id,
        || start_sidecar(&state),
        progress,
    )
    .await
    {
        Ok(paper) => Ok(ImportSummary::of_arxiv(&paper)),
        Err(e) => {
            let not_set_up = matches!(
                e,
                ArxivImportError::Pdf(PdfError::Sidecar(SidecarError::NotSetUp))
            );
            Err(sidecar_message(e, not_set_up))
        }
    }
}

/// Reads a PDF file from disk and adds it to the library. The library keeps its own copy.
#[tauri::command]
pub async fn import_pdf(
    state: State<'_, AppState>,
    path: String,
    on_progress: Channel<PageProgress>,
) -> Result<ImportSummary, String> {
    let _one_at_a_time = state.writing.lock().await;
    let sidecar = start_sidecar(&state).await.map_err(|e| {
        let not_set_up = matches!(e, SidecarError::NotSetUp);
        sidecar_message(e, not_set_up)
    })?;
    let result = import_file(&state.library, &sidecar, Path::new(&path), |p| {
        let _ = on_progress.send(p);
    })
    .await;
    sidecar.close().await;
    result
        .map(|import| ImportSummary::of_pdf(&import))
        .map_err(message)
}

/// A missing setting, as a code the UI turns into its own text: `model_not_set:<mode>` or
/// `missing_key:<provider>`. `None` for other errors, which reach the UI as their message.
fn config_error_code(error: &ConfigError) -> Option<String> {
    match error {
        ConfigError::ModelNotSet(mode) => Some(format!("model_not_set:{}", mode.as_str())),
        ConfigError::Llm(LlmError::MissingKey { provider }) => {
            Some(format!("missing_key:{provider}"))
        }
        _ => None,
    }
}

/// What a stopped translation rejects with; the UI reads it.
const CANCELLED: &str = "cancelled";

/// Runs `work` until it ends or a stop is sent on `stop` after this call (stops sent
/// earlier were for other runs). Dropping `work` keeps the blocks it has already saved.
async fn until_cancelled<T>(
    mut stop: watch::Receiver<u64>,
    work: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    stop.mark_unchanged();
    tokio::select! {
        result = work => result,
        _ = stop.changed() => Err(CANCELLED.to_owned()),
    }
}

/// Translates one section with the model the user set for `mode`, sending each unit's start
/// and end over `on_event`. Each block is saved as soon as it is translated. Blocks already
/// translated are skipped unless `retranslate`; translations the user wrote are replaced
/// only with `overwrite_human`, which the UI sends after the user confirmed. Rejects with
/// `cancelled` after [`cancel_translation`].
#[tauri::command]
pub async fn translate_section(
    state: State<'_, AppState>,
    doc_id: String,
    section_id: String,
    mode: TranslationMode,
    retranslate: bool,
    overwrite_human: bool,
    on_event: Channel<TranslateEvent>,
) -> Result<Vec<BlockReport>, String> {
    let options = TranslateOptions {
        retranslate,
        user_confirmed_overwrite: retranslate && overwrite_human,
    };
    until_cancelled(state.stop_translation.subscribe(), async {
        let _one_at_a_time = state.writing.lock().await;
        let pipeline = config::pipeline_for(&state.library, &state.keys, mode)
            .await
            .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))?;
        pipeline
            .translate_section_with_progress(&doc_id, &section_id, options, |event| {
                // The window may be gone; the translation goes on regardless.
                let _ = on_event.send(event);
            })
            .await
            .map_err(message)
    })
    .await
}

/// Stops the running translation, if any.
#[tauri::command]
pub fn cancel_translation(state: State<'_, AppState>) {
    state
        .stop_translation
        .send_modify(|n| *n = n.wrapping_add(1));
}

/// The models, the Ollama address and which API keys are set (never the keys).
#[tauri::command]
pub async fn llm_settings(state: State<'_, AppState>) -> Result<LlmSettings, String> {
    config::llm_settings(state.library.store(), &state.keys)
        .await
        .map_err(message)
}

/// Chooses the model for `mode`, written `provider::model`.
#[tauri::command]
pub async fn set_model(
    state: State<'_, AppState>,
    mode: TranslationMode,
    model: String,
) -> Result<(), String> {
    let model: ModelRef = model.trim().parse().map_err(message)?;
    config::set_model(state.library.store(), mode, &model)
        .await
        .map_err(message)
}

/// Changes the address of the Ollama server.
#[tauri::command]
pub async fn set_ollama_url(state: State<'_, AppState>, url: String) -> Result<(), String> {
    config::set_ollama_url(state.library.store(), url.trim())
        .await
        .map_err(message)
}

fn provider(name: &str) -> Result<ProviderKind, String> {
    name.parse().map_err(message)
}

/// Stores an API key in the OS keychain. The key is never logged or sent back.
#[tauri::command]
pub async fn set_api_key(
    state: State<'_, AppState>,
    provider_name: String,
    key: String,
) -> Result<(), String> {
    let kind = provider(&provider_name)?;
    let keys = std::sync::Arc::clone(&state.keys);
    // Keychains block, and on Linux must not be called from an async task.
    tokio::task::spawn_blocking(move || keys.set(kind, &key))
        .await
        .map_err(message)?
        .map_err(message)
}

/// Removes an API key from the OS keychain.
#[tauri::command]
pub async fn delete_api_key(
    state: State<'_, AppState>,
    provider_name: String,
) -> Result<(), String> {
    let kind = provider(&provider_name)?;
    let keys = std::sync::Arc::clone(&state.keys);
    tokio::task::spawn_blocking(move || keys.delete(kind))
        .await
        .map_err(message)?
        .map_err(message)
}

#[cfg(test)]
mod tests {
    use paperz_core::translation::TranslationMode;
    use paperz_llm::{LlmError, ProviderKind};
    use paperz_pipeline::config::ConfigError;

    use super::{CANCELLED, config_error_code, until_cancelled};

    #[test]
    fn missing_settings_become_codes_the_ui_reads() {
        assert_eq!(
            config_error_code(&ConfigError::ModelNotSet(TranslationMode::Careful)).as_deref(),
            Some("model_not_set:careful")
        );
        let missing = ConfigError::Llm(LlmError::MissingKey {
            provider: ProviderKind::OpenAi,
        });
        assert_eq!(
            config_error_code(&missing).as_deref(),
            Some("missing_key:openai")
        );
        assert_eq!(config_error_code(&ConfigError::Interrupted), None);
    }

    #[tokio::test]
    async fn a_stop_ends_the_run_it_was_meant_for_only() {
        let (stop, _) = tokio::sync::watch::channel(0u64);
        // A stop sent before the run started does not touch it.
        stop.send_modify(|n| *n += 1);
        let finished = until_cancelled(stop.subscribe(), async { Ok::<_, String>(7) }).await;
        assert_eq!(finished, Ok(7));

        let rx = stop.subscribe();
        let run = tokio::spawn(until_cancelled(rx, async {
            std::future::pending::<Result<u8, String>>().await
        }));
        tokio::task::yield_now().await;
        stop.send_modify(|n| *n += 1);
        let stopped = run.await.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(stopped, Err(CANCELLED.to_owned()));
    }
}
