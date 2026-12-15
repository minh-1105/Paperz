# Translate section Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** From the reader, translate the open section with the draft or careful model, watching each block arrive.

**Architecture:** A thin Tauri command `translate_section` builds the pipeline with `paperz_pipeline::config::pipeline_for` (keys from the OS keychain), holds the write lock and streams `TranslateEvent`s over a Tauri channel. The UI keeps one running translation in `App`, re-reads the section after each finished block, and shows progress in the translation pane header; waiting blocks get a dotted outline.

**Tech Stack:** Rust (Tauri 2, tokio), React 19 + TypeScript, Vitest + Testing Library, i18next.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1 (read actions in the top bar), §5.2 (Translate section), §8 step 2; `docs/superpowers/specs/2026-12-15-ui-design.md` part 4.

## Global Constraints

- Black and white only; status by shape (dotted outline = waiting), never colour.
- Every user-visible string through i18n (`vi`, `en`).
- Tauri commands are a thin layer: validate, then call `paperz-pipeline`. No business logic in `src-tauri`.
- API keys only through `paperz_llm::Keychain`; never logged, never sent to the UI.
- Types for data from Rust are generated: add to `Api` in `xtask`, `gen-schema`, `pnpm gen-types`.
- Unit tests never call a real LLM.
- Never overwrite a human translation: `user_confirmed_overwrite` stays `false` (editing is step 3).

## Review Focus

1. Switching paper or section while a translation runs: progress shows only on the section being translated; the reader of another section is unaffected; the run keeps going.
2. A command error halfway (rate limit, auth): blocks already saved stay visible, the progress ends, the error is shown.
3. No model / no key for the chosen mode: a message saying what to set, in the user's language.
4. Clicking Dịch mục này twice: the second click is impossible while one runs.
5. A section with nothing to translate (equations only): finishes at 0/0 without a stuck bar.

---

### Task 1: `translate_section` command and generated types

**Files:**
- Modify: `crates/pipeline/src/lib.rs` (`TranslateEvent` derives `JsonSchema`), `xtask/src/main.rs` (`Api.translate_event`, `Api.translation_mode`), `schema/api.schema.json` (generated), `ui/src/api/generated.ts` (generated), `src-tauri/src/state.rs` (`keys: Arc<dyn KeyStore>`), `src-tauri/src/main.rs` (Keychain, register command), `src-tauri/src/commands.rs`.

**Interfaces:**
- Produces: `#[tauri::command] translate_section(doc_id: String, section_id: String, mode: TranslationMode, on_event: Channel<TranslateEvent>) -> Result<Vec<BlockReport>, String>`.
- Config errors become codes the UI reads: `config_error_code(&ConfigError) -> Option<String>`: `ModelNotSet(mode)` → `"model_not_set:<draft|careful>"`, `Llm(MissingKey{provider})` → `"missing_key:<provider>"`; other errors → their message.

- [ ] Test (`commands.rs` `#[cfg(test)]`): `config_error_code` for both codes and `None` for another error.
- [ ] Implement; `cargo run -p xtask -- gen-schema`, `cd ui && pnpm gen-types`.
- [ ] `cargo test -p paperz-app`, clippy, `gen-schema --check`. Commit `feat(app): translate_section command with progress events`.

### Task 2: UI: mode select, Dịch mục này, progress

**Files:**
- Modify: `ui/src/api/commands.ts` (`translateSection(docId, sectionId, mode, onEvent)`), `ui/src/shell/TopBar.tsx` (`actions?: ReactNode` before the Layout menu), `ui/src/Reader.tsx` (`progress?: TranslateProgress`), `ui/src/App.tsx`, locales, `ui/src/styles.css`.
- Create: `ui/src/read/translate.ts` (pure progress reducer), `ui/src/read/TranslateActions.tsx`, tests for both, Reader and App tests.

**Interfaces:**
- `translate.ts`: `interface TranslateProgress { docId; sectionId; total: number; done: number; waiting: string[]; failed: number; running: boolean; error?: string }`; `startProgress(docId, sectionId): TranslateProgress`; `applyEvent(p, e: TranslateEvent): TranslateProgress` (SectionStarted sets total; BlockStarted adds nothing but marks nothing; BlockFinished increments done, removes the block from `waiting`, counts `failed` for `result: "failed"`); `finishProgress(p, error?)`. `waiting` is filled from the section view's block ids (heading id `<section>.h`? no: the pipeline's heading id is `Section::heading_id`, which the view exposes as the row id `${section_id}.h`; check and use the same id).
- `TranslateActions({ mode, onMode, onTranslate, busy, disabled })`: a `<select>` "Chế độ dịch" with Nháp / Cẩn thận, and a button **Dịch mục này** (disabled while `busy` or `disabled`). Mode remembered in `localStorage["paperz.translateMode"]`.
- `Reader` gets `progress?`: when present and running, the translation label shows "Đang dịch n/m" and a bar (`role="progressbar"`, `aria-valuenow`), and rows whose id is in `waiting` get class `waiting` (dotted outline on the translation cell). After the run, the label shows the count as before, plus "n đoạn không dịch được" if any failed.
- `App`: one `TranslateProgress | null`; events re-read the section view and overview (bump a counter in the `useAsync` keys); progress is passed to the Reader only when it is for the shown `docId`/`sectionId`; error codes map to i18n text: `model_not_set:<mode>` → "Chưa chọn model cho chế độ {{mode}}…", `missing_key:<provider>` → "Chưa có API key cho {{provider}}…"; Settings comes in a later step, so the text names the `mcp-server` command for now.

- [ ] Tests first: `applyEvent` cases; `TranslateActions` (disabled while busy, mode change remembered); Reader (`progressbar` with 2/5, waiting row class, failed note); App (mock `translateSection` that emits events: rows fill in, button disabled while running; a `model_not_set:draft` rejection shows the message).
- [ ] Implement; `pnpm lint && pnpm typecheck && pnpm test`. Commit `feat(ui): translate the open section with progress`.

### Task 3: Docs and full check

- [ ] `architecture.md` §6.5 (command) and §6.6 (UI), spec §8 step 2 marked done.
- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run -p xtask -- gen-schema --check`, UI checks. Commit `docs: translate section in the app`.
