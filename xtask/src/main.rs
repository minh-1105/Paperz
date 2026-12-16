//! Repo maintenance tasks.
//!
//! - `cargo run -p xtask -- gen-schema`          write the JSON Schemas in `schema/`
//! - `cargo run -p xtask -- gen-schema --check`  fail if one is out of date (for CI)
//!
//! `schema/document.schema.json` is the Document contract shared with the PDF sidecar.
//! `schema/api.schema.json` holds the types the desktop app returns to its UI; `ui` generates
//! its TypeScript types from it (`pnpm gen-types`).

use std::path::PathBuf;

use anyhow::{Context, bail};
use paperz_core::edits::{HumanSave, SetAside};
use paperz_core::glossary::storage::{StoredTerm, TermInput};
use paperz_core::library::{PaperOverview, PaperSummary, SectionView};
use paperz_core::projects::{FileEntry, ProjectMeta};
use paperz_core::search::SearchResults;
use paperz_core::translation::TranslationMode;
use paperz_pipeline::config::LlmSettings;
use paperz_pipeline::pdf::PageProgress;
use paperz_pipeline::pdf_project::FromPdf;
use paperz_pipeline::projects::{FromPaper, ProjectCompile};
use paperz_pipeline::source_project::FromSource;
use paperz_pipeline::summary::ImportSummary;
use paperz_pipeline::terminology::TermsReport;
use paperz_pipeline::tex::config::TexSettings;
use paperz_pipeline::tex::synctex::{PdfSpot, SourceSpot};
use paperz_pipeline::{BlockReport, TranslateEvent};
use schemars::JsonSchema;

/// Every type the app sends to its UI. Only its `$defs` are used by the UI; the struct
/// itself is a way to put them in one schema.
#[allow(dead_code)]
#[derive(JsonSchema)]
struct Api {
    paper_summary: PaperSummary,
    paper_overview: PaperOverview,
    section_view: SectionView,
    import_summary: ImportSummary,
    page_progress: PageProgress,
    translation_mode: TranslationMode,
    translate_event: TranslateEvent,
    block_report: BlockReport,
    llm_settings: LlmSettings,
    human_save: HumanSave,
    set_aside: SetAside,
    stored_term: StoredTerm,
    term_input: TermInput,
    terms_report: TermsReport,
    search_results: SearchResults,
    tex_settings: TexSettings,
    project_meta: ProjectMeta,
    file_entry: FileEntry,
    project_compile: ProjectCompile,
    from_paper: FromPaper,
    from_source: FromSource,
    from_pdf: FromPdf,
    pdf_spot: PdfSpot,
    source_spot: SourceSpot,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["gen-schema"] => gen_schema(false),
        ["gen-schema", "--check"] => gen_schema(true),
        _ => bail!("usage: cargo run -p xtask -- gen-schema [--check]"),
    }
}

fn gen_schema(check: bool) -> anyhow::Result<()> {
    let schemas = [
        (
            "document.schema.json",
            paperz_core::schema::document_json_schema(),
        ),
        (
            "api.schema.json",
            serde_json::Value::from(schemars::schema_for!(Api)),
        ),
    ];
    let mut stale = Vec::new();
    for (name, schema) in schemas {
        let path = repo_root().join("schema").join(name);
        let mut expected = serde_json::to_string_pretty(&schema)?;
        expected.push('\n');
        if check {
            let actual = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?
                .replace("\r\n", "\n");
            if actual == expected {
                eprintln!("{} is up to date", path.display());
            } else {
                stale.push(path.display().to_string());
            }
        } else {
            std::fs::write(&path, expected)
                .with_context(|| format!("writing {}", path.display()))?;
            eprintln!("wrote {}", path.display());
        }
    }
    if !stale.is_empty() {
        bail!(
            "out of date: {}; run `cargo run -p xtask -- gen-schema`",
            stale.join(", ")
        );
    }
    Ok(())
}

fn repo_root() -> PathBuf {
    // xtask lives at <root>/xtask.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
