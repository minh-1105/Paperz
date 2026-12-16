//! What every command shares.

use std::path::PathBuf;
use std::sync::Arc;

use paperz_core::academic::AcademicClient;
use paperz_core::arxiv::{ArxivClient, HttpFetch};
use paperz_core::library::Library;
use paperz_core::projects::Projects;
use paperz_llm::KeyStore;
use paperz_pipeline::latest::Latest;
use paperz_pipeline::tex::TexInstall;
use tokio::sync::{Mutex, watch};

pub struct AppState {
    pub library: Library,
    pub arxiv: ArxivClient<HttpFetch>,
    /// OpenAlex and PubMed Central, for import by DOI or PMCID.
    pub academic: AcademicClient<HttpFetch>,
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
    /// The TeX found on this machine: `None` until first looked for, then the answer
    /// (`Some(None)` = not found). Held during a lookup, so only one runs at a time.
    pub tex: Mutex<Option<Option<TexInstall>>>,
    /// The LaTeX projects, in `<data-dir>/projects/`.
    pub projects: Projects,
    /// One compile per project; a new one stops the one running.
    pub compiles: Latest,
}

impl AppState {
    pub fn new(
        library: Library,
        arxiv: ArxivClient<HttpFetch>,
        academic: AcademicClient<HttpFetch>,
        pdf_parser: Option<PathBuf>,
        keys: Arc<dyn KeyStore>,
    ) -> Self {
        let projects = Projects::new(library.paths().projects());
        Self {
            projects,
            library,
            arxiv,
            academic,
            pdf_parser,
            keys,
            writing: Mutex::new(()),
            stop_translation: watch::channel(0).0,
            tex: Mutex::new(None),
            compiles: Latest::default(),
        }
    }
}
