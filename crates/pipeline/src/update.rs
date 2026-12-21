//! What the app tells its UI about a newer release. The check and the install themselves are
//! Tauri's updater, in `src-tauri` (`update.rs`).

use schemars::JsonSchema;
use serde::Serialize;

/// A release newer than the running app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UpdateInfo {
    pub version: String,
    /// The release notes, plain text.
    pub notes: Option<String>,
}

/// How much of an update is downloaded, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UpdateProgress {
    pub done: u64,
    /// Left out when the server does not say.
    pub total: Option<u64>,
}
