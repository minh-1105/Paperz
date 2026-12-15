# Stop, translate again, and Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A running translation can be stopped; a section can be translated again, replacing your own edits only after you confirm inline; models, the Ollama address and API keys are set in a Settings screen that the "no model / no key" message opens.

**Architecture:** Settings logic lives in `paperz_pipeline::config` (overview of models and which keys are set, never the keys); Tauri commands stay thin. Stopping is a `tokio::sync::watch` generation counter in `AppState`: `cancel_translation` bumps it, `translate_section` races the work against it and drops the pipeline future (blocks already saved stay). The UI adds a Stop state and a "Dịch lại cả mục" menu to the translate actions, an inline confirmation bar when the section has translations you edited, and a full-area Settings view (rail icon at the bottom; no modals).

**Tech Stack:** Rust (Tauri 2, tokio), React 19 + TypeScript, Vitest, i18next.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1 (rail: Settings at the bottom; Settings opens in the main area, Esc closes), §5.2 ("config errors say what to do and link to Settings"), §8 step 5 (Settings, the LLM part; TeX discovery comes with the write steps); `AGENTS.md` rule 2 (never overwrite `origin = human` without the user's confirmation) and rule 4 (keys only through `keyring`, never logged, never sent to the UI).

## Global Constraints

- Black and white; status by shape. Every string through i18n (`vi`, `en`).
- Keys only via `KeyStore`/`Keychain`; the UI learns only whether a key is set. A key typed in Settings goes to the keychain and is never echoed back.
- Thin Tauri commands; logic in `paperz-pipeline`.
- No modals: Settings is a full-area view; the human-overwrite confirmation is an inline bar.

## Review Focus

1. Stop while waiting for the write lock (an import holds it): the command returns `cancelled` and never starts translating.
2. Stop, then translate again: the new run is not cancelled by the old stop.
3. A section with your own edits, "Dịch lại cả mục": nothing is sent until you choose keep or replace; Escape/Huỷ cancels.
4. An invalid model name or a key with spaces inside: an error message in Settings, nothing stored.
5. Settings reached from the error message, then back: the reader is where it was.

---

### Task 1: Rust: settings overview, settings commands, stop, translate again

**Files:** `crates/pipeline/src/config.rs`, `crates/pipeline/tests/config.rs`, `src-tauri/src/{state,commands,main}.rs`, `xtask/src/main.rs`, generated schema and TS.

**Interfaces:**
- `config::LlmSettings { draft: Option<String>, careful: Option<String>, ollama_url: String, keys: Vec<KeyState> }`, `KeyState { provider: String, set: bool }` (Serialize, JsonSchema); `config::llm_settings(store, keys: &Arc<dyn KeyStore>) -> Result<LlmSettings, ConfigError>` (keychain reads in `spawn_blocking`; only providers that need a key; a keychain error counts as not set).
- Commands: `llm_settings()`, `set_model(mode, model: String)` (parse `provider::model`), `set_ollama_url(url)`, `set_api_key(provider: String, key: String)`, `delete_api_key(provider)`, `cancel_translation()`; `translate_section(…, retranslate: bool, overwrite_human: bool, on_event)`; a stopped run rejects with `cancelled`.
- [ ] Test `llm_settings` with `MemoryKeys` (models set/unset, one key set). Implement, regenerate types, clippy, commit `feat(app): settings commands, stop and translate again`.

### Task 2: UI: stop and translate again

**Files:** `ui/src/api/commands.ts`, `ui/src/read/TranslateActions.tsx`, `ui/src/read/translate.ts`, `ui/src/App.tsx`, `ui/src/read/OverwriteBar.tsx`, tests, locales, CSS.

- While running, the main button reads **Dừng** and calls `cancelTranslation`; a run that ends with `cancelled` shows "Đã dừng" (no error notice).
- A chevron next to the button opens a menu with **Dịch lại cả mục**. If the section view has translations with `origin = "human"`, an inline bar under the top bar says how many and offers **Giữ bản bạn sửa** (retranslate, keep human), **Thay cả bản bạn sửa** (retranslate + overwrite), **Huỷ**; otherwise it starts at once with retranslate.
- [ ] Tests: Stop calls cancel and the run ends as stopped; retranslate without human edits calls `translateSection(…, {retranslate: true, overwriteHuman: false})`; with human edits the bar appears and each choice passes the right options; Huỷ sends nothing.
- [ ] Implement; checks; commit `feat(ui): stop a translation and translate a section again`.

### Task 3: UI: Settings

**Files:** `ui/src/settings/Settings.tsx` (+ test), `ui/src/shell/Rail.tsx` (Settings button at the bottom, both modes), `ui/src/shell/icons.tsx` (`settings` icon), `ui/src/App.tsx`, locales, CSS.

- Full-area view like Add paper (Esc closes, title in the top bar): Draft and Careful model (provider select + model name, Save), Ollama address (Save), one row per key provider: "Đã lưu" / "Chưa có", a password field + Save, and Xoá when set. Errors from a command show under its row.
- The missing model/key message carries a button **Mở Cài đặt**.
- [ ] Tests: shows current settings; saving a model calls `setModel("draft", "openai::gpt-x")` and reloads; saving a key clears the field and shows "Đã lưu"; an error shows under the row; the rail button opens Settings; the error message button opens Settings.
- [ ] Implement; checks; commit `feat(ui): settings for models and API keys`.

### Task 4: Docs and full check

- [ ] `architecture.md` §6.5/§6.6, spec §8 (step 5: LLM settings done, TeX part left), translate-section plan's rulings superseded. Full Rust + UI checks. Commit `docs: stop, translate again, settings`.
