//! Tauri commands: a thin layer that checks input and calls the library or the pipeline
//! (agents.md: no business logic here). Errors reach the UI as their message.

use std::path::Path;

use paperz_core::library::{self, PaperOverview, PaperSummary, SectionView};
use paperz_pipeline::arxiv::{ArxivImportError, import_arxiv as import_from_arxiv};
use paperz_pipeline::pdf::{
    PageProgress, PdfError, Sidecar, SidecarError, import_pdf as import_file,
};
use paperz_pipeline::summary::ImportSummary;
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
