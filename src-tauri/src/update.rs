//! Updating the app itself, with Tauri's updater: `latest.json` on the repo's `main` branch
//! names the newest release, and an update is installed only if its signature fits the public
//! key in `tauri.conf.json`. The check sends nothing but the request itself.

use paperz_pipeline::update::{UpdateInfo, UpdateProgress};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Mutex;

/// The update found by the last check, and its installer once downloaded.
#[derive(Default)]
pub struct Updates {
    found: Mutex<Option<Found>>,
}

struct Found {
    update: Update,
    installer: Option<Vec<u8>>,
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The newer release, or `null` when this is the newest.
#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    updates: State<'_, Updates>,
) -> Result<Option<UpdateInfo>, String> {
    let update = app
        .updater()
        .map_err(message)?
        .check()
        .await
        .map_err(message)?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
    });
    *updates.found.lock().await = update.map(|update| Found {
        update,
        installer: None,
    });
    Ok(info)
}

/// Downloads the update found by `check_update` and checks its signature.
#[tauri::command]
pub async fn download_update(
    updates: State<'_, Updates>,
    on_progress: Channel<UpdateProgress>,
) -> Result<(), String> {
    let mut found = updates.found.lock().await;
    let found = found.as_mut().ok_or("no_update")?;
    if found.installer.is_some() {
        return Ok(());
    }
    let mut done = 0;
    let installer = found
        .update
        .download(
            |chunk, total| {
                done += u64::try_from(chunk).unwrap_or(0);
                // The window may be gone; nothing to tell then.
                let _ = on_progress.send(UpdateProgress { done, total });
            },
            || {},
        )
        .await
        .map_err(message)?;
    found.installer = Some(installer);
    Ok(())
}

/// Installs the downloaded update and restarts the app. On Windows the installer closes the
/// app and starts the new one, so this only returns if it could not begin.
#[tauri::command]
pub async fn install_update(app: AppHandle, updates: State<'_, Updates>) -> Result<(), String> {
    let found = updates.found.lock().await;
    let found = found.as_ref().ok_or("no_update")?;
    let installer = found.installer.as_ref().ok_or("no_update")?;
    tracing::info!(version = %found.update.version, "installing an update");
    found.update.install(installer).map_err(message)?;
    app.restart()
}
