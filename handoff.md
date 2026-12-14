# Handoff — PaperZ (2026-12-14, session 12)

## 1. Goal

Build PaperZ, a local-first desktop app for reading scientific papers and translating them from English to Vietnamese. It is built with Tauri and Rust, and PDF parsing runs in a Python sidecar.
- The design is in `architecture.md`.
- The rules for agents are in `agents.md`.
- The tool prerequisites are in `requirements.md`.

The work follows the roadmap in `architecture.md` §13. Phase 0 (foundation) is done. Phase 1 (Core + MCP) and the backend of phase 2 (PDF basic) are built; only the trials with real connections are open.

**Standing instructions from the user:**
- Real LLM providers are allowed since session 10. Tests still never call one.
- Finish the backend first, then build the UI (user's decision, 2026-12-14).
- **Build everything first, then try real connections** (user's decision, 2026-12-14): the real-model translation and the Claude Desktop trial wait until the build is finished. Do not ask for a key or a model before that.
- **Ask before each commit and push.** No `Co-Authored-By: Claude` line in commits. The first commit, `0e50dda`, is on `origin/main`.
- Ask before adding new or large dependencies.

## 2. Where I left off

Session 12 built the PDF sidecar (`sidecars/pdf-parser`) and its Rust client with `import_pdf` (`crates/pipeline/src/pdf.rs`), see §4. Session 11 fixed two importer limitations and added the Reviewer (careful mode) and the Terminology agent, see §4. Session 10 connected the real LLMs: Claude, OpenAI, Gemini and Ollama, per translation mode, plus `translate_section` over MCP. Design and plan are in `docs/superpowers/`.
- **Last full run, all green:** 302 Rust tests pass, plus 1 ignored test that starts the real sidecar (also passes); 41 Python tests pass, ruff and pyright are clean; fmt, clippy (`-D warnings`) and `gen-schema --check` are clean.
- **Not tested yet: any real LLM.** Everything ran against a fake local server. Only the Windows keychain was tried for real, with a fake key.
- **Committed and pushed** to `main`: session 10 and the importer fixes (`f991312`, `5fa94e1`). The Reviewer is committed too (`7d0be04`). So is the Terminology agent (`68ea3a1`). The PDF work of session 12 is `627b3ad`. The import of arXiv papers that have only a PDF follows it as `feat: import arXiv papers that only have a PDF`.
- **CI is green** on Ubuntu and Windows up to `627b3ad`, including the Python sidecar. The real keychain on Linux is still untested.
- **Phase 1 remaining, postponed by the user until everything is built:** one section translated with a real model, and the trial with Claude Desktop (§6, "After the build").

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
| `crates/llm/{src,prompts,tests}` | `LlmProvider`, `MockProvider`, prompt loader, `translate.md`, `review.md`, `terminology.md` (version 1) |
| `crates/llm/src/{gateway,model,keys,prices,testing}.rs` | `GenaiProvider`, `ModelRef`, keychain, price table (checked 2026-12-14), fake HTTP server for tests |
| `crates/core/src/settings.rs`, `crates/pipeline/src/config.rs` | `settings` rows; which model translates in which mode, `pipeline_for` |
| `crates/mcp-server/src/cli.rs` | `set-key`, `set-model`, `set-ollama-url`, `show-config`, `delete-key` |
| `crates/agents/src/terminology.rs`, `crates/pipeline/src/terminology.rs`, and `tests/terminology.rs` of both | Glossary suggestions for one part; for a whole paper |
| `crates/agents/src/reviewer.rs`, `tests/reviewer.rs`, `crates/pipeline/tests/careful.rs` | Reviewer: issues plus corrected translation; careful mode |
| `crates/agents/src/translator.rs`, `tests/translator.rs` | Translator: JSON output, placeholder check, retry, `needs_review` |
| `crates/pipeline/src/lib.rs`, `tests/pipeline.rs` | `Pipeline::import_document`, `translate_section`, `translate_section_with_progress` (`TranslateEvent`) |
| `sidecars/pdf-parser/` | Python PDF parser, stdio MCP server; modules in `architecture.md` §6.7. `tests/test_rules.py` has the rules learned from real papers |
| `crates/pipeline/src/{pdf,arxiv}.rs`, `tests/pdf.rs`, `examples/import_pdf.rs` | `Sidecar` (MCP client) and `import_pdf`; tests with a fake sidecar; manual check on real PDFs |
| `crates/mcp-server/src/{main,server,tests}.rs`, `tests/stdio.rs` | MCP server over `rmcp`: tools, tests through an in-memory client, smoke test of the real binary |
| `crates/core/src/search.rs` | Library search (plain scan) |
| `tests/fixtures/` | Synthetic CC0 LaTeX paper and arXiv feeds; real CC-BY paper `latex/arxiv-2406.02449/`; licenses in `SOURCES.md` |
| `schema/document.schema.json` | Generated. Never edit by hand |
| `.github/workflows/ci.yml` | fmt, clippy, test and schema check on Ubuntu and Windows |

## 4. What changed (session 12)

- **PDF sidecar, `basic` mode.** New Python dependencies: `mcp`, `pypdfium2`, `pydantic`, `pillow` (PNG writing), `anyio` (already part of `mcp`); dev: `pytest`, `ruff`, `pyright`, `jsonschema`. All permissive. **`pdfplumber` was dropped**: PDFium alone was faster and read the text better.
- **Rust:** `rmcp` features `client` and `transport-child-process` in `paperz-pipeline` (pulls in `process-wrap`, Apache-2.0 OR MIT). No schema, prompt or migration change.
- Decisions: display equations are kept as pictures; the sidecar reads the user's file, and the library keeps its own copy; the sidecar's version is part of the parse cache key, so **bump `PARSER_VERSION` in `src/pdf_parser/__init__.py` when its output changes**; `import_pdf` is not an MCP tool, because an external agent could then read any local PDF.
- Checked on 7 real arXiv PDFs (1.3–4.2 s each): titles, authors, sections, references, math spans and most pictures are right. Seen and left: text beside a wrapped figure ends up in its picture or caption, some figures are cut at the top (rotated labels), tables with cells over several lines get extra rows, tables without rules have no rows, a footnote lands after the last paragraph of its column.
- **arXiv papers with only a PDF** go to the sidecar: `paperz_pipeline::arxiv::import_arxiv` (used by the MCP tool) over `core::arxiv::{download, import_latex}`. Title and authors come from arXiv. `mcp-server` has a new option `--pdf-parser <program>`; its `import_arxiv` answer has a new field `from_pdf`. Tried through the real server on `1801.00631` (PDF only, 7.7 s with download) and `1706.03762` (LaTeX).
- The fixture `tests/fixtures/pdf/synthetic-two-column/main.pdf` was built with MiKTeX pdfLaTeX and `SOURCE_DATE_EPOCH=1765670400`.

### Session 11


- **Terminology agent:** `crates/agents/src/terminology.rs`, prompt `terminology.md` (version 1), `paperz_pipeline::terminology::propose_terms`, `config::terminology_for` (draft model). Terms are stored as `pending`; a term in the glossary with any status, also rejected, is not proposed again. Terms must occur in the text exactly as written, because the Translator matches them that way, so singular and plural are separate terms. Not an MCP tool: only the future UI calls it, and the user can approve terms only there.
- **Reviewer, careful mode:** `crates/agents/src/reviewer.rs`, prompt `review.md` (version 1), `Pipeline::with_reviewer`; `config::pipeline_for` adds it in careful mode with the same model. Decisions: review and correction are one LLM call; a correction that fails the placeholder check after 2 retries leaves the translation as `needs_review`, uncached; a provider error during the review stops the section and saves nothing for that block, but its usage is recorded.
- `BlockResult::Translated` has `issues`. The cache key and stored `prompt_version` name the Reviewer (`1+review1`), so earlier careful translations are not reused from the cache. No schema change, migration or new dependency.
- Not tried with a real model: how often the Reviewer reports matters of taste, and whether its corrections are better, is unknown.
- **Authors:** names separated by commas or "and" are split (`crates/core/src/latex/names.rs`), only if every piece looks like a full name; otherwise the line stays whole. Suffixes (`Jr.`, `PhD`) stay with the name; a list ending in a comma goes on in the next line; `\textsuperscript` marks are dropped.
- **Sub-figures without an image** (drawings) keep their caption as a figure block without an asset. Sub-figures inside a `minipage` each keep theirs.
- `latex::PARSER_VERSION` is now `"3"`. No schema, prompt or dependency change.
- Checked by parsing the 6 scratch papers with the old and the new importer: identical output. The CC-BY fixture snapshot changed only in its authors, now two.

### Session 10

- New dependencies `genai` 0.7.7 and `keyring` 4.2.0 (both MIT OR Apache-2.0, approved by the user). `keyring` needs Rust 1.88, now set on `llm`, `agents` and `pipeline`.
- **`GenaiProvider`** (`crates/llm/src/gateway.rs`): one type for all four providers. At most 3 retries on 429/5xx/529, honouring `retry-after`; none on a used-up OpenAI quota. No fallback to another provider, by design: paper text goes only where the user chose.
- **`translate_section` MCP tool** (the ninth and last planned tool): `mode`, `retranslate`; never replaces a human translation. Setup is by commands of the `mcp-server` binary, not MCP tools, so an external agent cannot change the provider or keys.
- No default model: an unset mode or missing key is an error that names the command to run.
- The cache key and `translations.model` now use `<provider>::<model>`. No schema, prompt or migration change.
- `cost_usd` is filled in from `prices.rs`. Gemini 3.6/3.8 Flash use the price from 2027-01-01, so they read twice too high until then.
- Import and translation share one lock in `mcp-server`.

### Session 9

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

- Nothing is failing now.
- Traps from session 10, all handled in the code; do not undo them:
  - `genai` errors and trace logs contain request and response bodies (paper text). `gateway.rs` rewords every error, and `mcp-server` silences `genai`, `reqwest`, `hyper`, `hyper_util` and `h2` whatever `RUST_LOG` says. The Tauri app needs the same log filter.
  - `reqwest` follows redirects by default, which could send the `x-api-key` / `x-goog-api-key` headers and the paper to another host. Redirects are off.
  - `genai` guesses the provider from the model name and sends unknown names to Ollama. The guess is used only to choose between two protocols of the same provider.
  - Gemini answers 400, not 401, for a bad key.
  - Keychain calls block and must not run inside an async task on Linux: use `spawn_blocking`.
  - `ollama-rs` was dropped from the design: `genai` covers Ollama.
- Traps from session 9:
  - Raising the workspace `rust-version` to 1.88 turned on new clippy lints in old code, so `core` and `xtask` stay at 1.85; the other crates have 1.88.
  - Translations were tied to positional block IDs, so a re-import could put them on another text. Fixed with `carry_over.rs`.
  - On Windows, use `python -X utf8` when a script prints Vietnamese or `⟦⟧`.
- arXiv `2506.01266` was rejected as a fixture (offensive example text); `2406.00682` has no tar source.
- **Open limitations:**
  - **Ollama context size:** `genai` 0.7.7 cannot send `num_ctx`, so Ollama may cut a long prompt without an error. Set `OLLAMA_CONTEXT_LENGTH` or use a Modelfile.
  - Review issues are returned to the caller but not stored, so the UI cannot show later why a block is `needs_review` (that needs a migration).
  - `set-key` shows the key in the terminal as it is pasted.
  - Costs are estimates: no caching discounts, and unlisted models have no cost. Prices in `prices.rs` must be updated by hand.
  - **Re-import while a section is being translated:** the running translation still saves under the old block IDs, so it can land on another text. `mcp-server` prevents this with a lock; the app must too, and nothing guards two processes.
  - A text that changed only slightly counts as changed: its translation, even a human one, is set aside rather than kept on the block.
  - `document.json` is replaced just before the DB commit; a crash exactly in between leaves the two out of step.
  - Author lists that mix names with affiliations or one-word names stay one entry. An affiliation that looks like a name (`Ada Example, New York`) becomes an author. arXiv metadata has them right, but is only used when LaTeX has no authors.
  - apacite dates with a month read `202310`; some apacite commands are still unknown.
  - Cross-references export as `[label]` (no numbering); bold/italic still dropped; delimited `\def` unsupported.
  - `core::arxiv`: sync file I/O inside async fns; `00README.json` ignored (it names the main file); a new source version gets a new `doc_id`.
- The licenses of the 6 scratch papers were **not checked**, so do not commit their sources. They are in `C:/Users/minht/AppData/Local/Temp/claude/s/919541272976/scratchpad/arxiv-data`.

## 6. The next step

1. Backend leftover: bundle the sidecar with PyInstaller when the app is packaged; `mcp-server` should then find it without `--pdf-parser`. The prompts of the Reviewer and Terminology will need tuning after the first real runs.
2. UI (phase 3): also show the set-aside translations.

**After the build: try the real connections, with the user**

1. The user runs these in their own terminal; a key must never be pasted into the chat:
   ```
   cargo run -p mcp-server -- set-key anthropic     # skip for Ollama
   cargo run -p mcp-server -- set-model draft <provider>::<model> --data-dir <dir>
   cargo run -p mcp-server -- show-config --data-dir <dir>
   ```
   For Ollama: start it and set `OLLAMA_CONTEXT_LENGTH` high enough, or long prompts are cut without an error.
2. Import a short paper and translate one section. Look at the translation quality, the `needs_review` rate and the cost in `llm_usage`. A paid model bills the user's account.
3. The trial with Claude Desktop. That ends phase 1.

**Design notes:**
- `LlmProvider` cannot be used as a `dyn` trait object; `GenaiProvider` covers every real provider with one type.
- The cache key leaves out the previous paragraph and the abstract, as specified.
- `save_document` deletes block rows that disappear on re-import, after their translations were moved or set aside.

**Before reporting done:** run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo run -p xtask -- gen-schema --check`; in `sidecars/pdf-parser`: `uv run ruff check .`, `uv run ruff format .`, `uv run pyright` and `uv run pytest`.
