//! Tauri commands: a thin layer that checks input and calls the library or the pipeline
//! (agents.md: no business logic here). Errors reach the UI as their message.

use std::path::Path;

use paperz_core::library::{self, PaperOverview, PaperSummary, SectionView};
use paperz_core::translation::TranslationMode;
use paperz_llm::LlmError;
use paperz_pipeline::arxiv::{ArxivImportError, import_arxiv as import_from_arxiv};
use paperz_pipeline::config::{self, ConfigError};
use paperz_pipeline::pdf::{
    PageProgress, PdfError, Sidecar, SidecarError, import_pdf as import_file,
};
use paperz_pipeline::summary::ImportSummary;
use paperz_pipeline::{BlockReport, TranslateEvent, TranslateOptions};
use tauri::State;
use tauri::ipc::Channel;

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

/// Translates one section with the model the user set for `mode`, sending each unit's start
/// and end over `on_event`. Each block is saved as soon as it is translated; blocks already
/// translated, and human translations, are left as they are.
#[tauri::command]
pub async fn translate_section(
    state: State<'_, AppState>,
    doc_id: String,
    section_id: String,
    mode: TranslationMode,
    on_event: Channel<TranslateEvent>,
) -> Result<Vec<BlockReport>, String> {
    let _one_at_a_time = state.writing.lock().await;
    let pipeline = config::pipeline_for(&state.library, &state.keys, mode)
        .await
        .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))?;
    pipeline
        .translate_section_with_progress(
            &doc_id,
            &section_id,
            TranslateOptions::default(),
            |event| {
                // The window may be gone; the translation goes on regardless.
                let _ = on_event.send(event);
            },
        )
        .await
        .map_err(message)
}

#[cfg(test)]
mod tests {
    use paperz_core::translation::TranslationMode;
    use paperz_llm::{LlmError, ProviderKind};
    use paperz_pipeline::config::ConfigError;

    use super::config_error_code;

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
}
