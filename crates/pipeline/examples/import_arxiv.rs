//! Manual check of the arXiv import with the real PDF parser: imports papers as the app
//! does and lists the words read from their figures.
//!
//! `cargo run -p paperz-pipeline --example import_arxiv -- <data-dir> <arxiv-id>...`
//!
//! Uses the network. Set `PAPERZ_PDF_PARSER` to a parser with the `full` extra to read
//! pictures too.

#![allow(clippy::print_stdout)]

use std::path::Path;

use paperz_core::arxiv::ArxivClient;
use paperz_core::library::Library;
use paperz_pipeline::arxiv::{ImportedPaper, import_arxiv};
use paperz_pipeline::pdf::{Sidecar, SidecarError};

async fn sidecar() -> Result<Sidecar, SidecarError> {
    if let Some(program) = std::env::var_os("PAPERZ_PDF_PARSER") {
        return Sidecar::spawn(tokio::process::Command::new(program)).await;
    }
    let mut command = tokio::process::Command::new("uv");
    command
        .args(["run", "--project"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecars/pdf-parser"))
        .arg("pdf-parser");
    Sidecar::spawn(command).await
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let data = args
        .next()
        .ok_or("usage: import_arxiv <data-dir> <arxiv-id>...")?;
    let library = Library::open(&data).await?;
    let client = ArxivClient::new()?;
    for id in args {
        let started = std::time::Instant::now();
        let doc = match import_arxiv(&library, &client, &id, sidecar, |_| {}).await {
            Ok(ImportedPaper::Latex(import)) => import.document,
            Ok(ImportedPaper::Pdf { import, .. }) => import.document,
            Err(e) => {
                println!("=== {id}: {e}");
                continue;
            }
        };
        println!(
            "=== {id}: {} ({}) in {:?}",
            doc.title,
            doc.doc_id,
            started.elapsed()
        );
        for block in doc.sections.iter().flat_map(|s| &s.blocks) {
            for label in block.labels() {
                println!("{}\t{:?}\t{}", label.id, label.kind, label.text);
            }
        }
    }
    Ok(())
}
