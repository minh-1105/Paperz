//! Tauri commands: a thin layer that checks input and calls the library or the pipeline
//! (agents.md: no business logic here). Errors reach the UI as their message.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use paperz_core::edits::{self, HumanSave, HumanTranslation, SetAside};
use paperz_core::export::ExportLanguage;
use paperz_core::glossary::storage::{self as glossary, GlossaryError, StoredTerm, TermInput};
use paperz_core::labels::LabelMode;
use paperz_core::library::{self, LibraryError, PaperOverview, PaperSummary, SectionView};
use paperz_core::projects::{Engine, FileEntry, ProjectError, ProjectMeta};
use paperz_core::search::{self, SearchResults};
use paperz_core::translation::TranslationMode;
use std::future::Future;

use paperz_core::academic::AcademicError;
use paperz_core::export::overlay_edits::ReadError;
use paperz_core::jats::JatsImportError;
use paperz_llm::{LlmError, ModelRef, OnWait, ProviderKind};
use paperz_pipeline::arxiv::{ArxivImportError, import_arxiv as import_from_arxiv};
use paperz_pipeline::config::{self, ConfigError, LlmSettings};
use paperz_pipeline::connect::{self, AgentConnection};
use paperz_pipeline::doi::{DoiImportError, import_doi as import_from_doi};
use paperz_pipeline::folders::{self, FolderChoice, FolderScan};
use paperz_pipeline::original::{OriginalError, original_pdf, rebuild_original, sync_original};
use paperz_pipeline::pdf::{
    PageProgress, PdfError, Sidecar, SidecarError, import_pdf as import_file,
};
use paperz_pipeline::pdf_project::{
    FromPdf, FromPdfError, ReadEdits, ReadEditsError, project_from_pdf, read_edits,
};
use paperz_pipeline::projects::{
    FromPaper, FromPaperError, OpenedTex, ProjectCompile, ProjectCompileError, ProjectSyncError,
    compile_project as compile, new_project as create_project, new_tex_file as create_tex_file,
    open_tex_file as open_tex, project_from_paper, sync_to_pdf as to_pdf,
    sync_to_source as to_source,
};
use paperz_pipeline::source_project::{FromSource, FromSourceError, project_from_source};
use paperz_pipeline::summary::ImportSummary;
use paperz_pipeline::terminology::{self, TermsReport};
use paperz_pipeline::tex::compile::CompileError;
use paperz_pipeline::tex::config::{self as tex_config, TexSettings};
use paperz_pipeline::tex::synctex::{PdfSpot, SourceSpot, SyncError};
use paperz_pipeline::tex::{TexInstall, discover};
use paperz_pipeline::xliff::{
    ImportXliff, ImportXliffError, export_xliff as write_xliff, import_xliff as read_xliff,
};
use paperz_pipeline::{BlockReport, PipelineError, TranslateEvent, TranslateOptions};
use tauri::State;
use tauri::ipc::{Channel, Response};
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

/// The bytes of a figure file of a paper, for the reader. Codes: `not_found`, `too_large`.
#[tauri::command]
pub async fn paper_asset(
    state: State<'_, AppState>,
    doc_id: String,
    asset: String,
) -> Result<Response, String> {
    let file = state.library.asset(&doc_id, &asset).map_err(|e| match e {
        LibraryError::AssetNotFound { .. } => "not_found".to_owned(),
        other => message(other),
    })?;
    let size = tokio::fs::metadata(&file.path)
        .await
        .map_err(message)?
        .len();
    if size > paperz_core::projects::MAX_FILE_BYTES {
        return Err("too_large".to_owned());
    }
    let bytes = tokio::fs::read(&file.path).await.map_err(message)?;
    Ok(Response::new(bytes))
}

/// The PDF a paper was imported from, for reading it before a translated PDF exists; empty
/// for a paper from LaTeX source.
#[tauri::command]
pub async fn paper_pdf(state: State<'_, AppState>, doc_id: String) -> Result<Response, String> {
    let Some(path) = state.library.source_pdf(&doc_id).map_err(message)? else {
        return Ok(Response::new(Vec::new()));
    };
    let bytes = tokio::fs::read(&path).await.map_err(message)?;
    Ok(Response::new(bytes))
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

/// Adds a paper named by DOI or PMCID: from PubMed Central as JATS XML, or from arXiv
/// when OpenAlex knows a copy there. `on_progress` is as in [`import_arxiv`].
///
/// Errors the UI shows its own text for: `invalid_doi`, `doi_not_found`,
/// `no_full_text:<url>` (the URL of an open copy, possibly empty), `service_unavailable:<name>`
/// (a service answered with a server error; worth trying again later), `pdf_parser_missing`.
#[tauri::command]
pub async fn import_doi(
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
        let _ = on_progress.send(p);
    };
    let imported = import_from_doi(
        &state.library,
        &state.arxiv,
        &state.academic,
        id,
        || start_sidecar(&state),
        progress,
    )
    .await;
    match imported {
        Ok(paper) => Ok(ImportSummary::of_doi(&paper)),
        Err(e) => Err(doi_error(e)),
    }
}

fn doi_error(error: DoiImportError) -> String {
    match error {
        DoiImportError::Academic(AcademicError::InvalidId(_)) => "invalid_doi".to_owned(),
        DoiImportError::Academic(AcademicError::NotFound { .. })
        | DoiImportError::Jats(JatsImportError::Academic(AcademicError::NotFound { .. })) => {
            "doi_not_found".to_owned()
        }
        DoiImportError::Academic(AcademicError::Http { service, status })
        | DoiImportError::Jats(JatsImportError::Academic(AcademicError::Http {
            service,
            status,
        })) if status >= 500 => {
            format!("service_unavailable:{service}")
        }
        DoiImportError::NoOpenFullText { open_url, .. } => {
            format!("no_full_text:{}", open_url.unwrap_or_default())
        }
        DoiImportError::Arxiv(ArxivImportError::Pdf(PdfError::Sidecar(SidecarError::NotSetUp))) => {
            "pdf_parser_missing".to_owned()
        }
        other => message(other),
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

/// Gives a paper another title. Rejects with `busy` like `delete_paper`.
#[tauri::command]
pub async fn rename_paper(
    state: State<'_, AppState>,
    doc_id: String,
    title: String,
) -> Result<(), String> {
    let _one_at_a_time = state.writing.try_lock().map_err(|_| "busy".to_owned())?;
    state
        .library
        .rename_paper(&doc_id, &title)
        .await
        .map_err(message)
}

/// Deletes a paper with its translations; the UI asks the user first. Rejects with `busy`
/// while something is imported or translated.
#[tauri::command]
pub async fn delete_paper(state: State<'_, AppState>, doc_id: String) -> Result<(), String> {
    let _one_at_a_time = state.writing.try_lock().map_err(|_| "busy".to_owned())?;
    state.library.remove_paper(&doc_id).await.map_err(message)
}

/// A model's failure, as a code the UI turns into its own text: `<code>:<provider>`, and for
/// an unknown model also its name. `None` for the rest, which reach the UI as their message.
fn llm_error_code(error: &LlmError) -> Option<String> {
    Some(match error {
        LlmError::MissingKey { provider } => format!("missing_key:{provider}"),
        LlmError::Auth { provider } => format!("bad_key:{provider}"),
        LlmError::UnknownModel { provider, model } => format!("unknown_model:{provider}:{model}"),
        LlmError::RateLimited { provider } => format!("rate_limited:{provider}"),
        LlmError::DailyLimit { provider } => format!("daily_limit:{provider}"),
        LlmError::Overloaded { provider, .. } => format!("overloaded:{provider}"),
        LlmError::NoAnswer { provider } => format!("no_answer:{provider}"),
        LlmError::Unreachable { provider } => format!("unreachable:{provider}"),
        _ => return None,
    })
}

fn pipeline_error(error: PipelineError) -> String {
    let code = error.llm().and_then(llm_error_code);
    code.unwrap_or_else(|| message(error))
}

/// A missing setting, as a code the UI turns into its own text: `model_not_set:<mode>`, or a
/// model's failure as [`llm_error_code`] writes it. `None` for other errors, which reach the UI as their message.
fn config_error_code(error: &ConfigError) -> Option<String> {
    match error {
        ConfigError::ModelNotSet(mode) => Some(format!("model_not_set:{}", mode.as_str())),
        ConfigError::ModelIsKey => Some("model_is_key".to_owned()),
        ConfigError::Llm(error) => llm_error_code(error),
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
/// and end over `on_event`, and each wait the provider asks for (a rate limit). Each block is saved as soon as it is translated. Blocks already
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
        let waits = on_event.clone();
        let on_wait: OnWait = Arc::new(move |wait: Duration| {
            let millis = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
            let _ = waits.send(TranslateEvent::Waiting { millis });
        });
        let pipeline =
            config::pipeline_with_waits(&state.library, &state.keys, mode, Some(on_wait))
                .await
                .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))?;
        pipeline
            .translate_section_with_progress(&doc_id, &section_id, options, |event| {
                // The window may be gone; the translation goes on regardless.
                let _ = on_event.send(event);
            })
            .await
            .map_err(pipeline_error)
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
        .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))
}

/// Chooses the model that reviews careful translations, written `provider::model`; `None`
/// has the translation model review them.
#[tauri::command]
pub async fn set_review_model(
    state: State<'_, AppState>,
    model: Option<String>,
) -> Result<(), String> {
    let model: Option<ModelRef> = model
        .map(|m| m.trim().parse())
        .transpose()
        .map_err(message)?;
    config::set_review_model(state.library.store(), model.as_ref())
        .await
        .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))
}

/// The names of the models `provider_name` offers with the user's key.
#[tauri::command]
pub async fn list_models(
    state: State<'_, AppState>,
    provider_name: String,
) -> Result<Vec<String>, String> {
    let kind = provider(&provider_name)?;
    config::list_models(&state.library, &state.keys, kind)
        .await
        .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))
}

/// Asks a model, written `provider::model`, for one word to see that it works. Sends no paper
/// text and changes no setting.
#[tauri::command]
pub async fn check_model(state: State<'_, AppState>, model: String) -> Result<(), String> {
    let model: ModelRef = model.trim().parse().map_err(message)?;
    config::check_model(&state.library, &state.keys, &model)
        .await
        .map_err(|e| config_error_code(&e).unwrap_or_else(|| message(e)))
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

/// Keeps a figure label's original words, or translates it again with its last translation.
#[tauri::command]
pub async fn keep_label(
    state: State<'_, AppState>,
    doc_id: String,
    label_id: String,
    kept: bool,
) -> Result<(), String> {
    edits::set_label_kept(state.library.store(), &doc_id, &label_id, kept)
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

/// Asks the Terminology agent for terms in one section and stores them as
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
    .map_err(pipeline_error)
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

/// The TeX on this machine, looked for on first use (and again when `again`), and kept for
/// the app's run. MiKTeX or TeX Live comes first; without one, the Tectonic shipped with the
/// app, which keeps the TeX files it downloads in `<data-dir>/tectonic-cache`.
async fn tex_install(state: &AppState, again: bool) -> Option<TexInstall> {
    let mut cached = state.tex.lock().await;
    if again || cached.is_none() {
        let found = match discover::discover().await {
            Some(install) => Some(install),
            None => match bundled_tectonic() {
                Some(program) => {
                    let cache = state.library.paths().root().join("tectonic-cache");
                    discover::tectonic(&program, &cache).await
                }
                None => None,
            },
        };
        *cached = Some(found);
    }
    cached.clone().flatten()
}

/// `PAPERZ_TECTONIC` if set; else `tectonic` next to this program, where the installed app
/// has it (`src-tauri/tauri.bundle.json`).
fn bundled_tectonic() -> Option<PathBuf> {
    if let Some(program) = std::env::var_os("PAPERZ_TECTONIC") {
        return Some(PathBuf::from(program));
    }
    let exe = std::env::current_exe().ok()?;
    let program = exe.parent()?.join(format!(
        "{}{}",
        discover::TECTONIC,
        std::env::consts::EXE_SUFFIX
    ));
    program.is_file().then_some(program)
}

async fn tex_settings_of(state: &AppState, again: bool) -> Result<TexSettings, String> {
    let install = tex_install(state, again).await;
    Ok(TexSettings {
        status: tex_config::status_of(install),
        timeout_secs: tex_config::compile_timeout(state.library.store())
            .await
            .map_err(message)?,
    })
}

/// How to connect Claude Desktop or Claude Code to this library: the `mcp-server` next to
/// the app, if there is one, and what to paste.
#[tauri::command]
pub fn agent_connection(state: State<'_, AppState>) -> AgentConnection {
    let server = std::env::current_exe()
        .ok()
        .and_then(|exe| connect::mcp_server_beside(&exe));
    connect::agent_connection(server.as_deref(), state.library.paths().root())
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

// Project commands are `async` so Tauri runs them off the main thread: a synchronous command
// would hold up the window while the disk works.

/// A project error; the ones the user can act on are codes the UI words itself.
fn project_error(error: ProjectError) -> String {
    match error {
        ProjectError::InvalidPath(_) | ProjectError::InvalidId(_) => "invalid_path".to_owned(),
        ProjectError::NotFound(_) => "not_found".to_owned(),
        ProjectError::Exists(_) => "exists".to_owned(),
        ProjectError::NotText(_) => "not_text".to_owned(),
        ProjectError::TooLarge(_) => "too_large".to_owned(),
        ProjectError::ReadOnly(_) => "read_only".to_owned(),
        other => message(other),
    }
}

/// Every LaTeX project, newest first.
#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> Result<Vec<ProjectMeta>, String> {
    state.projects.list().map_err(project_error)
}

/// Creates an empty project with a `main.tex` to start from.
#[tauri::command]
pub async fn new_project(
    state: State<'_, AppState>,
    name: String,
    engine: Engine,
) -> Result<ProjectMeta, String> {
    create_project(&state.projects, &name, engine).map_err(project_error)
}

/// A web or mail address a PDF link may open in the user's browser: `http`, `https` or
/// `mailto`, without spaces or control characters, at most 2048 bytes.
fn openable_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let scheme_ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| lower.starts_with(s) && lower.len() > s.len());
    scheme_ok && url.len() <= 2048 && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Opens a link of a PDF in the user's default browser or mail program; rejects `not_link`
/// for anything but an [`openable_link`]. PaperZ itself fetches nothing.
#[tauri::command]
pub async fn open_link(url: String) -> Result<(), String> {
    if !openable_link(&url) {
        return Err("not_link".to_owned());
    }
    #[cfg(windows)]
    let mut command = {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", &url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg(&url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&url);
        c
    };
    command.spawn().map(|_| ()).map_err(message)
}

/// Opens a `.tex` file the user picked where it is: its folder becomes a project (the one it
/// already is, if opened before) whose files are written in place.
#[tauri::command]
pub async fn open_tex_file(state: State<'_, AppState>, path: String) -> Result<OpenedTex, String> {
    open_tex(&state.projects, Path::new(&path)).map_err(project_error)
}

/// Writes a new `.tex` at the path the user chose (never over a file) and opens it as
/// `open_tex_file` does.
#[tauri::command]
pub async fn new_tex_file(
    state: State<'_, AppState>,
    path: String,
    engine: Engine,
) -> Result<OpenedTex, String> {
    create_tex_file(&state.projects, Path::new(&path), engine).map_err(project_error)
}

/// The LaTeX main files in a folder the user picked, to choose a translation and its original
/// from. Rejects `not_found`.
#[tauri::command]
pub async fn scan_folder(path: String) -> Result<FolderScan, String> {
    // It reads the whole folder.
    tokio::task::spawn_blocking(move || folders::scan_folder(Path::new(&path)))
        .await
        .map_err(message)?
        .map_err(project_error)
}

/// Opens the chosen files of a folder as a project: the translation is edited where it is,
/// the original is only read. Rejects `not_found`, `invalid_path`.
#[tauri::command]
pub async fn open_folder_project(
    state: State<'_, AppState>,
    path: String,
    choice: FolderChoice,
) -> Result<OpenedTex, String> {
    let projects = state.projects.clone();
    tokio::task::spawn_blocking(move || {
        folders::open_folder_project(&projects, Path::new(&path), &choice)
    })
    .await
    .map_err(message)?
    .map_err(project_error)
}

/// Gives a project another name.
#[tauri::command]
pub async fn rename_project(
    state: State<'_, AppState>,
    project_id: String,
    name: String,
) -> Result<(), String> {
    state
        .projects
        .set_name(&project_id, &name)
        .map_err(project_error)
}

/// Deletes a project with all its files (one opened from a folder on the machine: only the
/// app's data, never that folder); the UI asks the user first. A compile of it stops.
#[tauri::command]
pub async fn delete_project(state: State<'_, AppState>, project_id: String) -> Result<(), String> {
    state
        .compiles
        .run(&project_id, async { state.projects.remove(&project_id) })
        .await
        .ok_or_else(|| "busy".to_owned())?
        .map_err(project_error)
}

/// The files and folders of a project.
#[tauri::command]
pub async fn project_tree(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<FileEntry>, String> {
    state.projects.tree(&project_id).map_err(project_error)
}

/// A text file of a project, for the editor.
#[tauri::command]
pub async fn read_project_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<String, String> {
    state
        .projects
        .read_text(&project_id, &path)
        .map_err(project_error)
}

/// Saves a text file of a project.
#[tauri::command]
pub async fn write_project_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
    text: String,
) -> Result<(), String> {
    state
        .projects
        .write_text(&project_id, &path, &text)
        .map_err(project_error)
}

/// Creates an empty file; refuses a name that is taken.
#[tauri::command]
pub async fn create_project_file(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<(), String> {
    state
        .projects
        .create_file(&project_id, &path)
        .map_err(project_error)
}

/// Creates a folder; refuses a name that is taken.
#[tauri::command]
pub async fn create_project_dir(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<(), String> {
    state
        .projects
        .create_dir(&project_id, &path)
        .map_err(project_error)
}

/// Renames or moves a file or folder; refuses a target that exists.
#[tauri::command]
pub async fn rename_project_path(
    state: State<'_, AppState>,
    project_id: String,
    from: String,
    to: String,
) -> Result<(), String> {
    state
        .projects
        .rename(&project_id, &from, &to)
        .map_err(project_error)
}

/// Deletes a file or a folder with its contents. The UI asks the user first.
#[tauri::command]
pub async fn delete_project_path(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<(), String> {
    state
        .projects
        .delete(&project_id, &path)
        .map_err(project_error)
}

/// Copies a file the user picked into a folder of the project.
#[tauri::command]
pub async fn import_project_file(
    state: State<'_, AppState>,
    project_id: String,
    source: String,
    dir: String,
) -> Result<FileEntry, String> {
    state
        .projects
        .import_file(&project_id, Path::new(&source), &dir)
        .map_err(project_error)
}

/// A compile error; the ones the user can act on are codes the UI words itself.
fn compile_failure(error: ProjectCompileError) -> String {
    match error {
        ProjectCompileError::Project(e) => project_error(e),
        ProjectCompileError::Compile(CompileError::MainMissing(_)) => "main_missing".to_owned(),
        ProjectCompileError::Compile(CompileError::ToolMissing(program)) => {
            format!("tool_missing:{program}")
        }
        ProjectCompileError::Refused(findings) => {
            let first = findings
                .first()
                .map(|f| format!("{}:{}", f.file, f.line))
                .unwrap_or_default();
            format!("refused:{first}")
        }
        other => message(other),
    }
}

/// Compiles a project (the UI saves its files first). Rejects with `no_tex` when no TeX was
/// found, and with `cancelled` when a newer compile of the same project started.
#[tauri::command]
pub async fn compile_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectCompile, String> {
    let tex = tex_install(&state, false)
        .await
        .ok_or_else(|| "no_tex".to_owned())?;
    let secs = tex_config::compile_timeout(state.library.store())
        .await
        .map_err(message)?;
    let work = compile(
        &state.projects,
        &tex,
        &project_id,
        Duration::from_secs(secs),
    );
    state
        .compiles
        .run(&project_id, work)
        .await
        .ok_or_else(|| CANCELLED.to_owned())?
        .map_err(compile_failure)
}

/// Makes a LaTeX project from a paper and its translations, in `language`.
#[tauri::command]
pub async fn new_project_from_paper(
    state: State<'_, AppState>,
    doc_id: String,
    name: String,
    language: ExportLanguage,
) -> Result<FromPaper, String> {
    project_from_paper(&state.library, &state.projects, &doc_id, &name, language)
        .await
        .map_err(|e| match e {
            FromPaperError::Project(e) => project_error(e),
            other => message(other),
        })
}

/// Makes a project from a LaTeX paper's own source with its translations written in place,
/// and compiles it when TeX is installed (leaving units that break the build in English).
/// Rejects with `not_latex` for a paper without LaTeX source, and `refused:<file>:<line>`
/// when the source runs Lua or names files outside it.
#[tauri::command]
pub async fn new_project_from_source(
    state: State<'_, AppState>,
    doc_id: String,
    name: String,
    labels: LabelMode,
) -> Result<FromSource, String> {
    let tex = tex_install(&state, false).await;
    let secs = tex_config::compile_timeout(state.library.store())
        .await
        .map_err(message)?;
    project_from_source(
        &state.library,
        &state.projects,
        tex.as_ref(),
        &doc_id,
        &name,
        labels,
        Duration::from_secs(secs),
        || start_sidecar(&state),
    )
    .await
    .map_err(|e| match e {
        FromSourceError::Project(e) => project_error(e),
        FromSourceError::NotLatex => "not_latex".to_owned(),
        FromSourceError::Refused(findings) => {
            let first = findings
                .first()
                .map(|f| format!("{}:{}", f.file, f.line))
                .unwrap_or_default();
            format!("refused:{first}")
        }
        other => message(other),
    })
}

/// Makes a project from a PDF paper: its original pages with the translations set into the
/// boxes their text took, compiled when TeX is installed; an empty name takes the title.
/// Rejects with `not_pdf`, `no_layout` (imported before layouts were kept: import the PDF
/// again) or `pdf_parser_missing`.
#[tauri::command]
pub async fn new_project_from_pdf(
    state: State<'_, AppState>,
    doc_id: String,
    name: String,
    labels: LabelMode,
) -> Result<FromPdf, String> {
    let tex = tex_install(&state, false).await;
    let secs = tex_config::compile_timeout(state.library.store())
        .await
        .map_err(message)?;
    project_from_pdf(
        &state.library,
        &state.projects,
        tex.as_ref(),
        || start_sidecar(&state),
        &doc_id,
        &name,
        labels,
        Duration::from_secs(secs),
    )
    .await
    .map_err(|e| match e {
        FromPdfError::Project(e) => project_error(e),
        FromPdfError::NotPdf => "not_pdf".to_owned(),
        FromPdfError::NoLayout => "no_layout".to_owned(),
        FromPdfError::Sidecar(SidecarError::NotSetUp) => "pdf_parser_missing".to_owned(),
        other => message(other),
    })
}

/// Saves what the user changed in the `main.tex` of a project in a paper's own layout as
/// the paper's translations (yours). A translation you changed in PaperZ since the project
/// was made is kept unless its unit is in `overwrite`. Rejects with `not_overlay`, or
/// `main_twice:<id>` / `main_unclosed:<id>` when `main.tex` cannot be read.
#[tauri::command]
pub async fn read_overlay_edits(
    state: State<'_, AppState>,
    project_id: String,
    overwrite: Vec<String>,
) -> Result<ReadEdits, String> {
    let overwrite = overwrite.into_iter().collect();
    read_edits(&state.library, &state.projects, &project_id, &overwrite)
        .await
        .map_err(|e| match e {
            ReadEditsError::Project(e) => project_error(e),
            ReadEditsError::NotOverlay => "not_overlay".to_owned(),
            ReadEditsError::Main(ReadError::Twice { id, .. }) => format!("main_twice:{id}"),
            ReadEditsError::Main(ReadError::Unclosed { id, .. }) => format!("main_unclosed:{id}"),
            other => message(other),
        })
}

/// Saves paper `doc_id` with its translations as an XLIFF 2.1 file at `dest`, a path the
/// user picked in the save dialog.
#[tauri::command]
pub async fn export_xliff(
    state: State<'_, AppState>,
    doc_id: String,
    dest: String,
) -> Result<(), String> {
    write_xliff(&state.library, &doc_id, Path::new(&dest))
        .await
        .map_err(message)
}

/// Saves the targets of the XLIFF file at `source` (picked in the open dialog) as the
/// translations of paper `doc_id` (yours). A translation you changed in PaperZ since the file
/// was written is kept unless its unit is in `overwrite`. Rejects with `other_paper` (the file
/// was written for another paper), `not_xliff` or `too_large`.
#[tauri::command]
pub async fn import_xliff(
    state: State<'_, AppState>,
    doc_id: String,
    source: String,
    overwrite: Vec<String>,
) -> Result<ImportXliff, String> {
    let overwrite = overwrite.into_iter().collect();
    read_xliff(&state.library, &doc_id, Path::new(&source), &overwrite)
        .await
        .map_err(|e| match e {
            ImportXliffError::OtherPaper => "other_paper".to_owned(),
            ImportXliffError::Xliff(_) => "not_xliff".to_owned(),
            ImportXliffError::TooLarge => "too_large".to_owned(),
            other => message(other),
        })
}

fn sync_error(error: ProjectSyncError) -> String {
    match error {
        ProjectSyncError::Project(e) => project_error(e),
        ProjectSyncError::Sync(SyncError::Missing) => "no_synctex".to_owned(),
        other => message(other),
    }
}

/// Where a line of a project file is in its last compiled PDF; `null` when SyncTeX does not
/// know. Rejects with `no_tex` or `no_synctex`.
#[tauri::command]
pub async fn sync_to_pdf(
    state: State<'_, AppState>,
    project_id: String,
    file: String,
    line: u32,
) -> Result<Option<PdfSpot>, String> {
    let tex = tex_install(&state, false)
        .await
        .ok_or_else(|| "no_tex".to_owned())?;
    to_pdf(&state.projects, &tex, &project_id, &file, line)
        .await
        .map_err(sync_error)
}

/// Which project file and line made a point of the last compiled PDF (PDF points from the
/// page's top-left); `null` when SyncTeX does not know.
#[tauri::command]
pub async fn sync_to_source(
    state: State<'_, AppState>,
    project_id: String,
    page: u32,
    x: f64,
    y: f64,
) -> Result<Option<SourceSpot>, String> {
    let tex = tex_install(&state, false)
        .await
        .ok_or_else(|| "no_tex".to_owned())?;
    to_source(&state.projects, &tex, &project_id, page, x, y)
        .await
        .map_err(sync_error)
}

/// Sets the engine a project compiles with.
#[tauri::command]
pub async fn set_project_engine(
    state: State<'_, AppState>,
    project_id: String,
    engine: Engine,
) -> Result<ProjectMeta, String> {
    state
        .projects
        .set_engine(&project_id, engine)
        .map_err(project_error)
}

/// The last PDF that compiled without errors, as raw bytes; empty when there is none yet.
#[tauri::command]
pub async fn project_preview(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Response, String> {
    let bytes = state
        .projects
        .read_preview(&project_id)
        .map_err(project_error)?;
    Ok(Response::new(bytes.unwrap_or_default()))
}

/// What `project_existing_pdf` answers: no bytes when there is no PDF to show, also for one
/// that is a link out of the folder.
fn existing_pdf_bytes(read: Result<Option<Vec<u8>>, ProjectError>) -> Result<Vec<u8>, String> {
    match read {
        Err(ProjectError::InvalidPath(_)) => Ok(Vec::new()),
        other => other.map(Option::unwrap_or_default).map_err(project_error),
    }
}

/// The PDF already beside the main file of a folder project, to show before the first
/// compile, as raw bytes; empty when the project does not show one.
#[tauri::command]
pub async fn project_existing_pdf(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Response, String> {
    existing_pdf_bytes(state.projects.existing_pdf(&project_id)).map(Response::new)
}

/// Writes the last good compile over `<main stem>.pdf` in the folder the project was opened
/// from; returns that path, relative to the folder. Rejects `not_found` (nothing compiled
/// yet), `read_only`, `invalid_path` (not a folder project).
#[tauri::command]
pub async fn save_pdf_to_folder(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    state
        .projects
        .save_pdf_to_folder(&project_id)
        .map_err(project_error)
}

/// Why the original paper cannot be shown, as a code the UI words itself.
fn original_error(error: OriginalError) -> String {
    match error {
        OriginalError::Project(e) => project_error(e),
        OriginalError::PaperMissing => "paper_missing".to_owned(),
        OriginalError::OriginalMissing(_) => "original_missing".to_owned(),
        OriginalError::TooLarge => "original_too_large".to_owned(),
        OriginalError::NoTex => "no_tex".to_owned(),
        OriginalError::Sync(SyncError::Missing) => "no_synctex".to_owned(),
        OriginalError::DoesNotCompile => "does_not_compile".to_owned(),
        OriginalError::TimedOut => "timed_out".to_owned(),
        OriginalError::Compile(CompileError::ToolMissing(program)) => {
            format!("tool_missing:{program}")
        }
        OriginalError::Refused(findings) => {
            let first = findings
                .first()
                .map(|f| format!("{}:{}", f.file, f.line))
                .unwrap_or_default();
            format!("refused:{first}")
        }
        other => message(other),
    }
}

/// The untranslated paper of a project in its own layout, as raw bytes; compiled now when
/// that was not done yet. Rejects with `paper_missing`, `original_missing`,
/// `original_too_large`, `no_tex`, `does_not_compile`, `timed_out`, `tool_missing:<program>`,
/// `refused:<file>:<line>`, or `cancelled` when a newer request for the same project started.
#[tauri::command]
pub async fn project_original(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Response, String> {
    let tex = tex_install(&state, false).await;
    let secs = tex_config::compile_timeout(state.library.store())
        .await
        .map_err(message)?;
    let work = original_pdf(
        &state.library,
        &state.projects,
        tex.as_ref(),
        &project_id,
        Duration::from_secs(secs),
    );
    // Its own slot: a compile of the translation does not stop it, nor the other way round.
    let bytes = state
        .compiles
        .run(&format!("original:{project_id}"), work)
        .await
        .ok_or_else(|| CANCELLED.to_owned())?
        .map_err(original_error)?;
    Ok(Response::new(bytes))
}

/// Builds the original on disk of a pair project again, changed or not, and returns that
/// build as raw bytes. Shares `project_original`'s slot, so the newer of the two stops the
/// other. Rejects as `project_original` does.
#[tauri::command]
pub async fn rebuild_project_original(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Response, String> {
    let tex = tex_install(&state, false).await;
    let secs = tex_config::compile_timeout(state.library.store())
        .await
        .map_err(message)?;
    let work = rebuild_original(
        &state.projects,
        tex.as_ref(),
        &project_id,
        Duration::from_secs(secs),
    );
    let bytes = state
        .compiles
        .run(&format!("original:{project_id}"), work)
        .await
        .ok_or_else(|| CANCELLED.to_owned())?
        .map_err(original_error)?;
    Ok(Response::new(bytes))
}

/// The text of the main file of a pair's original on disk, to find its headings.
#[tauri::command]
pub async fn read_project_original_tex(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<String, String> {
    state
        .projects
        .read_original_tex(&project_id)
        .map_err(project_error)
}

/// Where a line of the original's main file is in the PDF `project_original` shows; `null`
/// when that is not known, also without TeX. Rejects with `original_missing` or `no_synctex`.
#[tauri::command]
pub async fn sync_project_original(
    state: State<'_, AppState>,
    project_id: String,
    line: u32,
) -> Result<Option<PdfSpot>, String> {
    let Some(tex) = tex_install(&state, false).await else {
        return Ok(None);
    };
    sync_original(&state.projects, &tex, &project_id, line)
        .await
        .map_err(original_error)
}

/// A file of a project as raw bytes, for an image or a PDF shown in the preview pane.
#[tauri::command]
pub async fn read_project_bytes(
    state: State<'_, AppState>,
    project_id: String,
    path: String,
) -> Result<Response, String> {
    let bytes = state
        .projects
        .read_bytes(&project_id, &path)
        .map_err(project_error)?;
    Ok(Response::new(bytes))
}

/// Saves a copy of the preview PDF where the user chose.
#[tauri::command]
pub async fn export_project_pdf(
    state: State<'_, AppState>,
    project_id: String,
    dest: String,
) -> Result<(), String> {
    state
        .projects
        .export_preview(&project_id, Path::new(&dest))
        .map_err(project_error)
}

/// Saves the project as a zip (sources and the translated PDF) where the user chose.
#[tauri::command]
pub async fn export_project_zip(
    state: State<'_, AppState>,
    project_id: String,
    dest: String,
) -> Result<(), String> {
    state
        .projects
        .export_zip(&project_id, Path::new(&dest))
        .map_err(project_error)
}

#[cfg(test)]
mod tests {
    use paperz_core::translation::TranslationMode;
    use paperz_llm::{LlmError, ProviderKind};
    use paperz_pipeline::config::ConfigError;

    use paperz_core::library::LibraryError;

    use paperz_core::glossary::storage::GlossaryError;

    use paperz_core::projects::{Engine, ProjectError, Projects};
    use paperz_pipeline::original::OriginalError;
    use paperz_pipeline::tex::compile::CompileError;
    use paperz_pipeline::tex::synctex::SyncError;

    use super::{
        CANCELLED, compile_failure, config_error_code, edit_error, existing_pdf_bytes,
        glossary_error, openable_link, original_error, project_error, until_cancelled,
    };

    #[test]
    fn only_web_and_mail_links_open() {
        assert!(openable_link("https://arxiv.org/abs/1706.03762"));
        assert!(openable_link("HTTP://example.org/a?b=c#d"));
        assert!(openable_link("mailto:someone@example.org"));
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "https://",
            "https://a b",
            "https://a\nb",
            "C:\\Windows\\notepad.exe",
            "",
        ] {
            assert!(!openable_link(bad), "{bad}");
        }
        assert!(!openable_link(&format!("https://{}", "a".repeat(2050))));
    }

    #[test]
    fn project_errors_become_codes() {
        let code = |e| project_error(e);
        assert_eq!(
            code(ProjectError::InvalidPath("../x".into())),
            "invalid_path"
        );
        assert_eq!(code(ProjectError::InvalidId("X".into())), "invalid_path");
        assert_eq!(code(ProjectError::Exists("a".into())), "exists");
        assert_eq!(code(ProjectError::NotText("a".into())), "not_text");
        assert_eq!(code(ProjectError::TooLarge("a".into())), "too_large");
        assert_eq!(code(ProjectError::NotFound("a".into())), "not_found");
        assert_eq!(code(ProjectError::ReadOnly("a".into())), "read_only");
    }

    #[test]
    fn a_project_without_a_disk_original_has_no_original_tex() -> Result<(), ProjectError> {
        /// Removes the folder however the test ends.
        struct Temp(std::path::PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                // A folder left in the temp directory is not worth failing over.
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let name = format!("paperz-original-tex-{}", std::process::id());
        let root = Temp(std::env::temp_dir().join(name));
        let projects = Projects::new(&root.0);
        let made = projects.create("x", Engine::PdfLatex)?;
        let read = projects.read_original_tex(&made.id);
        assert_eq!(read.map_err(project_error), Err("invalid_path".to_owned()));
        Ok(())
    }

    #[test]
    fn compile_failures_become_codes() {
        let main = CompileError::MainMissing("main.tex".into());
        assert_eq!(compile_failure(main.into()), "main_missing");
        let tool = CompileError::ToolMissing("xelatex".into());
        assert_eq!(compile_failure(tool.into()), "tool_missing:xelatex");
        let project = ProjectError::NotFound("p".into());
        assert_eq!(compile_failure(project.into()), "not_found");
    }

    #[test]
    fn a_missing_original_says_why() {
        assert_eq!(original_error(OriginalError::NoTex), "no_tex");
        assert_eq!(original_error(OriginalError::PaperMissing), "paper_missing");
        assert_eq!(
            original_error(OriginalError::DoesNotCompile),
            "does_not_compile"
        );
        assert_eq!(original_error(OriginalError::TimedOut), "timed_out");
        let gone = OriginalError::OriginalMissing("C:/a.tex".into());
        assert_eq!(original_error(gone), "original_missing");
        assert_eq!(
            original_error(OriginalError::TooLarge),
            "original_too_large"
        );
        let tool = CompileError::ToolMissing("bibtex".into());
        assert_eq!(original_error(tool.into()), "tool_missing:bibtex");
        let project = ProjectError::NotFound("p".into());
        assert_eq!(original_error(project.into()), "not_found");
        assert_eq!(original_error(SyncError::Missing.into()), "no_synctex");
    }

    #[test]
    fn a_pdf_linked_out_of_the_folder_reads_as_none() {
        assert_eq!(
            existing_pdf_bytes(Ok(Some(b"%PDF".to_vec()))),
            Ok(b"%PDF".to_vec())
        );
        assert_eq!(existing_pdf_bytes(Ok(None)), Ok(Vec::new()));
        let outside = ProjectError::InvalidPath("main.pdf".into());
        assert_eq!(existing_pdf_bytes(Err(outside)), Ok(Vec::new()));
        let gone = ProjectError::NotFound("p".into());
        assert_eq!(existing_pdf_bytes(Err(gone)), Err("not_found".to_owned()));
    }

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
        let unknown = ConfigError::Llm(LlmError::UnknownModel {
            provider: ProviderKind::Ollama,
            model: "qwen3:8b".into(),
        });
        assert_eq!(
            config_error_code(&unknown).as_deref(),
            Some("unknown_model:ollama:qwen3:8b")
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
