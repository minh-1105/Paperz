//! PaperZ desktop app (architecture.md, section 6.5).

// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;

use std::path::PathBuf;

use anyhow::Context;
use paperz_core::library::Library;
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

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let dir = data_dir(app)?;
    let library = tauri::async_runtime::block_on(Library::open(&dir))
        .with_context(|| format!("cannot open the library at {}", dir.display()))?;
    tracing::info!(dir = %dir.display(), "library opened");
    app.manage(AppState::new(library));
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
        .setup(setup)
        .invoke_handler(tauri::generate_handler![
            commands::list_papers,
            commands::paper_overview,
            commands::section_view,
        ])
        .run(tauri::generate_context!())
        .context("the app stopped with an error")
}
