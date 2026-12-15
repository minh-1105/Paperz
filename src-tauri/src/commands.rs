//! Tauri commands: a thin layer that checks input and calls the library or the pipeline
//! (agents.md: no business logic here). Errors reach the UI as their message.

use std::path::Path;

use paperz_core::edits::{self, HumanSave, HumanTranslation, SetAside};
use paperz_core::glossary::storage::{self as glossary, GlossaryError, StoredTerm, TermInput};
use paperz_core::library::{self, LibraryError, PaperOverview, PaperSummary, SectionView};
use paperz_core::search::{self, SearchResults};
use paperz_core::translation::TranslationMode;
use std::future::Future;

use paperz_llm::{LlmError, ModelRef, ProviderKind};
use paperz_pipeline::arxiv::{ArxivImportError, import_arxiv as import_from_arxiv};
use paperz_pipeline::config::{self, ConfigError, LlmSettings};
use paperz_pipeline::pdf::{
    PageProgress, PdfError, Sidecar, SidecarError, import_pdf as import_file,
};
use paperz_pipeline::summary::ImportSummary;
use paperz_pipeline::terminology::{self, TermsReport};
use paperz_pipeline::tex::config::{self as tex_config, TexSettings};
use paperz_pipeline::tex::discover;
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

/// A library error from an edit command; a set-aside entry that is gone (a re-import removed
/// it) is a code the UI words itself.
fn edit_error(error: LibraryError) -> String {
    match error {
        LibraryError::SetAsideNotFound { .. } => "set_aside_not_found".to_owned(),
        other => message(other),
    }
}

/// Saves a translation the user wrote. Replaces a human translation only if it is `replaces`,
/// the text the user saw; `from_set_aside` is removed from the set-aside list on success.
/// Takes no writing lock, so a running translation does not hold an edit back.
#[tauri::command]
pub async fn save_translation(
    state: State<'_, AppState>,
    doc_id: String,
    block_id: String,
    text: String,
    replaces: Option<String>,
    from_set_aside: Option<i64>,
) -> Result<HumanSave, String> {
    edits::save_human_translation(
        state.library.store(),
        &HumanTranslation {
            doc_id: &doc_id,
            block_id: &block_id,
            text: &text,
            replaces: replaces.as_deref(),
            from_set_aside,
        },
    )
    .await
    .map_err(edit_error)
}

/// The translations of a paper that re-imports set aside.
#[tauri::command]
pub async fn set_aside(
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<Vec<SetAside>, String> {
    state.library.set_aside(&doc_id).await.map_err(edit_error)
}

/// A set-aside translation prepared for another block, to finish in the editor.
#[tauri::command]
pub async fn reuse_draft(
    state: State<'_, AppState>,
    doc_id: String,
    set_aside_id: i64,
    block_id: String,
) -> Result<String, String> {
    state
        .library
        .reuse_draft(&doc_id, set_aside_id, &block_id)
        .await
        .map_err(edit_error)
}

/// Deletes a set-aside translation.
#[tauri::command]
pub async fn drop_set_aside(
    state: State<'_, AppState>,
    doc_id: String,
    id: i64,
) -> Result<(), String> {
    edits::drop_set_aside(state.library.store(), &doc_id, id)
        .await
        .map_err(edit_error)
}

/// A glossary error; the ones the user can act on are codes the UI words itself.
fn glossary_error(error: GlossaryError) -> String {
    match error {
        GlossaryError::AlreadyApproved { .. } => "already_approved".to_owned(),
        GlossaryError::Invalid(_) => "invalid_term".to_owned(),
        other => message(other),
    }
}

/// Every glossary term, whatever its status.
#[tauri::command]
pub async fn glossary_terms(state: State<'_, AppState>) -> Result<Vec<StoredTerm>, String> {
    glossary::list_terms(state.library.store(), None)
        .await
        .map_err(glossary_error)
}

/// Adds a term the user wrote; it is approved at once.
#[tauri::command]
pub async fn add_term(state: State<'_, AppState>, input: TermInput) -> Result<StoredTerm, String> {
    glossary::add_term(state.library.store(), &input)
        .await
        .map_err(glossary_error)
}

/// Approves a pending term.
#[tauri::command]
pub async fn approve_term(state: State<'_, AppState>, id: i64) -> Result<StoredTerm, String> {
    glossary::approve_term(state.library.store(), id)
        .await
        .map_err(glossary_error)
}

/// Rejects a pending term.
#[tauri::command]
pub async fn reject_term(state: State<'_, AppState>, id: i64) -> Result<StoredTerm, String> {
    glossary::reject_term(state.library.store(), id)
        .await
        .map_err(glossary_error)
}

/// Deletes a term.
#[tauri::command]
pub async fn delete_term(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    glossary::delete_term(state.library.store(), id)
        .await
        .map_err(glossary_error)
}

/// Asks the Terminology agent (draft model) for terms in one section and stores them as
/// `pending`. Sends `[done, total]` parts over `on_progress`. Takes no writing lock: it only
/// adds pending glossary rows. Missing settings reject with the codes of `translate_section`.
#[tauri::command]
pub async fn propose_section_terms(
    state: State<'_, AppState>,
    doc_id: String,
    section_id: String,
    on_progress: Channel<(usize, usize)>,
) -> Result<TermsReport, String> {
    let agent = config::terminology_for(&state.library, &state.keys)
        .await
        .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))?;
    terminology::propose_section_terms(&state.library, &agent, &doc_id, &section_id, |d, t| {
        let _ = on_progress.send((d, t));
    })
    .await
    .map_err(message)
}

/// Most hits a search returns; `total` still counts them all.
const SEARCH_LIMIT: usize = 50;

/// Titles and blocks of the library that hold every word of `query`.
#[tauri::command]
pub async fn search_library(
    state: State<'_, AppState>,
    query: String,
) -> Result<SearchResults, String> {
    search::search(state.library.store(), &query, SEARCH_LIMIT)
        .await
        .map_err(message)
}

/// The TeX status and timeout. TeX is looked for on the first call (or when `again`), and
/// the answer is kept for the app's run.
async fn tex_settings_of(state: &AppState, again: bool) -> Result<TexSettings, String> {
    let install = {
        let mut cached = state.tex.lock().await;
        if again || cached.is_none() {
            *cached = Some(discover::discover().await);
        }
        cached.clone().flatten()
    };
    Ok(TexSettings {
        status: tex_config::status_of(install),
        timeout_secs: tex_config::compile_timeout(state.library.store())
            .await
            .map_err(message)?,
    })
}

/// What TeX the app found, and the compile timeout.
#[tauri::command]
pub async fn tex_settings(state: State<'_, AppState>) -> Result<TexSettings, String> {
    tex_settings_of(&state, false).await
}

/// Looks for TeX again (after the user installed it, say).
#[tauri::command]
pub async fn rediscover_tex(state: State<'_, AppState>) -> Result<TexSettings, String> {
    tex_settings_of(&state, true).await
}

/// Sets the compile timeout; refuses one outside 10–600 s.
#[tauri::command]
pub async fn set_compile_timeout(state: State<'_, AppState>, secs: u64) -> Result<(), String> {
    tex_config::set_compile_timeout(state.library.store(), secs)
        .await
        .map_err(message)
}

#[cfg(test)]
mod tests {
    use paperz_core::translation::TranslationMode;
    use paperz_llm::{LlmError, ProviderKind};
    use paperz_pipeline::config::ConfigError;

    use paperz_core::library::LibraryError;

    use paperz_core::glossary::storage::GlossaryError;

    use super::{CANCELLED, config_error_code, edit_error, glossary_error, until_cancelled};

    #[test]
    fn already_approved_becomes_a_code() {
        let taken = GlossaryError::AlreadyApproved {
            source_term: "dropout".into(),
            existing_id: 2,
        };
        assert_eq!(glossary_error(taken), "already_approved");
        assert_eq!(glossary_error(GlossaryError::Invalid("x")), "invalid_term");
        assert_eq!(
            glossary_error(GlossaryError::NotFound(4)),
            "glossary term 4 does not exist"
        );
    }

    #[test]
    fn a_gone_set_aside_entry_becomes_a_code() {
        let gone = LibraryError::SetAsideNotFound {
            doc_id: "d".into(),
            id: 3,
        };
        assert_eq!(edit_error(gone), "set_aside_not_found");
        let other = LibraryError::PaperNotFound("d".into());
        assert_eq!(edit_error(other), "paper \"d\" is not in the library");
    }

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
