//! Manual check: import real papers from arXiv and print what the importer produced.
//!
//! Uses the network. Not part of the test suite.
//!
//! ```text
//! cargo run -p paperz-core --example import_arxiv -- <data-dir> <arxiv-id>...
//! ```
#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;

use paperz_core::arxiv::{self, ArxivClient};
use paperz_core::library::Library;
use paperz_core::schema::Block;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let data_dir = args
        .next()
        .ok_or("usage: import_arxiv <data-dir> <arxiv-id>...")?;
    let library = Library::open(&data_dir).await?;
    let client = ArxivClient::new()?;

    for input in args {
        println!("=== {input}");
        let result = match arxiv::import(&library, &client, &input).await {
            Ok(r) => r,
            Err(e) => {
                println!("ERROR: {e}");
                continue;
            }
        };
        let doc = &result.document;
        println!("title:    {}", doc.title);
        println!("authors:  {}", doc.authors.join("; "));
        println!("main:     {}  doc_id: {}", result.main_file, doc.doc_id);
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        let mut leftovers = Vec::new();
        for section in &doc.sections {
            for block in &section.blocks {
                let kind = match block {
                    Block::Paragraph { .. } => "paragraph",
                    Block::Equation { .. } => "equation",
                    Block::Figure { .. } => "figure",
                    Block::Table { .. } => "table",
                    Block::Code { .. } => "code",
                };
                *kinds.entry(kind).or_default() += 1;
                if let Some(text) = block.translatable_text() {
                    if text.contains('\\') || text.contains('{') || text.contains('$') {
                        leftovers.push((block.id().to_owned(), text.to_owned()));
                    }
                }
            }
        }
        println!(
            "sections: {}  blocks: {kinds:?}  placeholders: {}  references: {}",
            doc.sections.len(),
            doc.placeholders.len(),
            doc.references.len()
        );
        let headings: Vec<String> = doc
            .sections
            .iter()
            .map(|s| {
                format!(
                    "{}{}",
                    "  ".repeat(usize::from(s.level.saturating_sub(1))),
                    s.heading
                )
            })
            .collect();
        println!("toc:\n  {}", headings.join("\n  "));
        println!("warnings ({}):", result.warnings.len());
        for w in &result.warnings {
            println!("  - {w}");
        }
        println!("translatable text with leftover LaTeX: {}", leftovers.len());
        for (id, text) in leftovers.iter().take(8) {
            let short: String = text.chars().take(160).collect();
            println!("  {id}: {short}");
        }
    }
    Ok(())
}
