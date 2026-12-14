# Handoff — PaperZ (2026-12-14, end of session 9)

## 1. Goal

Build PaperZ, a local-first desktop app for reading scientific papers and translating them from English to Vietnamese. It is built with Tauri and Rust, and PDF parsing runs in a Python sidecar.
- The design is in `architecture.md`.
- The rules for agents are in `agents.md`.
- The tool prerequisites are in `requirements.md`.

The work follows the roadmap in `architecture.md` §13. Phase 0 (foundation) is done. Phase 1 (Core + MCP) is in progress.

**Standing instructions from the user:**
- **No real LLM provider yet.** Use only `MockProvider` until the user asks for a provider.
- `mcp-server` is no longer deferred (2026-12-14).
- **Do not commit or push without asking.** The repo is on `main` and the remote `origin` points to GitHub, but there are **no commits yet**.
- Ask before adding new or large dependencies.

## 2. Where I left off

Everything the user asked for in session 9 is finished; no work is half done.
- Done, in order: progress events, importer drawings/figure files, a real CC-BY fixture, `mcp-server` (8 of 9 tools), the decision on PDF figures (D10: pdf.js in the UI), and the re-import fix (translations follow their text).
- **Last full run, all green:** 233 tests pass; fmt, clippy (`-D warnings`) and `gen-schema --check` are clean.
- **Waiting on the user:** I asked whether to make the first commit (local, no push). No answer yet.
- **Phase 1 remaining:** `translate_section` over MCP, which needs a real LLM provider, and the trial with Claude Desktop.

## 3. Files

| Path | Purpose |
|---|---|
| `architecture.md`, `agents.md`, `requirements.md` | Docs in English: design, agent rules, dev prerequisites |
| `Cargo.toml` | Workspace dependencies and lints (`unwrap_used`, `expect_used` and `print_stdout` are warn; clippy runs with `-D warnings`) |
| `crates/core/src/schema.rs` | Document schema and the source of truth. `SCHEMA_VERSION = 1` |
| `crates/core/src/store.rs`, `migrations/0001_init.sql` | SQLite store (WAL) and its tables |
| `crates/core/src/placeholder.rs` | `⟦…⟧` allocate, check and restore |
| `crates/core/src/latex/{mod,inline,scan,files,macros}.rs` | LaTeX importer. `macros.rs` expands macros in the source before parsing |
| `crates/core/src/glossary.rs`, `glossary/storage.rs` | `relevant()` and `snapshot_hash`; term CRUD, where agents can only propose terms |
| `crates/core/src/cache.rs` | Translation cache key and get/put; parse cache (`ParseKey`, `get_parse`/`put_parse`) |
| `crates/core/src/export.rs` | Markdown export: original / translated / bilingual |
| `crates/core/migrations/0002_heading_blocks.sql` | Rebuilds `blocks` to allow type `heading`; adds `parse_cache.warnings_json`. Runs with `-- no-transaction` |
| `crates/core/src/carry_over.rs`, `migrations/0003_outdated_translations.sql`, `tests/reimport.rs` | Keeps translations with their text on re-import |
| `crates/core/src/assets.rs` | `collect`: copies the Document's figure files from `source/` to `assets/` |
| `crates/core/src/library.rs`, `paths.rs` | `Library` (`document.json` on disk plus DB rows, read views, human-edit guard); data-dir layout |
| `crates/core/src/arxiv/{mod,id,atom,client,extract}.rs` | arXiv import: IDs, Atom metadata, rate-limited client, safe unpack, main-file detection |
| `crates/core/examples/import_arxiv.rs` | Manual check that uses the network: `cargo run -p paperz-core --example import_arxiv -- <data-dir> <ids...>` |
| `crates/core/tests/*.rs`, `tests/snapshots/` | Tests for schema, store (incl. migration 0002), placeholder, latex, glossary, library, arxiv (incl. parse cache) and export; insta snapshot |
| `crates/llm/{src,prompts,tests}` | `LlmProvider`, `MockProvider`, prompt loader, `translate.md` (version 1) |
| `crates/agents/src/translator.rs`, `tests/translator.rs` | Translator: JSON output, placeholder check, retry, `needs_review` |
| `crates/pipeline/src/lib.rs`, `tests/pipeline.rs` | `Pipeline::import_document`, `translate_section`, `translate_section_with_progress` (`TranslateEvent`) |
| `crates/mcp-server/src/{main,server,tests}.rs`, `tests/stdio.rs` | MCP server over `rmcp`: tools, tests through an in-memory client, smoke test of the real binary |
| `crates/core/src/search.rs` | Library search (plain scan) |
| `tests/fixtures/` | Synthetic CC0 LaTeX paper and arXiv feeds; real CC-BY paper `latex/arxiv-2406.02449/`; licenses in `SOURCES.md` |
| `schema/document.schema.json` | Generated. Never edit by hand |
| `.github/workflows/ci.yml` | fmt, clippy, test and schema check on Ubuntu and Windows |

## 4. What changed (session 9)

- **Progress events:** `Pipeline::translate_section_with_progress(…, on_event)`; `translate_section` calls it with a no-op. `BlockFinished` comes after the save. The future is `Send` (tested).
- **Drawings:** `\pgfplotsset`, `\tikzset`, `\usetikzlibrary`, `\usepgfplotslibrary`, `\graphicspath` leave no text; `tikzpicture` and similar environments are counted in `LatexWarning::DrawingsSkipped`, no longer read as text.
- **Figure files:** the importer resolves paths (`SourceFiles::exists`, extension, `\graphicspath`); `LatexWarning::MissingGraphic` otherwise. `assets::collect` copies them on every import. Decision: `asset` is the path relative to `assets/` (subdirectories kept, so no name clashes); no schema change. Use `asset_prefix = "assets/"` for export.
- **Importer bugs found with real papers:** `\citeA`, `\citeNP`, `\cite<…>{…}`, `\newcite` leaked citation keys into translatable text; `\num[…]` options and `\fontfamily`/`\fontsize` arguments leaked; `\newblock {Title}` lost the title; apacite bibliographies were garbled.
- `latex::PARSER_VERSION` is now `"2"`. No schema or prompt change.
- **`mcp-server`:** new dependency `rmcp` 3.13 (Apache-2.0, no `chrono`); needs Rust 1.88, set on that crate only because raising it for the workspace turns on new clippy lints. Search is a scan instead of tantivy (no new dependency, ignores case in Vietnamese). Output types need `JsonSchema`, so several core types derive it. The `#[tool]` macro only finds the output schema if the return type is written out as `Result<Json<T>, String>`.
- **PDF figures:** `Library::asset` returns path and media type for the UI; Markdown export links PDFs instead of showing a broken image. The pdf.js part itself belongs to the UI (phase 3, no `ui/` yet).
- `SectionView.placeholders` now has only the section's own placeholders.
- **Re-import:** `Library::save_document` matches translations to the new Document by content, renumbers their placeholders, and sets aside those whose text is gone (`library::outdated_translations`; no UI or MCP tool shows them yet). It returns `CarryOver`, also in `ArxivImport` and the `import_arxiv` output. Checked by re-parsing the 6 scratch papers from parser 1 to 2 with a stand-in translation on all 970 units: 9 moved, 5 set aside, none on a wrong text.
- Checked by driving the real binary on a copy of the 6-paper library, including a live import of `1706.03762`.
- Checked by re-parsing the 6 scratch papers: every figure file found, no pgfplots text left. (Done before the citation/bibliography fixes, which were checked on the fixture only.)

### Earlier (sessions 5–8, summary)
- Session 8: section headings translated as unit `<section_id>.h` (migration 0002), one figure block per image, text before `\maketitle` kept in an untitled section, `parse_cache`, Markdown export.
- `core::arxiv` with approved deps `reqwest` 0.13 (rustls), `flate2`, `tar`, `quick-xml`; `sha2` 0.11. State them in the PR.
- Author-splitting fixes on 6 real papers; macro expansion (`latex/macros.rs`).

## 5. What failed and why

- Nothing is failing now. Dead ends and traps from session 9:
  - Raising the workspace `rust-version` to 1.88 (needed by `rmcp`) turned on new clippy lints in old code, so only `crates/mcp-server` has 1.88.
  - Translations were tied to positional block IDs, so a re-import could put them on another text. Fixed with `carry_over.rs`.
  - On Windows, use `python -X utf8` when a script prints Vietnamese or `⟦⟧`.
- arXiv `2506.01266` was rejected as a fixture (offensive example text); `2406.00682` has no tar source.
- **Open limitations:**
  - **Re-import while a section is being translated:** the running translation still saves under the old block IDs, so it can land on another text. The app should not allow both at once.
  - A text that changed only slightly counts as changed: its translation, even a human one, is set aside rather than kept on the block.
  - `document.json` is replaced just before the DB commit; a crash exactly in between leaves the two out of step.
  - A figure with only drawn sub-figures keeps just the first caption it finds.
  - Comma-separated authors (`A. Doe, B. Roe` in one group) stay one name; see the fixture snapshot. arXiv metadata has them right, but is only used when LaTeX has no authors.
  - apacite dates with a month read `202310`; some apacite commands are still unknown.
  - Cross-references export as `[label]` (no numbering); bold/italic still dropped; delimited `\def` unsupported.
  - `core::arxiv`: sync file I/O inside async fns; `00README.json` ignored (it names the main file); a new source version gets a new `doc_id`.
- The licenses of the 6 scratch papers were **not checked**, so do not commit their sources. They are in `C:/Users/minht/AppData/Local/Temp/claude/s/919541272976/scratchpad/arxiv-data`.

## 6. The next step

1. Get the user's answer on the first commit. They said "not yet" earlier on 2026-12-14; do not commit without a clear yes.
2. When the user asks: a real LLM provider, then `translate_section` in `mcp-server`, then the trial with Claude Desktop.
3. Small importer work: comma-separated authors, captions of drawn sub-figures.
4. Show set-aside translations in the UI (phase 3).

**Design notes:**
- `LlmProvider` cannot be used as a `dyn` trait object. To pick a provider at runtime, add an enum wrapper.
- The cache key leaves out the previous paragraph and the abstract, as specified.
- `save_document` deletes block rows that disappear on re-import, after their translations were moved or set aside.
- `cost_usd` is not filled in yet.

**Before reporting done:** run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run -p xtask -- gen-schema --check`.
