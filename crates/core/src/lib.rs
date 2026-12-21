//! PaperZ core: Document schema, content import, storage, cache and glossary.
//! Orchestration that also needs the LLM agents (import → translate → save)
//! lives in `paperz-pipeline`; the Tauri app and `mcp-server` are thin shells
//! over these two crates.

pub mod academic;
pub mod arxiv;
pub mod assets;
pub mod cache;
pub mod carry_over;
pub mod checks;
pub mod edits;
pub mod export;
pub mod glossary;
pub mod jats;
pub mod labels;
pub mod latex;
pub mod layout;
pub mod library;
pub mod paths;
pub mod placeholder;
pub mod projects;
pub mod schema;
pub mod search;
pub mod settings;
pub mod store;
pub mod translation;
