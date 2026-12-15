//! What every command shares.

use std::path::PathBuf;
use std::sync::Arc;

use paperz_core::arxiv::{ArxivClient, HttpFetch};
use paperz_core::library::Library;
use paperz_llm::KeyStore;
use tokio::sync::{Mutex, watch};

pub struct AppState {
    pub library: Library,
    pub arxiv: ArxivClient<HttpFetch>,
    /// The program that reads PDFs, started for each PDF import. `None` if it was not found.
    pub pdf_parser: Option<PathBuf>,
    /// API keys for the LLM providers (the OS keychain).
    pub keys: Arc<dyn KeyStore>,
    /// Held while importing or translating, as in `mcp-server`: imports unpack into a
    /// per-paper directory, and a re-import during a translation could put that translation on
    /// another text.
    pub writing: Mutex<()>,
    /// Bumped to stop the running translation; each run watches it from its start.
    pub stop_translation: watch::Sender<u64>,
}

impl AppState {
    pub fn new(
        library: Library,
        arxiv: ArxivClient<HttpFetch>,
        pdf_parser: Option<PathBuf>,
        keys: Arc<dyn KeyStore>,
    ) -> Self {
        Self {
            library,
            arxiv,
            pdf_parser,
            keys,
            writing: Mutex::new(()),
            stop_translation: watch::channel(0).0,
        }
    }
}
