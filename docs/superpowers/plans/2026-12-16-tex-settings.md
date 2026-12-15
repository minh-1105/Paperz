# TeX in Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Settings gains a TeX section: what TeX the app found (distribution, version, folder, which engines and helper programs), **Dò lại** to look again, and the compile timeout (60 s default).

**Architecture:** `paperz_pipeline::tex::config` holds `TexStatus` (built from a `TexInstall` by checking which programs are in its folder) and the timeout setting (a `settings` row). The app caches the discovery result in `AppState` (looked up on first use, again on **Dò lại**); the compile UI (step 7) will use the same cache. Settings gets the three commands through `SettingsApi`.

**Tech Stack:** Rust, Tauri 2, React + TypeScript, Vitest. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.3 ("Find TeX once at start and on "Dò lại" in Settings … Settings shows what was found. None found → … how to fix it"; "Timeout per run (Settings: 60 s default)"), §8 step 5.

## Global Constraints

- Black and white; status by shape (✓ found as a filled check, missing as an outlined dash). i18n `vi`/`en`.
- No network; nothing installed by the app. Not found → say what to install and where (MiKTeX or TeX Live), then **Dò lại**.
- Timeout bounds 10–600 s; the setting key `tex.compile_timeout_secs`.

## Review Focus

1. A stored timeout that is not a number or out of bounds (hand-edited DB): read as 60 s, never an error. → Task 1 `bad_timeout_reads_as_default`.
2. Saving a timeout of 5 or 1000: refused with a message, the old value kept. → Task 1 `timeout_out_of_bounds_is_refused`, Task 2 Settings test.
3. Dò lại while a lookup is running: one lookup at a time (the cache's mutex), the second waits and returns the fresh result. → Task 2 (by construction: `tokio::sync::Mutex` held across the lookup).
4. TeX found but without `xelatex` (a minimal install): the section shows XeLaTeX as missing. → Task 1 `status_lists_programs_present`.
5. TeX not found: Settings shows the how-to text, not an empty row. → Task 2 Settings test.

---

### Task 1: `tex::config`

**Files:** Create `crates/pipeline/src/tex/config.rs`, `crates/pipeline/tests/tex_config.rs`; modify `crates/pipeline/src/tex/mod.rs`.

**Interfaces (Produces):**
- `pub struct TexStatus { pub install: Option<TexInstall>, pub engines: Vec<Engine>, pub bibtex: bool, pub biber: bool, pub synctex: bool }` (Serialize, JsonSchema); `pub fn status_of(install: Option<TexInstall>) -> TexStatus` (engines in `PdfLatex, XeLatex, LuaLatex` order, only those present).
- `pub const DEFAULT_TIMEOUT_SECS: u64 = 60`, `MIN_TIMEOUT_SECS = 10`, `MAX_TIMEOUT_SECS = 600`.
- `pub async fn compile_timeout(store: &Store) -> Result<u64, sqlx::Error>`; `pub async fn set_compile_timeout(store: &Store, secs: u64) -> Result<(), TexConfigError>`; `TexConfigError::{TimeoutOutOfRange(u64), Database}`.
- `pub struct TexSettings { pub status: TexStatus, pub timeout_secs: u64 }` (Serialize, JsonSchema).

- [ ] Tests (temp dir with fake `pdflatex`/`xelatex`/`bibtex` files): `status_lists_programs_present`, `no_install_lists_nothing`, `timeout_defaults_and_saves`, `timeout_out_of_bounds_is_refused`, `bad_timeout_reads_as_default`. Fail → implement → pass. Commit `feat(pipeline): TeX status and compile timeout setting`.

### Task 2: Commands and the Settings section

**Files:** `src-tauri/src/state.rs` (`tex: tokio::sync::Mutex<Option<Option<TexInstall>>>`), `src-tauri/src/commands.rs`, `src-tauri/src/main.rs`, `xtask/src/main.rs` (`tex_settings: TexSettings`), generated schema/types, `ui/src/api/commands.ts`, `ui/src/settings/Settings.tsx` (+ test), `ui/src/App.tsx` (SettingsApi), locales, CSS.

**Interfaces:**
- Commands: `tex_settings() -> TexSettings` (discovers on first call), `rediscover_tex() -> TexSettings`, `set_compile_timeout(secs: u64)` (refusal → message).
- `SettingsApi` gains `loadTex(): Promise<TexSettings>`, `rediscoverTex(): Promise<TexSettings>`, `setCompileTimeout(secs: number): Promise<void>`.
- Section "TeX" after the Ollama row: found → "MiKTeX 25.12" / "TeX Live 2025", the folder (monospace, selectable), a line of programs (pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, SyncTeX) each with a check or a dash; not found → "Không tìm thấy TeX trên máy. Cài MiKTeX (miktex.org) hoặc TeX Live (tug.org/texlive), rồi bấm Dò lại."; **Dò lại** (busy text "Đang dò…"). Row "Thời gian tối đa mỗi lần biên dịch" with a number input (s) and **Lưu**.

- [ ] Tests: Settings shows the found install and its programs; not found shows the how-to; Dò lại calls `rediscoverTex` and shows the new result; saving 5 s shows the error; saving 90 calls `setCompileTimeout(90)`. Fail → implement → `pnpm test/lint/typecheck`, clippy, `cargo test -p paperz-app` pass. Docs: `architecture.md` §6.5/§6.6, spec §8 step 5 "Done.". Commit `feat(app): TeX status and compile timeout in Settings`.

## Calls made in this plan, open to correction

- Discovery runs on the first use (opening Settings, or the first compile later), not at app start: the same once-per-run lookup, without slowing the start.
- The timeout is global, not per project.
