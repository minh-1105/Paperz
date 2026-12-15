# Glossary and search panels Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two rail panels in both modes: **Thuật ngữ** (the glossary: approve or reject `pending` terms, add your own, delete, and "propose terms for this section" with the Terminology agent; badge = pending count) and **Tìm kiếm** (search the library; a hit opens its paper and section and outlines the block).

**Architecture:** The pipeline gains `propose_section_terms`, sharing the part loop of `propose_terms`. `core::search::SearchHit` gains the section heading. Thin Tauri commands over `core::glossary::storage`, `core::search` and the pipeline. In the UI, a `useGlossary` hook in App owns the term list (the badge needs it while the panel is closed); `GlossaryPanel` and `SearchPanel` are presentational plus local input state.

**Tech Stack:** Rust (sqlx, schemars), Tauri 2, React 19 + TypeScript, Vitest. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1 (rail: Search, Glossary with badge = pending terms, in both modes), §5.2 (Glossary, Search), §8 step 4; prototype `.superpowers/prototype/index.html` (`side()` → `search`, `gloss`); `AGENTS.md` rule 2 (agents only propose; `pending`).

## Global Constraints

- Black and white only; status by shape. Every string through i18n (`vi` default, `en`). Inline SVG icons, stroke 1.5, no emoji. Icons `search` and `gloss` from the prototype sprite.
- No modals; errors and questions inline.
- Agents only propose (`pending`); only the user approves, rejects, adds or deletes.
- Thin Tauri commands; logic in core / pipeline. No paper text logged at `info` or above.
- Missing model or key for Terminology comes back as the same codes as translation (`model_not_set:draft`, `missing_key:<provider>`), shown with **Mở Cài đặt**.
- Do not drive the app with scripted clicks/screenshots; component tests in Vitest/jsdom only.

## Review Focus

1. Approving a pending term whose source already has an approved entry: the DB refuses (`AlreadyApproved`); the item shows "Đã có bản duyệt cho thuật ngữ này" inline and stays pending. → Task 2 `already_approved_becomes_a_code`, Task 3 test "approve refused shows the message on the item".
2. Search query typed fast: only the latest query's answer is shown (an older, slower answer arriving later is dropped). → Task 4 test "a late answer to an old query is ignored".
3. A snippet cut through a `⟦M1⟧` token, or holding whole tokens: shown without broken brackets (whole tokens as `⋯`, a cut token dropped). → Task 4 `cleanSnippet` tests.
4. Proposing terms while the panel's paper/section changes, or a second click: one run at a time (button disabled while running); the result is shown for the section it ran on and the list reloads. → Task 3 test "propose runs once and reloads the list".
5. A search hit in write mode, or on another paper: switches to read mode, opens that paper and section, outlines the block (and a second click on the same hit outlines it again). → Task 4 App test "a hit opens its paper and section".

---

### Task 1: Pipeline and core

**Files:**
- Modify: `crates/pipeline/src/terminology.rs`, `crates/pipeline/tests/terminology.rs`, `crates/core/src/search.rs`, core search tests (where `search` is tested now: `crates/core/tests/` — find with `grep -rln "search::search" crates/core/tests`)

**Interfaces (Produces):**
- `pub async fn propose_section_terms<P: LlmProvider>(library: &Library, agent: &Terminology<P>, doc_id: &str, section_id: &str, on_progress: impl FnMut(usize, usize)) -> Result<TermsReport, PipelineError>`: same as `propose_terms` but the parts hold only that section's heading and units; unknown section → `PipelineError::SectionNotFound`. Both functions share one private `propose_in_parts(library, agent, doc: &Document, parts: Vec<String>, on_progress)`; `parts(doc)` becomes `parts(sections: &[Section])`.
- `SearchHit` gains `pub section_heading: Option<String>` (from the `<section_id>.h` row of `blocks`; `None` for title hits and untitled sections).

- [ ] **Step 1: Failing tests.** `terminology.rs`: `only_the_section_is_read` (mock gets one request whose user text contains "dropout and BLEU" and not "Beam search"; `report.parts == 1`), `unknown_section_is_an_error` (`SectionNotFound`). Search: a block hit carries `section_heading == Some("Results")`; a title hit has `None`.
- [ ] **Step 2–4:** fail → implement → `cargo test -p paperz-pipeline --test terminology`, `cargo test -p paperz-core` pass.
- [ ] **Step 5:** Commit `feat(pipeline): propose glossary terms for one section; search hits name their section`.

### Task 2: Tauri commands and generated types

**Files:** `src-tauri/src/commands.rs`, `src-tauri/src/main.rs` (register), `xtask/src/main.rs` (`Api` gains `stored_term: StoredTerm`, `term_input: TermInput`, `terms_report: TermsReport`, `search_results: SearchResults`), `schema/api.schema.json`, `ui/src/api/generated.ts`, `ui/src/api/commands.ts`.

**Interfaces (Produces):**
- `glossary_terms() -> Vec<StoredTerm>` (all statuses), `add_term(input: TermInput) -> StoredTerm` (user term, approved), `approve_term(id: i64) -> StoredTerm`, `reject_term(id: i64) -> StoredTerm`, `delete_term(id: i64)`.
- Glossary errors as codes via `glossary_error(e) -> String`: `AlreadyApproved` → `already_approved`, `Invalid` → `invalid_term`, others → message.
- `propose_section_terms(doc_id, section_id, on_progress: Channel<(usize, usize)>) -> TermsReport` with the agent from `config::terminology_for`; config errors through `config_error_code`. No writing lock (it writes only `pending` glossary rows).
- `search_library(query: String) -> SearchResults`, limit `50`.
- `commands.ts`: `glossaryTerms()`, `addTerm(input)`, `approveTerm(id)`, `rejectTerm(id)`, `deleteTerm(id)`, `proposeSectionTerms(docId, sectionId, onProgress: (done: number, total: number) => void)`, `searchLibrary(query)`.

- [ ] **Step 1:** Unit test `already_approved_becomes_a_code` at the bottom of `commands.rs`.
- [ ] **Step 2:** Implement; `cargo run -p xtask -- gen-schema`, `pnpm gen-types`.
- [ ] **Step 3:** `cargo test -p paperz-app`, `cargo clippy --workspace --all-targets -- -D warnings`, `pnpm typecheck` pass.
- [ ] **Step 4:** Commit `feat(app): glossary, term proposal and search commands`.

### Task 3: UI: the glossary panel

**Files:** `ui/src/panels/useGlossary.ts`, `ui/src/panels/GlossaryPanel.tsx` (+ test), `ui/src/settingsErrors.ts` (moved from App: `needsSettings`, `settingsError`), `ui/src/shell/layout.ts` (+ test), `ui/src/shell/Rail.tsx` (+ test), `ui/src/shell/icons.tsx`, `ui/src/App.tsx` (+ test), locales, CSS.

**Interfaces:**
- `PanelId` gains `"search" | "glossary"`, kept in both modes. Rail order (prototype): Library, Contents/Files, Search, Glossary, Set aside (read). `badges.glossary` = pending count.
- `useGlossary(api: GlossaryApi)` → `{ terms: AsyncState<StoredTerm[]>, pending: number, errors: Record<number, string>, approve(id), reject(id), remove(id), add(input): Promise<boolean>, propose(docId, sectionId), proposing: {done, total} | null, proposeResult: {count: number} | {error: string} | null, reload() }`. A failed action stores its code under the term id (`already_approved` → `glossary.alreadyApproved`).
- `GlossaryPanel` props: `glossary` (the hook's value), `sectionId: string | null` (the propose button shows only in read mode with a section), `onPropose()`, `onOpenSettings()`. Layout as the prototype: header meta "{{n}} chờ duyệt"; add form (Tiếng Anh, Tiếng Việt, ☐ Giữ tiếng Anh, **Thêm**); items sorted pending, approved, rejected, then by source: "**source** → target" (or "giữ tiếng Anh"), meta line (proposer: "tác tử Thuật ngữ" for `agent:terminology`, the client name for `mcp:<name>`, nothing for `user`); pending: **Duyệt** (solid, icon check) / **Bỏ** (icon x); approved: "Đã duyệt" + **Xoá**; rejected: struck through, "Đã bỏ" + **Xoá**. Then **Đề xuất thuật ngữ cho mục này** (while running: "Đang đọc n/m", disabled), its result ("Đã đề xuất {{count}} thuật ngữ" / settings error with **Mở Cài đặt**), and "Tác tử chỉ đề xuất. Thuật ngữ chỉ vào bảng khi bạn duyệt."

- [ ] **Step 1: Failing tests.** layout: `"search"`/`"glossary"` survive both modes. Rail: badge on Glossary; Search and Glossary in write mode. Panel: sorts pending first; Duyệt/Bỏ call back with the id; approved has Xoá, no Duyệt; add with keep English sends `{source_term, target_term: null, keep_english: true}`; Thêm disabled until source (and target unless keep English) is filled; no propose button without a section. App (mocked commands): badge shows pending count; approve refused with `already_approved` shows the message on the item; propose runs once (second click ignored while running), then the list reloads and "Đã đề xuất 2 thuật ngữ" shows; `missing_key:openai` shows the settings message and **Mở Cài đặt** opens Settings.
- [ ] **Step 2–4:** fail → implement → `pnpm test`, `pnpm lint`, `pnpm typecheck` pass.
- [ ] **Step 5:** Commit `feat(ui): glossary panel`.

### Task 4: UI: the search panel

**Files:** `ui/src/panels/SearchPanel.tsx` (+ test), `ui/src/Reader.tsx` (+ test), `ui/src/App.tsx` (+ test), locales, CSS.

**Interfaces:**
- `cleanSnippet(snippet: string): string` in `SearchPanel.tsx`: whole `⟦…⟧` tokens → `⋯`; a cut token at the start (`^[^⟦]*?⟧`, only if no `⟦` before the first `⟧`) or end (`⟦[^⟧]*$`) removed.
- `SearchPanel({ search: (q: string) => Promise<SearchResults>, onOpen(hit: SearchHit) })`: input (placeholder "Tìm trong thư viện…", autofocus), 250 ms debounce, trimmed empty query shows nothing; answers to older queries dropped; "{{count}} kết quả" (from `total`; "hiện {{shown}} đầu" when more); each hit a button: "Title · heading" line, then the snippet with the query words wrapped in `<mark>` (case-insensitive, Vietnamese letters kept); a failed search shows its message.
- Reader prop `focus?: { blockId: string; seq: number }`: on change, selects that row (outline both sides) and `scrollIntoView({ block: "center" })` it (guarded: jsdom has no `scrollIntoView`).
- App `openHit(hit)`: switch to read mode, `setDocId(hit.doc_id)`, `setChosenSection(hit.section_id)` when set, `focus = { blockId: hit.block_id, seq: n + 1 }` when set.

- [ ] **Step 1: Failing tests.** `cleanSnippet`: `"a ⟦M1⟧ b"` → `"a ⋯ b"`; `"M1⟧ rest"` → `" rest"`; `"text ⟦M"` → `"text "`. Panel: typing calls `search` once after the debounce (fake timers); a late answer to an old query is ignored; marks the words; "3 kết quả"; click calls `onOpen(hit)`. Reader: `focus` outlines the row. App: a hit opens its paper and section in read mode and outlines the block.
- [ ] **Step 2–4:** fail → implement → `pnpm test`, `pnpm lint`, `pnpm typecheck` pass.
- [ ] **Step 5:** Commit `feat(ui): search panel`.

### Task 5: Docs and full check

- [ ] `architecture.md` §6.3a (`propose_section_terms`), §6.1 (`search` hit heading), §6.5 (commands), §6.6 (panels); workspace spec §8 step 4 "Done."
- [ ] Full checks from `AGENTS.md` (Rust fmt, clippy, tests, `gen-schema --check`; UI `gen-types:check`, lint, typecheck, test).
- [ ] Self-review of the branch against this plan, reported as a self-review.
- [ ] Commit `docs: glossary and search panels`.

## Calls made in this plan, open to correction

- **No edit of a term in the panel**: delete and add again. The storage has `update_term`; an inline edit can come later.
- **Deleting a term asks nothing**, as with Bỏ in the set-aside panel.
- **Proposals are per section** (spec), not per paper; the whole-paper run stays for `mcp-server`/later.
- **No writing lock for proposals**: they only add `pending` glossary rows, which never touch translations.
- **The glossary is global** (one table for the library), so the panel is the same in both modes; the propose button only shows in read mode with a section open.
- **Search is library-wide**, limit 50 shown, `total` counted.
