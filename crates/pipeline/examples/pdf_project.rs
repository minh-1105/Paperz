//! Manual check of `pdf_project` with the real sidecar and TeX: imports a PDF, gives every
//! unit a stand-in translation (its own text, placeholders kept), then makes the overlay project and compiles it.
//!
//! `cargo run -p paperz-pipeline --example pdf_project -- <data-dir> <file.pdf> [--keep]`
//!
//! Needs `uv`. Writes translations into that library: use a scratch one. With `--keep`,
//! writes none and uses the translations already stored, e.g. ones an agent saved with
//! `save_translations`.

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use paperz_core::labels::LabelMode;
use paperz_core::library::{self, Library, MachineTranslation};
use paperz_core::projects::Projects;
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_pipeline::pdf::{Sidecar, SidecarError, import_pdf};
use paperz_pipeline::pdf_project::project_from_pdf;
use paperz_pipeline::tex::discover::discover;

async fn sidecar() -> Result<Sidecar, SidecarError> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecars/pdf-parser");
    // PAPERZ_PDF_PARSER names another parser, such as one with the `full` extra (OCR):
    // `uv run` would sync the basic one.
    if let Some(program) = std::env::var_os("PAPERZ_PDF_PARSER") {
        return Sidecar::spawn(tokio::process::Command::new(program)).await;
    }
    let mut command = tokio::process::Command::new("uv");
    command
        .args(["run", "--project"])
        .arg(project)
        .arg("pdf-parser");
    Sidecar::spawn(command).await
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let usage = "usage: pdf_project <data-dir> <file.pdf> [--keep] [--labels=place|key_only|keep] [--words=<file.json>]";
    let (flags, mut args): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let keep = flags.iter().any(|f| f == "--keep");
    let labels = match flags.iter().find_map(|f| f.strip_prefix("--labels=")) {
        None | Some("place") => LabelMode::Place,
        Some("key_only") => LabelMode::KeyOnly,
        Some("keep") => LabelMode::Keep,
        Some(_) => return Err(usage.into()),
    };
    // Real translations of some units, by source text; the others keep their own text.
    let words: BTreeMap<String, String> =
        match flags.iter().find_map(|f| f.strip_prefix("--words=")) {
            Some(file) => serde_json::from_slice(&std::fs::read(file)?)?,
            None => BTreeMap::new(),
        };
    if args.len() != 2 {
        return Err(usage.into());
    }
    let pdf = PathBuf::from(args.pop().ok_or(usage)?);
    let data = PathBuf::from(args.pop().ok_or(usage)?);
    let library = Library::open(&data).await?;
    let parser = sidecar().await?;
    let doc = import_pdf(&library, &parser, &pdf, |_| {}).await?.document;
    parser.close().await;
    let doc_id = doc.doc_id.clone();
    let sections = if keep { &[][..] } else { &doc.sections[..] };
    for section in sections {
        let units = section
            .translatable_heading()
            .map(|h| (section.heading_id(), h.to_owned()))
            .into_iter()
            .chain(section.blocks.iter().filter_map(|b| {
                b.translatable_text()
                    .map(|t| (b.id().to_owned(), t.to_owned()))
            }))
            .chain(
                section
                    .blocks
                    .iter()
                    .flat_map(|b| b.labels())
                    .map(|l| (l.id.clone(), l.text.clone())),
            );
        for (id, text) in units {
            library::save_machine_translation(
                library.store(),
                &MachineTranslation {
                    doc_id: &doc_id,
                    block_id: &id,
                    text: words.get(&text).unwrap_or(&text),
                    model: "test",
                    prompt_version: "test",
                    mode: TranslationMode::Draft,
                    status: TranslationStatus::Ok,
                },
                true,
            )
            .await?;
        }
    }
    let tex = discover().await.ok_or("no TeX found")?;
    let projects = Projects::new(library.paths().projects());
    let started = std::time::Instant::now();
    let out = project_from_pdf(
        &library,
        &projects,
        Some(&tex),
        sidecar,
        &doc_id,
        "",
        labels,
        Duration::from_secs(600),
    )
    .await?;
    println!(
        "project {} in {:?}: compile {:?}, translated {}, kept {}, culprits {:?}",
        out.project.id,
        started.elapsed(),
        out.compile,
        out.translated,
        out.kept,
        out.culprits,
    );
    println!("folder: {}", projects.dir(&out.project.id).display());
    Ok(())
}
