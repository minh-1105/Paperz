//! Manual check: import PDFs with the sidecar from this repo and print a summary.
//!
//! Needs `uv`. Not part of the test suite.
//!
//! ```text
//! cargo run -p paperz-pipeline --example import_pdf -- <data-dir> <file.pdf>...
//! ```
#![allow(clippy::print_stdout)]

use std::path::Path;

use paperz_core::library::Library;
use paperz_pipeline::pdf::{Sidecar, import_pdf};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let data_dir = args
        .next()
        .ok_or("usage: import_pdf <data-dir> <file.pdf>...")?;
    let library = Library::open(&data_dir).await?;
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecars/pdf-parser");
    let mut command = tokio::process::Command::new("uv");
    command
        .args(["run", "--project"])
        .arg(project)
        .arg("pdf-parser");
    let sidecar = Sidecar::spawn(command).await?;
    for path in args {
        println!("=== {path}");
        match import_pdf(&library, &sidecar, Path::new(&path), |_| {}).await {
            Ok(import) => {
                let doc = &import.document;
                println!("title:    {}", doc.title);
                println!("authors:  {}", doc.authors.join("; "));
                println!("doc_id:   {}", doc.doc_id);
                println!("cached:   {}", import.from_parse_cache);
                for section in &doc.sections {
                    let indent = "  ".repeat(usize::from(section.level));
                    println!("{indent}{} ({})", section.heading, section.blocks.len());
                }
                for warning in &import.warnings {
                    println!("warning:  {}", warning.message);
                }
            }
            Err(e) => println!("ERROR: {e}"),
        }
    }
    sidecar.close().await;
    Ok(())
}
