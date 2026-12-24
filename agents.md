# agents.md — Guide for coding agents

This file is for AI coding agents (Claude Code, Cursor, Codex…) and contributors working on the repo. For the overall architecture, see [`architecture.md`](./architecture.md). **Read `architecture.md` before making major changes.**

> Note: the project is at an early stage. The commands below are planned conventions. When you add or change a command, update this file as well.

---

## Project summary

A desktop app (Tauri + Rust) for reading, translating (English → Vietnamese) and editing scientific papers. PDF parsing is a Python sidecar that communicates over MCP stdio. The app also ships its own MCP server for external agents to use.

## Repo map

| Path | Contents | Language |
|---|---|---|
| `crates/core` | Schema, arXiv/LaTeX import, DOI/PMCID (JATS) import, placeholders, glossary, DB, cache | Rust |
| `crates/llm` | LLM gateway, prompt templates (`prompts/*.md`) | Rust |
| `crates/agents` | Translator, Reviewer, Terminology, orchestrator | Rust |
| `crates/pipeline` | Import → translate → save, over core + agents (`paperz-pipeline`); TeX compile and bundled fonts for LaTeX projects (`tex`) | Rust |
| `crates/mcp-server` | MCP server binary | Rust |
| `src-tauri` | App shell, Tauri commands, sidecar management | Rust |
| `ui` | User interface | TypeScript/React |
| `sidecars/pdf-parser` | PDF parsing, stdio MCP server | Python |
| `xtask` | Repo tasks (`gen-schema`) | Rust |
| `schema/` | **Auto-generated** JSON Schema, do not edit by hand | JSON |
| `tests/fixtures` | Sample papers | — |

---

Library crates are named with a `paperz-` prefix (`paperz-core`, `paperz-llm`, `paperz-agents`, `paperz-pipeline`) to avoid clashing with Rust's built-in `core` crate; directories stay `crates/core` etc. Binaries keep plain names (`mcp-server`, `xtask`).

## Common commands

Install the tools listed in [`requirements.md`](./requirements.md) first.

### Rust (run from the repo root)
```bash
cargo build --workspace
cargo test --workspace
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p xtask -- gen-schema      # regenerate schema/document.schema.json and schema/api.schema.json
cargo run -p xtask -- gen-schema --check  # fail if one is out of date (CI)
cargo run -p xtask -- build-sidecar       # PDF sidecar with OCR as a folder with its program (PyInstaller via uv) into src-tauri/binaries/pdf-parser/
cargo run -p xtask -- build-bundled       # the sidecar, mcp-server (release) and Tectonic (downloaded, hash-checked) into src-tauri/binaries/
cargo run -p mcp-server -- --data-dir <dir>  # run the MCP server over stdio
# add --pdf-parser sidecars/pdf-parser/.venv/Scripts/pdf-parser.exe (after `uv sync`; .venv/bin/pdf-parser on Linux) for PDF-only arXiv papers
cargo run -p mcp-server -- set-key <provider>  # store an API key (from stdin) in the OS keychain
cargo run -p mcp-server -- set-model <draft|careful> <provider>::<model> --data-dir <dir>
cargo run -p mcp-server -- set-model review <provider>::<model>|same --data-dir <dir>  # the model that reviews careful translations
cargo run -p mcp-server -- show-config --data-dir <dir>  # models in use, and which keys are set
PAPERZ_TEST_MODEL=<provider>::<model> cargo test -p paperz-llm --test gateway -- --ignored  # manual check of a real LLM
cargo test -p paperz-pipeline --test pdf -- --ignored  # import a PDF with the real Python sidecar (needs uv)
cargo test -p paperz-pipeline --test tex_compile -- --ignored  # compile with the real TeX (MiKTeX or TeX Live, XeLaTeX + BibTeX)
PAPERZ_PDF_PARSER=sidecars/pdf-parser/.venv/Scripts/pdf-parser.exe cargo test -p paperz-pipeline --test source_project -- --ignored  # in-place figures with the real parser and TeX; the picture test needs that parser synced with `--extra full`
# set PAPERZ_TECTONIC=<tectonic program> (and optionally TECTONIC_CACHE_DIR) to also check Tectonic; its first run downloads TeX packages
cargo run -p paperz-pipeline --example import_pdf -- <data-dir> <file.pdf>...  # manual check on real PDFs
cargo run -p paperz-core --example import_arxiv -- <data-dir> <arxiv-id>...  # manual check on real papers (uses the network)
cargo run -p paperz-pipeline --example import_doi -- <data-dir> <doi-or-pmcid>...  # manual check of DOI/PMCID import (uses the network)
cargo run -p paperz-pipeline --example import_arxiv -- <data-dir> <arxiv-id>...  # the same as the app does it, with figure labels; PAPERZ_PDF_PARSER as above (uses the network)
cargo run -p paperz-core --example in_place -- <source-dir> [main.tex] [out-dir]  # how many units of a real source the in-place writer matches
cargo run -p paperz-pipeline --example source_project -- <scratch-data-dir> <doc-id> [--keep]  # in-place project with stand-in translations, compiled with the real TeX (writes translations: scratch library only); --keep uses the stored ones instead, --words=<file.json> gives some units their translation, as an { English: Vietnamese } object, --labels=key_only|keep is the figure label setting
cargo run -p paperz-pipeline --example pdf_project -- <scratch-data-dir> <file.pdf> [--keep]  # PDF overlay project with stand-in translations, real sidecar (uv) and TeX (writes translations: scratch library only); --keep uses the stored ones instead, --words=<file.json> gives some units their translation, as an { English: Vietnamese } object, --labels=key_only|keep is the figure label setting
```

### App
```bash
cd ui && pnpm install
cargo tauri dev                        # run the app in dev mode (from the repo root)
PAPERZ_DATA_DIR=<dir> cargo tauri dev  # ...on another library, e.g. one shared with mcp-server
# PDF import in dev uses sidecars/pdf-parser/.venv (after `uv sync --extra full`, as the packaged app has it), or PAPERZ_PDF_PARSER=<program>
cargo tauri build --config src-tauri/tauri.bundle.json  # package the app with the PDF sidecar, mcp-server and Tectonic (runs build-bundled first)
PAPERZ_TECTONIC=<tectonic program> cargo tauri dev     # use Tectonic in dev when the machine has no MiKTeX/TeX Live
# plain `cargo tauri build` packages it without PDF import
# a release adds `--config src-tauri/tauri.release.json`, which signs the installers for the in-app updater; it needs
# TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD (the maintainer's key, never in the repo), then:
cargo run -p xtask -- release-files <notes.txt>  # SHA256SUMS.txt beside the bundles, and latest.json in the repo root
# latest.json goes to `main` only after the release's files are uploaded: installed apps read it there
# a GitHub release needs the NSIS installer, the .msi and a SHA256SUMS.txt of both (`<hash> <file name>` per line):
# install.ps1 (the README's one-line install) refuses a release without it
```

### UI
```bash
cd ui
pnpm lint
pnpm typecheck
pnpm test
pnpm gen-types                         # regenerate src/api/generated.ts from schema/api.schema.json
pnpm gen-types:check                   # fail if it is out of date (CI)
```

### Python sidecar
```bash
cd sidecars/pdf-parser
uv sync
uv sync --extra full                   # with OCR (RapidOCR, OpenCV): words in pictures; tests/test_ocr.py runs only then
uv run pytest
uv run ruff check . && uv run ruff format .
uv run pyright
uv run pdf-parser                      # run the stdio MCP server
```

**Before reporting a task as done**, run fmt, lint and tests for every part you changed. All of them must pass.

---

## Mandatory rules

### 1. The schema is the contract
- The source of truth is `crates/core/src/schema.rs`.
- When changing the schema: bump `SCHEMA_VERSION`, run `gen-schema`, update the pydantic models in the sidecar, add a migration if stored data is affected, and update section 4 of `architecture.md`.
- The `schema_roundtrip` (Rust) and `test_schema_conformance` (Python) tests must pass.
- Do not edit `schema/document.schema.json` by hand.

### 2. Translation invariants
- Never send `equation` or `code` blocks to the LLM.
- `⟦…⟧` placeholders must be preserved: correct count, correct IDs, unmodified. Every change in `core::placeholder` must have tests for these cases: placeholder dropped, duplicated, translated, or with altered brackets.
- Do not overwrite a translation with `origin = human` unless the user has confirmed.
- Agents only **propose** glossary changes (status `pending`); they never write them directly.
- When a change alters what the LaTeX importer produces, bump `latex::PARSER_VERSION`, otherwise `parse_cache` keeps serving the old output. The same goes for the PDF sidecar and `PARSER_VERSION` in `src/pdf_parser/__init__.py`.

### 3. LLMs and prompts
- Prompts live in `crates/llm/prompts/*.md` with a `version` front-matter field. **If you change a prompt's content, bump its `version`**, because the version is part of the cache key.
- Unit tests must not call a real LLM. Use `MockProvider` (implements the `LlmProvider` trait).
- Tests that call a real API must be marked `#[ignore]` and run manually only.
- Prompts must clearly separate instructions from paper content. Paper content is untrusted data.

### 4. Secrets and privacy
- Do not commit API keys, tokens or `.env` files.
- API keys are read and written only through the `keyring` crate. Do not log keys, and do not pass keys to the sidecar.
- Do not log full paper content at `info` level or above.

### 5. Dependencies
- **Do not add PyMuPDF/fitz** (AGPL). Use pypdfium2.
- Do not add PyTorch or ML models to the sidecar's `basic` dependency group. They may only live in the `full` extra (which the packaged app ships with: `build-sidecar`).
- Before adding a new dependency, check that its license is compatible (MIT, Apache-2.0, BSD, MPL-2.0 are fine). State the reason for the dependency in the PR description.
- Network calls are only allowed from `core::arxiv`, `llm`, academic API clients and the app updater (`src-tauri/src/update.rs`). No network calls anywhere else.

---

## Code conventions

### Rust
- Edition 2021+, async uses `tokio`.
- Library crates use `thiserror` for errors. Binaries and `src-tauri` use `anyhow`.
- No `unwrap()` or `expect()` in library code, unless a comment explains why it cannot fail.
- Log with `tracing`, not `println!`.
- Tauri commands are a thin layer: validate input, then call `paperz-pipeline`. No business logic in `src-tauri`.
- Dependency direction: `agents` → `core` + `llm`; `pipeline` → `core` + `llm` + `agents`. `core` and `llm` must never depend on `agents` or `pipeline`, and `core` has no LLM code.
- The DB uses `sqlx`. Migrations live in `crates/core/migrations/`; never edit a migration that has been merged.

### TypeScript (UI)
- Strict mode on. No `any` without a clear reason.
- Types for data coming from Rust are generated from the JSON Schema, not hand-written: add the type to `Api` in `xtask/src/main.rs`, run `gen-schema`, then `pnpm gen-types`.
- Three themes, black and white by default (`docs/superpowers/specs/2026-12-24-themes-design.md`). Colours come only from the tokens in `styles.css`, never literals in components. Show status by shape (outline, marks), never by colour alone.
- `src/components/ui/` holds affectUI items as published (MIT): theme them through the `--aui-*` tokens in `styles.css`, do not restyle or edit them.
- Every user-visible string goes through i18n (`vi`, `en`). Do not hard-code Vietnamese or English text in components.

### Python (sidecar)
- Python 3.11+, models use pydantic v2, full type hints, pyright must pass.
- Only JSON-RPC (MCP) may be printed to stdout. Logs must go to **stderr**, otherwise they break the stdio protocol.

### Language
- Code, identifiers, comments and commit messages are written in **English**.
- Documentation (`architecture.md`, `agents.md`, docs) is written in **English**.

---

## Subagents

Coding agents may start subagents whenever the work calls for it, without asking first: broad searches across the repo, independent tasks run in parallel, a second look at a diff. Give each one the context it needs (the rules in this file apply to its work too), and check what it returns before relying on it.

## Adding an MCP tool (checklist)

1. Write the logic in `crates/core`, or in `crates/pipeline` if it needs the LLM agents (not in `mcp-server`).
2. Declare the tool in `crates/mcp-server`: `snake_case` verb + noun name, a clear description, schemas for input/output.
3. If the tool writes data: say so in the description, and make sure it never deletes or overwrites the user's manual edits.
4. Write tests against a temporary DB.
5. Update the tool table in section 8.1 of `architecture.md`.

## Adding an in-app agent (checklist)

1. Create a prompt in `crates/llm/prompts/` (with a `version`).
2. Define structured output (struct + `schemars`) and validate the output before using it.
3. Write tests with `MockProvider`, including malformed-output cases.
4. Update the agent table in section 7 of `architecture.md`.

---

## Tests

- Fixtures live in `tests/fixtures/`: short papers licensed CC-BY or equivalent. Record sources in `tests/fixtures/SOURCES.md`.
- Snapshot tests (`insta`) cover LaTeX/PDF → Document parsing. When a snapshot changes, review the diff carefully before accepting it.
- Tests must not depend on the network. arXiv data uses recorded responses.

## Commits and PRs

- Commits follow Conventional Commits: `feat(core): …`, `fix(sidecar): …`, `docs: …`, `refactor(llm): …`.
- Each PR does one thing. State clearly: what changed, why, how it was tested, and whether the schema, prompts or dependencies changed.
- Architectural changes must update `architecture.md` in the same PR.

## Ask the maintainer before

- Changing the Document schema in a backward-incompatible way.
- Adding a large dependency or switching frameworks (UI, DB, LLM gateway).
- Changing the data-writing behavior of an MCP tool.
- Anything that sends user data to a new service.
