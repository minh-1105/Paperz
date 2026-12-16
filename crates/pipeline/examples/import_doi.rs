//! Manual check: import papers by DOI or PMCID from the real services and print a summary.
//!
//! Uses the network (OpenAlex, PubMed Central, Europe PMC, arXiv). Not part of the test
//! suite. A paper that is on arXiv as a PDF only is reported as an error, as no PDF reader
//! is started.
//!
//! ```text
//! cargo run -p paperz-pipeline --example import_doi -- <data-dir> <doi-or-pmcid>...
//! ```
#![allow(clippy::print_stdout)]

use paperz_core::academic::AcademicClient;
use paperz_core::arxiv::ArxivClient;
use paperz_core::library::Library;
use paperz_pipeline::doi::import_doi;
use paperz_pipeline::pdf::{Sidecar, SidecarError};
use paperz_pipeline::summary::ImportSummary;

async fn no_sidecar() -> Result<Sidecar, SidecarError> {
    Err(SidecarError::NotSetUp)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let data_dir = args
        .next()
        .ok_or("usage: import_doi <data-dir> <doi-or-pmcid>...")?;
    let library = Library::open(&data_dir).await?;
    let arxiv = ArxivClient::new()?;
    let academic = AcademicClient::new()?;
    for id in args {
        println!("=== {id}");
        let started = std::time::Instant::now();
        match import_doi(&library, &arxiv, &academic, &id, no_sidecar, |_| {}).await {
            Ok(paper) => {
                let summary = ImportSummary::of_doi(&paper);
                println!("title:    {}", summary.title);
                println!("doc_id:   {}", summary.doc_id);
                println!("sections: {}", summary.sections);
                for warning in &summary.warnings {
                    println!("warning:  {warning}");
                }
            }
            Err(e) => println!("ERROR: {e}"),
        }
        println!("time:     {:.1}s", started.elapsed().as_secs_f64());
    }
    Ok(())
}
