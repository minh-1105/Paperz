# Edit translations and the set-aside panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Double-click a translated (or untranslated) unit to edit its translation in place, with placeholders as atoms that cannot be broken; saving makes it `origin = human`. A rail panel lists the translations a re-import set aside, with **Dùng lại** (put it on a block you pick, through the same editor) and **Bỏ** (drop it).

**Architecture:** A new `paperz_core::edits` module owns every write a person makes to translations: save a human translation (placeholder check against the block's stored source text, revision row, optional removal of the set-aside row it came from, all in one transaction), list set-aside translations as a view, drop one, and build a draft for reusing one on another block (placeholders renumbered by content, unknown ones removed). Tauri commands stay thin. In the UI, a TipTap editor (`ui/src/edit/`) converts between `⟦…⟧` text and a one-paragraph document with an inline atom node per placeholder; the App owns the edit target so both double-click and **Dùng lại** open the same editor.

**Tech Stack:** Rust (sqlx, schemars), Tauri 2, React 19 + TypeScript, TipTap 3 (`@tiptap/core`, `@tiptap/pm`, `@tiptap/react`, `@tiptap/extension-document`, `@tiptap/extension-paragraph`, `@tiptap/extension-text`, `@tiptap/extensions`; all MIT, 3.35.x, approved in the UI spec as "TipTap core packages"), KaTeX, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1 (rail: "Set aside (read; badge = count)"; "a dot = edited by you"), §5.2 (Edit; Set aside), §8 step 3; `docs/superpowers/specs/2026-12-15-ui-design.md` ("Double-click a translated block to edit it in place. Placeholders are atoms in the editor (rendered with KaTeX, not editable)"); `AGENTS.md` rule 2.

## Global Constraints

- Black and white only; status by shape. Every string through i18n (`vi` default, `en`). Inline SVG icons, stroke 1.5, no emoji.
- No modals: confirmations are inline bars under the block.
- `⟦…⟧` placeholders must survive an edit: same IDs, same count, unmodified. The server checks with `core::placeholder::check` against the block's `source_text`; the UI check is only a convenience.
- Never replace `origin = human` unless the user confirmed (AGENTS rule 2). Here, confirmation = the caller passes the current human text it showed the user (`replaces`); a different current text is kept.
- `equation` and `code` blocks are not editable (they have no translation).
- Thin Tauri commands; logic in `paperz-core`. No paper text logged at `info` or above.
- No new dependency beyond the TipTap packages above. `pnpm` lockfile updated.
- Do not drive the app with scripted clicks/screenshots (user rule); component tests in Vitest/jsdom only.

## Review Focus

1. A translation run is writing the same section while you edit a block: saving still works (no wait on the writing lock), and a machine translation that landed meanwhile is replaced by your edit without asking (only human text is protected). → Task 1 test `human_save_replaces_machine_written_meanwhile`.
2. The current human text changed after the editor opened (another save from a second window): the save is refused as `kept_human` with the current text, and the inline bar under the block asks before writing. → Task 1 `kept_human_when_current_differs`, Task 4 test "kept_human shows the overwrite bar".
3. You delete a math atom with Backspace and save: refused with a `missing` issue, shown under the editor; the atom is offered again in the tray to put back. → Task 3 tray test, Task 1 rejection tests.
4. **Dùng lại** onto a block whose placeholders differ from the old text: the draft keeps the matching ones renumbered, drops the rest, and the tray offers the missing ones. → Task 1 `reuse_draft_renumbers_and_drops_unknown`.
5. Escape inside the editor cancels only the editor, not Add paper/Settings or a pick in progress; a re-import while a set-aside entry is being reused (its row is gone): the save reports `set_aside_not_found`, and nothing is written. → Task 3 Escape test, Task 1 `reuse_of_missing_set_aside_writes_nothing`.

---

### Task 1: Core: `edits` module

**Files:**
- Create: `crates/core/src/edits.rs`, `crates/core/tests/edits.rs`
- Modify: `crates/core/src/lib.rs` (pub mod), `crates/core/src/placeholder.rs` (derive/impl `JsonSchema` for `PlaceholderIssue`; manual `impl JsonSchema for PlaceholderId` as a string schema), `crates/core/src/carry_over.rs` (`new_numbers` → `pub(crate)`), `crates/core/src/library.rs` (`LibraryError` gains variants below)

**Interfaces (Produces):**
```rust
pub struct HumanTranslation<'a> {
    pub doc_id: &'a str,
    pub block_id: &'a str,
    pub text: &'a str,
    /// The current human text the user saw and chose to replace; None if none was shown.
    pub replaces: Option<&'a str>,
    /// A set-aside row this text comes from; deleted in the same transaction on success.
    pub from_set_aside: Option<i64>,
}

#[derive(Serialize, JsonSchema)] #[serde(tag = "outcome", rename_all = "snake_case")]
pub enum HumanSave {
    Saved,
    /// The block has a human translation other than `replaces`; nothing changed.
    KeptHuman { current: String },
    /// The text breaks the block's placeholders; nothing changed.
    Rejected { issues: Vec<PlaceholderIssue> },
    /// Empty or whitespace only; nothing changed.
    Empty,
}

pub async fn save_human_translation(store: &Store, t: &HumanTranslation<'_>) -> Result<HumanSave, LibraryError>;

#[derive(Serialize, JsonSchema)]
pub struct SetAside {
    pub id: i64,
    pub block_id: String,
    /// The section that now holds a unit with `block_id`, if any (where to start looking).
    pub section_id: Option<String>,
    pub source_text: String,
    pub translation: StoredTranslation,
    pub placeholders: BTreeMap<String, Placeholder>,
    /// As in `SectionView::placeholder_text`, numbered by the current reference list.
    pub placeholder_text: BTreeMap<String, String>,
    pub created_at: String,
}

impl Library {
    pub async fn set_aside(&self, doc_id: &str) -> Result<Vec<SetAside>, LibraryError>; // oldest first
    pub async fn reuse_draft(&self, doc_id: &str, set_aside_id: i64, block_id: &str) -> Result<String, LibraryError>;
}
pub async fn drop_set_aside(store: &Store, doc_id: &str, id: i64) -> Result<(), LibraryError>;
```
New `LibraryError` variants: `BlockNotFound { doc_id, block_id }`, `NotTranslatable { doc_id, block_id }` (row exists, `source_text IS NULL`), `SetAsideNotFound { doc_id, id: i64 }`.

Rules for `save_human_translation`, in one transaction, in this order: empty → `Empty`; block row missing → `BlockNotFound`; `source_text` NULL → `NotTranslatable`; `from_set_aside` given and row missing for this doc → `SetAsideNotFound`; current is human and `Some(current.text) != replaces` → `KeptHuman`; `placeholder::check(source_text, text)` non-empty → `Rejected`; else upsert `translations` (`origin='human'`, `status='ok'`, model/prompt_version/mode NULL), insert a `revisions` row (`origin='human'`) unless text and origin are unchanged, delete the set-aside row, commit. No writing lock is taken by callers.

`reuse_draft`: load the set-aside row, `doc = load_document`, `numbers = carry_over::new_numbers(&row.placeholders, &doc.placeholders)`, `placeholder::renumber`, then remove every token whose ID is not among `placeholder::tokens(target source_text)` (keep the surrounding text; collapse a doubled space left behind). Errors as above.

- [ ] **Step 1: Write the failing tests** in `crates/core/tests/edits.rs`, on a temp library with a small Document whose block `s1.b1` is `"Energy ⟦M1⟧ and ⟦C1⟧."` (reuse the helpers in `tests/library.rs` / `tests/reimport.rs`):
  - `saves_human_translation_with_revision`: `Saved`; `get_translation` → origin `Human`, status `Ok`, mode `None`; one `revisions` row with origin `human`; saving the same text again adds no revision.
  - `rejects_dropped_duplicated_translated_and_altered_placeholders`: texts missing `⟦M1⟧`, with `⟦M1⟧` twice, with `⟦Mười⟧`, with `[[M1]]` each give `Rejected` with issue kinds `missing`, `duplicated`, `malformed`, `altered`; nothing stored.
  - `empty_text_is_refused`: `"  "` → `Empty`.
  - `kept_human_when_current_differs`: human `"A"` stored; save with `replaces: None` → `KeptHuman{current:"A"}`; with `replaces: Some("B")` → `KeptHuman`; with `Some("A")` → `Saved`.
  - `human_save_replaces_machine_written_meanwhile`: machine translation stored, save with `replaces: None` → `Saved`.
  - `equation_is_not_translatable` and `unknown_block_is_an_error`.
  - `set_aside_lists_and_drops`: re-import with `s1.b1` text changed → `set_aside` has one entry with `section_id == Some("s1")`, `placeholder_text` filled for the citation; `drop_set_aside` → list empty; dropping again is not an error.
  - `reuse_draft_renumbers_and_drops_unknown`: old text uses `⟦M1⟧ ⟦C1⟧`; the re-imported Document numbers the same math `⟦M2⟧` and has no citation in the target block → draft has `⟦M2⟧`, no `⟦C…⟧`, no double space.
  - `saving_from_set_aside_removes_it` and `reuse_of_missing_set_aside_writes_nothing` (`SetAsideNotFound`, translation unchanged).
- [ ] **Step 2:** `cargo test -p paperz-core --test edits` → fails to compile (module missing).
- [ ] **Step 3:** Implement the module and the `JsonSchema` impls.
- [ ] **Step 4:** `cargo test -p paperz-core` → all pass; `cargo clippy -p paperz-core --all-targets -- -D warnings` clean.
- [ ] **Step 5:** Commit `feat(core): save human translations, list and reuse set-aside ones`.

### Task 2: Tauri commands and generated types

**Files:** `src-tauri/src/commands.rs`, `src-tauri/src/main.rs` (register), `xtask/src/main.rs` (`Api` gains `human_save: HumanSave`, `set_aside: SetAside`), `schema/api.schema.json`, `ui/src/api/generated.ts`, `ui/src/api/commands.ts`.

**Interfaces (Produces):**
- Rust: `save_translation(doc_id, block_id, text, replaces: Option<String>, from_set_aside: Option<i64>) -> Result<HumanSave, String>`; `set_aside(doc_id) -> Result<Vec<SetAside>, String>`; `reuse_draft(doc_id, set_aside_id: i64, block_id) -> Result<String, String>`; `drop_set_aside(doc_id, id: i64) -> Result<(), String>`. `SetAsideNotFound` maps to the code `set_aside_not_found`, other errors to `message`. None takes `state.writing`.
- TS (`commands.ts`): `saveTranslation(docId, blockId, text, opts: { replaces: string | null; fromSetAside: number | null }): Promise<HumanSave>`, `setAsideList(docId): Promise<SetAside[]>`, `reuseDraft(docId, setAsideId, blockId): Promise<string>`, `dropSetAside(docId, id): Promise<void>` (camelCase args: `setAsideId`, `fromSetAside`).

- [ ] Unit test at the bottom of `commands.rs`: the error mapping gives `set_aside_not_found`.
- [ ] Implement; `cargo run -p xtask -- gen-schema`; `cd ui && pnpm gen-types`; `gen-schema --check`, `pnpm gen-types:check`, `pnpm typecheck`, clippy clean.
- [ ] Commit `feat(app): commands to edit translations and handle set-aside ones`.

### Task 3: UI: the block editor

**Files:**
- Create: `ui/src/edit/tokens.ts` (+ `tokens.test.ts`), `ui/src/edit/PlaceholderNode.ts`, `ui/src/edit/BlockEditor.tsx` (+ `BlockEditor.test.tsx`)
- Modify: `ui/package.json`, `pnpm-lock.yaml`, `ui/src/locales/{vi,en}.json`, `ui/src/styles.css`, `ui/src/testSetup.ts` (only if ProseMirror needs jsdom stubs such as `Range.getClientRects`/`document.elementFromPoint`)

**Interfaces (Produces):**
```ts
// tokens.ts — pure, no TipTap import
export type EditorDoc = { type: "doc"; content: [{ type: "paragraph"; content?: EditorInline[] }] };
export type EditorInline = { type: "text"; text: string } | { type: "placeholder"; attrs: { id: string } };
export function toEditorDoc(text: string): EditorDoc;          // ⟦M1⟧ → placeholder node; "\n" stays in text
export function fromEditorDoc(doc: EditorDoc): string;        // inverse; round-trips any valid text
export function placeholderIds(text: string): string[];       // in order, with repeats
export function missingIds(source: string, text: string): string[]; // multiset difference, in source order

// BlockEditor.tsx
export interface BlockEditorProps {
  initial: string;            // ⟦…⟧ text; "" for an untranslated unit
  source: string;             // the unit's source text (block text, caption, or heading)
  view: Pick<SectionView, "placeholders" | "placeholder_text">;
  saving: boolean;
  /** Issues from the last refused save, shown under the editor. */
  issues: PlaceholderIssue[];
  onSave: (text: string) => void;
  onCancel: () => void;
}
```
- `PlaceholderNode`: inline, `atom: true`, `selectable: true`, attr `id`; node view renders KaTeX for `math_inline`, else the `placeholder_text` label in `.label`, else the raw token; `contenteditable=false`. Backspace/Delete remove it whole.
- Extensions: Document, Paragraph, Text, `UndoRedo` (from `@tiptap/extensions`), PlaceholderNode. Enter does nothing (one paragraph); pasted text is inserted as plain text (tokens in pasted text become atoms via `toEditorDoc`).
- Under the editor: the tray "Thiếu: [atom] [atom]" (`missingIds(source, current)`), each a button inserting that placeholder at the cursor; the issue list (one line per issue, i18n per `kind`: `missing`, `duplicated`, `unknown`, `altered`, `malformed`); buttons **Lưu** (solid; disabled when empty or `saving`) and **Huỷ**; hint "Ctrl+Enter để lưu · Esc để huỷ". Ctrl/Cmd+Enter saves; Escape cancels and calls `stopPropagation()` so App's window listener does not also act.
- Style: the editor box has a solid 1.5 px outline (the "editing" shape), paper font; atoms have a thin outline box. No colour.

- [ ] **Step 1: Failing tests.** `tokens.test.ts`: `toEditorDoc("a ⟦M1⟧ b ⟦C2⟧")` gives text/placeholder/text/placeholder; `fromEditorDoc(toEditorDoc(x)) === x` for `""`, `"⟦M1⟧⟦M1⟧"`, `"x\ny"`, `"⟦bad⟧ text"` (malformed stays text); `missingIds("⟦M1⟧ ⟦M1⟧ ⟦C1⟧", "⟦M1⟧")` → `["M1", "C1"]`. `BlockEditor.test.tsx`: renders the initial text with one `.math` atom; Save calls `onSave` with the original `⟦…⟧` text; Save disabled for `initial=""`; source with `⟦M1⟧` and `initial=""` shows a tray button that, clicked, inserts the atom (then `onSave` gets `"⟦M1⟧"`); `issues=[{kind:"missing", id:"M1"}]` shows its message; Escape calls `onCancel` and a window `keydown` listener sees nothing.
- [ ] **Step 2:** `pnpm test` → fail.
- [ ] **Step 3:** `pnpm add @tiptap/core @tiptap/pm @tiptap/react @tiptap/extension-document @tiptap/extension-paragraph @tiptap/extension-text @tiptap/extensions`; implement.
- [ ] **Step 4:** `pnpm test`, `pnpm lint`, `pnpm typecheck` → pass.
- [ ] **Step 5:** Commit `feat(ui): in-place translation editor with placeholder atoms`.

### Task 4: UI: double-click to edit, save, and the replace question

**Files:** `ui/src/Reader.tsx` (+ `Reader.test.tsx`), `ui/src/App.tsx` (+ `App.test.tsx`), `ui/src/read/editing.ts` (+ test), `ui/src/read/ReplaceBar.tsx`, locales, CSS.

**Interfaces:**
- Consumes: `saveTranslation`, `BlockEditor`, `HumanSave`.
- Produces (`editing.ts`):
```ts
export interface EditTarget {
  docId: string; sectionId: string; blockId: string;
  initial: string;
  replaces: string | null;      // current human text the user chose to replace
  fromSetAside: number | null;
  issues: PlaceholderIssue[];
  saving: boolean;
  /** Set after a kept_human answer: the human text now stored. */
  conflict: string | null;
}
export function startEdit(view: SectionView, blockId: string): EditTarget | null; // null for equation/code/unknown id
export function sourceOf(view: SectionView, blockId: string): string | null;     // heading, paragraph text, caption
export function applySave(target: EditTarget, result: HumanSave): EditTarget | null; // null when saved
```
- `startEdit`: `initial` = current translation text or `""`; `replaces` = that text when its origin is `human`, else `null`.
- Reader props gain `editing?: EditTarget`, `onEdit(blockId)`, `onSave(text)`, `onCancelEdit()`, `onConfirmReplace()`. Double-click on a row's **translation** cell of a translatable unit calls `onEdit`; while editing, that cell holds `BlockEditor` (clicks inside do not toggle the row selection). When `editing.conflict` is set, `ReplaceBar` shows inline under the editor: "Bản dịch này vừa được sửa ở nơi khác. Thay bằng bản của bạn?" **Thay** (→ `onConfirmReplace`, which saves again with `replaces = conflict`) / **Huỷ** (drop the edit).
- App holds `editing: EditTarget | null`; opening another section, paper or screen drops it. After `Saved`: clear, `reloadView()`, `reloadOverview()`, and reload the set-aside list (Task 5) when `fromSetAside` was set. A rejected promise shows the message as an issue-less notice under the editor (`set_aside_not_found` → its own i18n text).

- [ ] **Step 1: Failing tests.** `editing.test.ts`: `startEdit` on an equation → `null`; on a human translation → `replaces` = its text; `applySave` with `kept_human` sets `conflict`, with `rejected` sets `issues`, with `saved` → `null`. `Reader.test.tsx`: double-click on a translation cell calls `onEdit("s1.b1")`; double-click on the original cell does not; an equation row never calls it; with `editing` set the editor shows in that row. `App.test.tsx` (mocked commands): double-click → edit → Lưu calls `saveTranslation(doc, "s1.b1", text, {replaces: null, fromSetAside: null})` and the view reloads; a `kept_human` answer shows the replace bar, and **Thay** calls again with `replaces: "<current>"`; Escape in the editor leaves the reader on screen.
- [ ] **Step 2–4:** fail → implement → `pnpm test`, `pnpm lint`, `pnpm typecheck` pass.
- [ ] **Step 5:** Commit `feat(ui): edit a translation in place`.

### Task 5: UI: the set-aside panel and Dùng lại / Bỏ

**Files:** `ui/src/read/SetAsidePanel.tsx` (+ test), `ui/src/shell/layout.ts` (+ test), `ui/src/shell/Rail.tsx` (+ test), `ui/src/shell/icons.tsx`, `ui/src/Reader.tsx`, `ui/src/App.tsx` (+ test), locales, CSS.

**Interfaces:**
- `PanelId` gains `"setAside"` (read only): `loadShell` accepts it; `panelForMode("setAside", "write")` → `"files"`.
- Icon `aside` from the prototype sprite: `<rect x="3" y="4" width="18" height="5" rx="1"/><path d="M5 9v10a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9M10 13h4"/>`.
- Rail entries gain `badges?: Partial<Record<PanelId, number>>`; the read rail lists Library, Contents, Set aside; a count > 0 shows as the prototype's badge (white disc, black 1 px outline, number), and is in the button's `aria-label` ("Bản dịch bị gác lại (2)").
- `SetAsidePanel({ entries: AsyncState<SetAside[]>, onReuse(entry), onDrop(entry) })`: intro line "Bản dịch mà văn bản gốc của nó đã đổi khi nhập lại bài."; one item per entry: where it was ("Mục {{section}} · {{block}}" from `section_id`/`block_id`, or "Khối {{block}} (không còn)"), the old translation rendered with `RichText` and the entry's `placeholders`/`placeholder_text`, the old original in a muted line, buttons **Dùng lại** (icon `undo` from the prototype sprite) and **Bỏ**. Empty: "Không còn bản dịch nào bị gác lại." Bỏ drops at once (no confirmation: the spec's "drop"; the action is listed in the plan's review, see below).
- Pick mode: **Dùng lại** sets App `reusing: SetAside`, opens its `section_id` if any, and shows a notice bar over the reader: "Chọn khối để đặt bản dịch này vào · **Huỷ**". Escape cancels it (before Add paper/Settings in App's Escape order, after an open editor). In pick mode a click on a translatable row (Reader prop `onPick(blockId)`) ends pick mode and: if that unit has a human translation, shows `ReplaceBar` under the row ("Khối này có bản bạn đã sửa. Thay bằng bản gác lại?" Thay / Huỷ); otherwise (or after Thay) calls `reuseDraft(doc, entry.id, blockId)` and opens the editor with `initial = draft`, `replaces` = the human text if confirmed else `null`, `fromSetAside = entry.id`.
- Set-aside list in App: `useAsync(() => docId ? setAsideList(docId) : [], "aside:" + docId + imports + asideVersion)`; bumped after Bỏ and after a save with `fromSetAside`.

- [ ] **Step 1: Failing tests.** `layout.test.ts`: `"setAside"` survives load in read mode and maps to `"files"` in write mode. `Rail.test.tsx`: badge `2` shows and is in the label; no badge for 0; write mode has no Set aside entry. `SetAsidePanel.test.tsx`: lists entries with their math rendered; Bỏ calls `onDrop`; empty text. `App.test.tsx`: Bỏ calls `dropSetAside` and the badge drops by one; Dùng lại → pick bar → click a paragraph row → `reuseDraft` → editor shows the draft → Lưu sends `fromSetAside: <id>`; picking a row with a human translation shows the replace bar first and Huỷ calls nothing; Escape leaves pick mode.
- [ ] **Step 2–4:** fail → implement → `pnpm test`, `pnpm lint`, `pnpm typecheck` pass.
- [ ] **Step 5:** Commit `feat(ui): set-aside panel to reuse or drop old translations`.

### Task 6: Docs and full check

- [ ] `architecture.md`: §5 module table (`edits`), §6.5/§6.6 (commands, editor, set-aside panel), §13 progress; workspace spec §8 step 3 "Done."
- [ ] Full checks from `AGENTS.md`: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run -p xtask -- gen-schema --check`; in `ui`: `pnpm gen-types:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test`. Python unchanged (skip unless touched).
- [ ] Self-review of the branch against this plan, reported as a self-review.
- [ ] Commit `docs: edit translations and set-aside panel`.

## Calls made in this plan, open to correction

- **Dùng lại = pick a block**, not "put it back on the same ID": block IDs are positions and a re-import that set a translation aside usually shifted them, so the same ID often holds another text. The panel opens the section where that ID now is, as a starting point.
- **Editing your own translation does not ask**: opening the editor on it is the confirmation (`replaces`). The inline question appears only when the stored human text changed after the editor opened, or when **Dùng lại** targets a block with your own translation.
- **Bỏ asks nothing**: the spec says "drop"; the entry and its revisions are deleted. Say if you want an inline confirm.
- **Saving does not take the writing lock**: a translation run holds it for a whole section, and an edit must not wait minutes. The edit is one transaction checked against the block's current source text.
- Revisions of a reused set-aside entry are not copied to the new block (the history belongs to another text).
