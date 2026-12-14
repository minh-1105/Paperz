//! MCP server binary: the PaperZ library for external agents, over stdio
//! (see architecture.md, section 8.1).

mod server;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use anyhow::{Context, bail};
use paperz_core::arxiv::ArxivClient;
use paperz_core::library::Library;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

use crate::server::PaperzServer;

const USAGE: &str = "usage: mcp-server --data-dir <dir>   (or set PAPERZ_DATA_DIR)";

/// The library directory from the arguments, else from `PAPERZ_DATA_DIR`.
fn data_dir(mut args: impl Iterator<Item = String>) -> anyhow::Result<PathBuf> {
    let Some(arg) = args.next() else {
        return match std::env::var_os("PAPERZ_DATA_DIR") {
            Some(dir) if !dir.is_empty() => Ok(dir.into()),
            _ => bail!("no library directory given\n{USAGE}"),
        };
    };
    match (arg.as_str(), args.next(), args.next()) {
        ("--data-dir", Some(dir), None) if !dir.is_empty() => Ok(dir.into()),
        _ => bail!(USAGE),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // stdout is reserved for the MCP protocol, so logs go to stderr.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    // Absolute, because tools return paths to the client.
    let dir = std::path::absolute(data_dir(std::env::args().skip(1))?)?;
    let library = Library::open(&dir)
        .await
        .with_context(|| format!("cannot open the library at {}", dir.display()))?;
    let server = PaperzServer::new(library, ArxivClient::new()?);
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
