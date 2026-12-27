//! PaperZ desktop app (architecture.md, section 6.5).

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;
mod update;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use paperz_core::academic::AcademicClient;
use paperz_core::arxiv::ArxivClient;
use paperz_core::library::Library;
use paperz_llm::Keychain;
use paperz_llm::log::may_log;
use tauri::Manager;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::state::AppState;

/// `PAPERZ_DATA_DIR` if set (to share a library with `mcp-server`), else the OS app-data
/// directory.
fn data_dir(app: &tauri::App) -> anyhow::Result<PathBuf> {
    match std::env::var_os("PAPERZ_DATA_DIR") {
        Some(dir) => Ok(std::path::absolute(PathBuf::from(dir))?),
        None => Ok(app.path().app_data_dir()?),
    }
}

/// The PDF reader: `PAPERZ_PDF_PARSER` if set; else the one the installed app
/// ships; else, in a debug build, the one in this repo's `sidecars/pdf-parser/.venv` (after
/// `uv sync --extra full`).
fn pdf_parser() -> Option<PathBuf> {
    if let Some(program) = std::env::var_os("PAPERZ_PDF_PARSER") {
        return Some(PathBuf::from(program));
    }
    if let Some(program) = paperz_pipeline::pdf::bundled_parser() {
        return Some(program);
    }
    if cfg!(debug_assertions) {
        let venv =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../sidecars/pdf-parser/.venv");
        let program = if cfg!(windows) {
            venv.join("Scripts/pdf-parser.exe")
        } else {
            venv.join("bin/pdf-parser")
        };
        // Absolute, as a program started on Windows needs one.
        if let Ok(program) = std::path::absolute(program)
            && program.is_file()
        {
            return Some(program);
        }
    }
    None
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let dir = data_dir(app)?;
    let library = tauri::async_runtime::block_on(Library::open(&dir))
        .with_context(|| format!("cannot open the library at {}", dir.display()))?;
    tracing::info!(dir = %dir.display(), "library opened");
    // Common terms wait in the glossary as proposals; the app opens without them on error.
    match tauri::async_runtime::block_on(paperz_core::glossary::seed::seed_terms(library.store())) {
        Ok(0) => {}
        Ok(n) => tracing::info!(n, "seed glossary terms proposed"),
        Err(err) => tracing::warn!(%err, "could not propose the seed glossary terms"),
    }
    let pdf_parser = pdf_parser();
    match &pdf_parser {
        Some(program) => tracing::info!(program = %program.display(), "PDF reader found"),
        None => tracing::warn!("no PDF reader; set PAPERZ_PDF_PARSER to import PDFs"),
    }
    app.manage(AppState::new(
        library,
        ArxivClient::new()?,
        AcademicClient::new()?,
        pdf_parser,
        Arc::new(Keychain),
    ));
    Ok(())
}

fn main() -> anyhow::Result<()> {
    // Same filter as `mcp-server`: crates that see keys or paper text never log.
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with(tracing_subscriber::filter::filter_fn(|m| {
            may_log(m.target())
        }))
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Updates::default())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            commands::agent_connection,
            commands::list_papers,
            commands::paper_overview,
            commands::section_view,
            commands::import_arxiv,
            commands::import_doi,
            commands::import_pdf,
            commands::rename_paper,
            commands::rename_project,
            commands::delete_paper,
            commands::delete_project,
            commands::translate_section,
            commands::cancel_translation,
            commands::llm_settings,
            commands::set_model,
            commands::set_review_model,
            commands::list_models,
            commands::check_model,
            commands::set_ollama_url,
            commands::set_api_key,
            commands::delete_api_key,
            commands::save_translation,
            commands::keep_label,
            commands::set_aside,
            commands::reuse_draft,
            commands::drop_set_aside,
            commands::glossary_terms,
            commands::add_term,
            commands::approve_term,
            commands::reject_term,
            commands::delete_term,
            commands::propose_section_terms,
            commands::search_library,
            commands::tex_settings,
            commands::rediscover_tex,
            commands::set_compile_timeout,
            commands::list_projects,
            commands::new_project,
            commands::open_tex_file,
            commands::open_link,
            commands::new_tex_file,
            commands::scan_folder,
            commands::open_folder_project,
            commands::project_tree,
            commands::read_project_file,
            commands::write_project_file,
            commands::create_project_file,
            commands::create_project_dir,
            commands::rename_project_path,
            commands::delete_project_path,
            commands::import_project_file,
            commands::new_project_from_paper,
            commands::new_project_from_source,
            commands::new_project_from_pdf,
            commands::read_overlay_edits,
            commands::export_xliff,
            commands::import_xliff,
            commands::compile_project,
            commands::sync_to_pdf,
            commands::sync_to_source,
            commands::set_project_engine,
            commands::project_preview,
            commands::project_original,
            commands::project_existing_pdf,
            commands::save_pdf_to_folder,
            commands::rebuild_project_original,
            commands::sync_project_original,
            commands::read_project_original_tex,
            commands::read_project_bytes,
            commands::paper_asset,
            commands::paper_pdf,
            commands::export_project_pdf,
            commands::export_project_zip,
            update::check_update,
            update::download_update,
            update::install_update,
        ])
        .run(tauri::generate_context!())
        .context("the app stopped with an error")
}
