//! MCP server binary: the PaperZ library for external agents, over stdio
//! (see architecture.md, section 8.1), and the commands that set up its LLMs.

mod cli;
mod server;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use paperz_core::arxiv::ArxivClient;
use paperz_core::library::Library;
use paperz_llm::{KeyStore, Keychain};
use rmcp::ServiceExt;
use rmcp::transport::stdio;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::cli::Command;
use crate::server::PaperzServer;

/// Crates whose logs can contain API keys, requests or answers. They stay silent
/// whatever `RUST_LOG` says.
const SILENCED: [&str; 5] = ["genai", "h2", "hyper", "hyper_util", "reqwest"];

fn may_log(target: &str) -> bool {
    !SILENCED.contains(&target.split("::").next().unwrap_or(target))
}

async fn open(dir: &Path) -> anyhow::Result<Library> {
    // Absolute, because tools return paths to the client.
    let dir = std::path::absolute(dir)?;
    Library::open(&dir)
        .await
        .with_context(|| format!("cannot open the library at {}", dir.display()))
}

async fn serve(dir: &Path, pdf_parser: Option<PathBuf>) -> anyhow::Result<()> {
    let keys: Arc<dyn KeyStore> = Arc::new(Keychain);
    let server = PaperzServer::new(open(dir).await?, ArxivClient::new()?, keys, pdf_parser);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}

/// Commands that use the keychain directly run outside the async runtime, where a
/// blocking keychain is allowed.
fn main() -> anyhow::Result<()> {
    // stdout is reserved for the MCP protocol, so logs go to stderr.
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::from_default_env())
        .with(tracing_subscriber::filter::filter_fn(|m| {
            may_log(m.target())
        }))
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .init();
    let command = cli::parse(
        std::env::args().skip(1),
        std::env::var_os("PAPERZ_DATA_DIR"),
    )?;
    match command {
        Command::SetKey(provider) => {
            eprintln!("Paste the {provider} API key and press Enter:");
            cli::set_key(&Keychain, provider, std::io::stdin().lock())?;
            eprintln!("Saved in the system keychain.");
            Ok(())
        }
        Command::DeleteKey(provider) => Ok(Keychain.delete(provider)?),
        Command::Configure(dir, setting) => {
            let runtime = tokio::runtime::Runtime::new()?;
            let library = runtime.block_on(open(&dir))?;
            runtime.block_on(cli::configure(
                &library,
                &Keychain,
                setting,
                std::io::stdout(),
            ))
        }
        Command::Serve(dir, pdf_parser) => {
            tokio::runtime::Runtime::new()?.block_on(serve(&dir, pdf_parser))
        }
    }
}

#[test]
fn crates_that_see_keys_and_papers_never_log() {
    assert!(!may_log("genai"));
    assert!(!may_log("genai::webc::web_client"));
    assert!(!may_log("h2::codec"));
    assert!(may_log("paperz_llm::gateway"));
    assert!(may_log("mcp_server"));
}
