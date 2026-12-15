//! What the app knows about the installed TeX, for Settings, and the compile timeout.

use paperz_core::settings;
use paperz_core::store::Store;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Engine, TexInstall};

/// The compile timeout unless the user set one.
pub const DEFAULT_TIMEOUT_SECS: u64 = 60;
pub const MIN_TIMEOUT_SECS: u64 = 10;
pub const MAX_TIMEOUT_SECS: u64 = 600;

const TIMEOUT_KEY: &str = "tex.compile_timeout_secs";

/// The TeX found on this machine and which of its programs are there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TexStatus {
    /// `None` when no TeX was found.
    pub install: Option<TexInstall>,
    /// The engines present, in the order pdfLaTeX, XeLaTeX, LuaLaTeX.
    pub engines: Vec<Engine>,
    pub bibtex: bool,
    pub biber: bool,
    /// Needed for jumping between source and PDF.
    pub synctex: bool,
}

/// What Settings shows about TeX.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TexSettings {
    pub status: TexStatus,
    pub timeout_secs: u64,
}

/// Errors from changing the TeX settings.
#[derive(Debug, thiserror::Error)]
pub enum TexConfigError {
    #[error(
        "the compile timeout must be between {MIN_TIMEOUT_SECS} and {MAX_TIMEOUT_SECS} seconds, not {0}"
    )]
    TimeoutOutOfRange(u64),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Which programs of `install` are present (looked up in its folder).
pub fn status_of(install: Option<TexInstall>) -> TexStatus {
    let has = |name: &str| install.as_ref().is_some_and(|i| i.has(name));
    let engines = [Engine::PdfLatex, Engine::XeLatex, Engine::LuaLatex]
        .into_iter()
        .filter(|e| has(e.program()))
        .collect();
    TexStatus {
        engines,
        bibtex: has("bibtex"),
        biber: has("biber"),
        synctex: has("synctex"),
        install,
    }
}

/// The compile timeout in seconds. A stored value that is not a number in bounds reads as
/// the default.
pub async fn compile_timeout(store: &Store) -> Result<u64, sqlx::Error> {
    let stored = settings::get(store, TIMEOUT_KEY).await?;
    Ok(stored
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|s| (MIN_TIMEOUT_SECS..=MAX_TIMEOUT_SECS).contains(s))
        .unwrap_or(DEFAULT_TIMEOUT_SECS))
}

/// Stores the compile timeout; refuses one outside 10–600 s.
pub async fn set_compile_timeout(store: &Store, secs: u64) -> Result<(), TexConfigError> {
    if !(MIN_TIMEOUT_SECS..=MAX_TIMEOUT_SECS).contains(&secs) {
        return Err(TexConfigError::TimeoutOutOfRange(secs));
    }
    settings::set(store, TIMEOUT_KEY, &secs.to_string()).await?;
    Ok(())
}
