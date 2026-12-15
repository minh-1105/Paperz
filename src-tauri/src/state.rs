//! What every command shares.

use std::path::PathBuf;

use paperz_core::arxiv::{ArxivClient, HttpFetch};
use paperz_core::library::Library;
use tokio::sync::Mutex;

pub struct AppState {
    pub library: Library,
    pub arxiv: ArxivClient<HttpFetch>,
    /// The program that reads PDFs, started for each PDF import. `None` if it was not found.
    pub pdf_parser: Option<PathBuf>,
    /// Held while importing or translating, as in `mcp-server`: imports unpack into a
    /// per-paper directory, and a re-import during a translation could put that translation on
    /// another text.
    pub writing: Mutex<()>,
}

impl AppState {
    pub fn new(
        library: Library,
        arxiv: ArxivClient<HttpFetch>,
        pdf_parser: Option<PathBuf>,
    ) -> Self {
        Self {
            library,
            arxiv,
            pdf_parser,
            writing: Mutex::new(()),
        }
    }
}
