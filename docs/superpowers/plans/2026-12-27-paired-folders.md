# Paired Folders and the .tex Outline Pane Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Open a folder holding an English LaTeX document and its Vietnamese translation as one project (edit the Vietnamese in place, read the English beside it, linked by section, saving into the same folder), and give the open `.tex` an Overleaf-style resizable outline pane.

**Architecture:** A pair is an ordinary folder project (0.1.4) of the translation's folder with an original on disk attached in `ProjectMeta` (`OriginalPdf::Disk` + `disk_original`). `paperz-core` guards the original's files against every write; `paperz-pipeline` scans folders, opens pairs and builds/serves the original PDF; the UI adds an open-folder flow, the original side in the existing PDF pane, section linking through PDF bookmarks (SyncTeX fallback), and splits the Files panel into tree + outline.

**Tech Stack:** Rust (`paperz-core`, `paperz-pipeline`, `src-tauri`, `serde`, `schemars`, `thiserror`), TypeScript/React (`ui/`, Vitest, CodeMirror 6, pdf.js), `xtask gen-schema` + `pnpm gen-types`.

**Spec:** `docs/superpowers/specs/2026-12-27-paired-folders-design.md`

## Global Constraints

- Never write anything into the original's files or folder; the guard is in `paperz-core`, not only the UI.
- Never leave build leftovers (`.aux`, `.log`, `.synctex.gz`…) in the user's folders; builds live under the project's `.paperz/` in the library.
- Saving the PDF writes the latest **successful** build only, to `<translation folder>/<main stem>.pdf`, without a dialog; a compile never writes it by itself.
- A pair project is named after the folder the user chose; reopening the same translation folder keeps its name.
- Old `project.json` files must read unchanged: every new field has a serde default.
- Tauri commands are thin; logic in `paperz-core` / `paperz-pipeline`. New Rust types reaching the UI go into `Api` in `xtask/src/main.rs`, then `cargo run -p xtask -- gen-schema` and `cd ui && pnpm gen-types`.
- Every user-visible string in `ui/src/locales/vi.json` and `en.json`; colours from `styles.css` tokens only; state shown by shape, not colour alone.
- No network calls. No new dependencies.
- Errors from the guard reach the UI as the code `read_only`.
- Before each commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, the touched crates' tests; for UI tasks `pnpm lint`, `pnpm typecheck`, `pnpm test`. This branch has no llama code: no `LIBCLANG_PATH` needed.

## Review Focus

1. **Same-folder pair** (`paper/x_en.tex` beside `paper/x_vi.tex`, one PDF each): renaming, deleting or saving over `x_en.tex` or `x_en.pdf` from the file tree must fail with `read_only`, and the tree marks them read only. Test in Task 2.
2. **Original moved or deleted after opening:** the project still opens, the original view says the file is missing and offers to choose it again; nothing panics. Test in Task 5 (`disk_original_missing_is_an_error_not_a_panic`) and Task 11.
3. **Save PDF after a failed compile:** with a preview from an earlier good compile and a failed last compile, the button is not offered; the command itself refuses when there is no preview. Tests in Task 6 and Task 11.
4. **Headings that repeat** ("Exercises" under every part): section linking takes the n-th bookmark of that title, in order, not always the first. Test in Task 12.
5. **A folder with many `.tex` files** (a thesis with chapters, a `figures/` of standalone TikZ files): only files with `\documentclass` count, at most 20 candidates are listed, and scanning never descends more than one level. Test in Task 3.

---

### Task 1: Disk original in `ProjectMeta`, and naming a folder project

**Files:**
- Modify: `crates/core/src/projects.rs` (`OriginalPdf`, `ProjectMeta`, `Projects::open_folder`, new `Projects::set_disk_original`)
- Modify: every caller of `open_folder` (`crates/pipeline/src/projects.rs:77`, `crates/core/tests/projects.rs`)
- Regenerate `schema/api.schema.json` and `ui/src/api/generated.ts` (`ProjectMeta` is already in `Api`; `DiskOriginal` comes with it)
- Test: `crates/core/tests/projects.rs`

**Interfaces:**
- Produces:
  - `pub enum OriginalPdf { Paper, Compiled, Disk }` (`Disk`: the original is a `.tex` on the machine, see `ProjectMeta::disk_original`).
  - `pub struct DiskOriginal { pub tex: String, pub pdf: Option<String> }` — absolute paths, `Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq`.
  - `ProjectMeta { …, #[serde(default, skip_serializing_if = "Option::is_none")] pub disk_original: Option<DiskOriginal>, #[serde(default)] pub use_existing_pdf: bool }`.
  - `Projects::open_folder(&self, folder: &Path, main_file: &str, engine: Engine, name: Option<&str>) -> Result<ProjectMeta, ProjectError>` — `name` used only when the project is created; `None` keeps today's folder-name behaviour.
  - `Projects::set_disk_original(&self, id: &str, original: Option<DiskOriginal>, use_existing_pdf: bool) -> Result<ProjectMeta, ProjectError>` — sets `original_pdf` to `Some(Disk)` with an original, clears it (only if it was `Disk`) without; saves; returns the new meta.

- [ ] **Step 1: Write the failing tests** in `crates/core/tests/projects.rs`:
  - `open_folder_takes_the_given_name`: `open_folder(&mine, "main.tex", PdfLatex, Some("LLM_Foundations"))` → `meta.name == "LLM_Foundations"`, `meta.id == "llm-foundations"`; opening again with `Some("Other")` keeps `"LLM_Foundations"`.
  - `a_disk_original_is_kept_in_project_json`: after `set_disk_original(id, Some(DiskOriginal { tex: <abs>, pdf: Some(<abs>) }), true)`, `projects.meta(id)` has `original_pdf == Some(OriginalPdf::Disk)`, the same `disk_original`, `use_existing_pdf == true`; `set_disk_original(id, None, false)` clears both.
  - `old_project_json_reads_without_the_new_fields`: write a `project.json` without `disk_original`/`use_existing_pdf` by hand; `meta()` gives `None` / `false`.
- [ ] **Step 2: Run** `cargo test -p paperz-core --test projects` — Expected: FAIL (no `name` argument, no `DiskOriginal`).
- [ ] **Step 3: Implement** the types and methods above; update callers to pass `None`.
- [ ] **Step 4: Run** `cargo test -p paperz-core --test projects` and `cargo test -p paperz-pipeline --test projects` — Expected: PASS.
- [ ] **Step 5: Regenerate** `cargo run -p xtask -- gen-schema` then `cd ui && pnpm gen-types`; `pnpm typecheck` passes (the UI's `ProjectMeta` fixtures in tests gain `use_existing_pdf: false` where typecheck asks).
- [ ] **Step 6: Commit** `feat(core): a folder project can carry an original on disk and a given name`

### Task 2: The original's files are read only

**Files:**
- Modify: `crates/core/src/projects.rs` (`ProjectError::ReadOnly`, `FileEntry::read_only`, guard in `write_text`, `create_file`, `create_dir`, `rename`, `delete`, `import_file`, `tree`)
- Modify: `src-tauri/src/commands.rs` (`project_error`: `ReadOnly` → `"read_only"`, plus its unit test)
- Modify: `xtask` regen + `pnpm gen-types` (`FileEntry.read_only`)
- Test: `crates/core/tests/projects.rs`

**Interfaces:**
- Consumes: `DiskOriginal`, `ProjectMeta::disk_original` (Task 1).
- Produces:
  - `ProjectError::ReadOnly(String)` (`"{0:?} belongs to the original and is read only"`).
  - `FileEntry { …, #[serde(default)] pub read_only: bool }`.
  - Protected set of a meta: the original's `tex` and `pdf` files; and, when the original's `tex` is in a folder of its own strictly inside the project folder, that whole folder. Paths compared after `canonicalize`, case-insensitively on Windows.

- [ ] **Step 1: Write the failing tests** (a temp folder `paper/` with `x_vi.tex`, `x_en.tex`, `x_en.pdf`, and a second layout `paper/main.tex` + `paper/en/main.tex`):
  - `the_original_files_cannot_be_written`: with the original `x_en.tex`/`x_en.pdf` attached, each of `write_text("x_en.tex")`, `rename("x_en.tex", "y.tex")`, `rename("x_vi.tex", "x_en.tex")`, `delete("x_en.pdf")`, `create_file("x_en.pdf")` returns `Err(ProjectError::ReadOnly(_))`, and the files are unchanged.
  - `the_original_folder_inside_the_project_is_read_only`: with `en/main.tex` attached, `create_file("en/new.tex")`, `delete("en")`, `import_file(id, <file>, "en")` → `ReadOnly`; `write_text("main.tex", …)` still works.
  - `tree_marks_the_original_read_only`: `tree(id)` has `read_only == true` for `x_en.tex`, `x_en.pdf` (and `en`, `en/main.tex` in the second layout), `false` elsewhere.
  - `without_an_original_nothing_is_read_only`: a plain folder project writes as before.
- [ ] **Step 2: Run** `cargo test -p paperz-core --test projects` — Expected: FAIL.
- [ ] **Step 3: Implement** `fn protected(&self, meta: &ProjectMeta) -> Vec<PathBuf>` and a check after `resolve` in each write method (for `rename`, both ends; for `delete` of a folder, also refuse when it contains a protected path).
- [ ] **Step 4: Run** the core tests and `cargo test -p paperz` (src-tauri unit tests) — Expected: PASS.
- [ ] **Step 5: Regenerate** schema and types; `pnpm typecheck`.
- [ ] **Step 6: Commit** `feat(core): an original's files are read only in its pair project`

### Task 3: Scanning a folder for an original and a translation

**Files:**
- Create: `crates/pipeline/src/folders.rs` (exported as `paperz_pipeline::folders`)
- Modify: `crates/pipeline/src/lib.rs` (`pub mod folders;`), `crates/pipeline/src/projects.rs` (make `is_root_file` `pub(crate)`)
- Modify: `xtask/src/main.rs` (`Api` gains `folder_scan: FolderScan`)
- Test: `crates/pipeline/tests/folders.rs`

**Interfaces:**
- Produces:
  - `pub enum TexLanguage { En, Vi }` (`snake_case`).
  - `pub struct TexCandidate { pub path: String, pub has_pdf: bool, pub language: Option<TexLanguage> }` — `path` relative to the scanned folder with `/`; `has_pdf`: `<stem>.pdf` beside it.
  - `pub struct FolderScan { pub folder: String, pub name: String, pub candidates: Vec<TexCandidate>, pub original: Option<usize>, pub translation: Option<usize> }` — `folder` absolute; `name` its last component; indices into `candidates`.
  - `pub fn scan_folder(folder: &Path) -> Result<FolderScan, ProjectError>`.
- Rules (from the spec, values pinned here):
  - Candidates: `.tex` files with `is_root_file` in `folder` and its direct subfolders only; skip names starting with `.`; read at most 200 `.tex` files; keep at most 20 candidates (sorted: `folder` itself first, then by path).
  - Language by name first: a path component equal to `en`/`vi` (case-insensitive) or a file stem ending in `_en`, `-en`, `.en`, `_vi`, `-vi`, `.vi`. Otherwise by text: `Vi` when the uncommented body has at least 20 of the letters `ăâđêôơư` plus the precomposed tone-marked vowels (`ạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ`, either case); else `En` when it has none; else `None`.
  - `original`/`translation` are set only when exactly one candidate is `En` and exactly one is `Vi`; otherwise both `None` (the UI asks).

- [ ] **Step 1: Write the failing tests** in `crates/pipeline/tests/folders.rs` (temp folders):
  - `en_and_vi_subfolders_pair_by_name`: `EN/a_en.tex` + `EN/a_en.pdf`, `VI/a_vi.tex` → two candidates, `original` → `EN/a_en.tex` (`has_pdf: true`), `translation` → `VI/a_vi.tex`, `name == <folder name>`.
  - `files_side_by_side_pair_by_name`: `x_en.tex`, `x-vi.tex` in one folder.
  - `without_names_the_vietnamese_text_decides`: `a/main.tex` (English body), `b/main.tex` (a Vietnamese paragraph) → paired.
  - `one_main_file_is_not_a_pair`: one candidate, both indices `None`.
  - `chapters_and_drawings_are_not_candidates`: files without `\documentclass` and a `figures/` subfolder two levels down are not listed.
  - `at_most_twenty_candidates`: 25 main files → 20 listed.
  - `a_missing_folder_is_not_found`: `Err(ProjectError::NotFound(_))`.
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test folders` — Expected: FAIL.
- [ ] **Step 3: Implement** `scan_folder` per the rules.
- [ ] **Step 4: Run** the test — Expected: PASS.
- [ ] **Step 5: Regenerate** schema and types.
- [ ] **Step 6: Commit** `feat(pipeline): find an original and its translation in a folder`

### Task 4: Opening a folder as a project

**Files:**
- Modify: `crates/pipeline/src/folders.rs`
- Modify: `xtask/src/main.rs` (`Api` gains `folder_choice: FolderChoice`)
- Test: `crates/pipeline/tests/folders.rs`

**Interfaces:**
- Consumes: `Projects::open_folder(.., name)`, `Projects::set_disk_original` (Task 1); `engine_of` (make it `pub(crate)` in `projects.rs`); `OpenedTex`.
- Produces:
  - `pub struct FolderChoice { pub translation: String, pub original: Option<String>, pub use_existing_pdf: bool }` — paths relative to the scanned folder (`Deserialize, JsonSchema`).
  - `pub fn open_folder_project(projects: &Projects, folder: &Path, choice: &FolderChoice) -> Result<OpenedTex, ProjectError>`:
    - project folder = the translation's parent; main file = its file name; engine = `engine_of` its text;
    - with an original: `name = Some(<scanned folder's name>)`, then `set_disk_original(Some(DiskOriginal { tex, pdf: <stem>.pdf if it exists }), use_existing_pdf)`;
    - without: `name = None`, `set_disk_original(None, use_existing_pdf)`;
    - `OpenedTex.file` = the main file.
  - Refuses (`InvalidPath`) an original equal to the translation.

- [ ] **Step 1: Write the failing tests:**
  - `a_pair_opens_as_the_translation_folder_with_the_original`: `EN/`, `VI/` layout → `project.folder` ends with `VI`, `main_file == "a_vi.tex"`, `name == <scanned folder's name>`, `disk_original.tex` ends with `EN/a_en.tex` (absolute), `disk_original.pdf` set, `original_pdf == Some(Disk)`, `use_existing_pdf` as chosen.
  - `a_single_file_opens_as_today`: `FolderChoice { translation: "main.tex", original: None, use_existing_pdf: true }` → name = folder name, no original.
  - `opening_again_keeps_the_project_and_updates_the_original`: second open with another original → same `id`, same name, new `disk_original`.
  - `the_same_file_on_both_sides_is_refused`.
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test folders` — Expected: FAIL.
- [ ] **Step 3: Implement** `open_folder_project`.
- [ ] **Step 4: Run** — Expected: PASS.
- [ ] **Step 5: Regenerate** schema and types.
- [ ] **Step 6: Commit** `feat(pipeline): open a folder as a project, with its original`

### Task 5: The original's PDF for a disk original

**Files:**
- Modify: `crates/pipeline/src/original.rs` (`original_pdf` handles `OriginalPdf::Disk`; new `rebuild_original`; new `sync_original`)
- Test: `crates/pipeline/tests/folders.rs` (no TeX needed except the `#[ignore]` one)

**Interfaces:**
- Consumes: `ProjectMeta::{disk_original, use_existing_pdf}` (Task 1); `tex::compile`, `tex::synctex::view`.
- Produces:
  - `original_pdf(library, projects, tex, id, timeout)` (signature unchanged): for `Disk`:
    1. `use_existing_pdf` and `disk_original.pdf` is a file → its bytes;
    2. else the build in `.paperz/disk-original/` (lasting: not deleted after the build, `.synctex.gz` kept) when its stamp is current → `<stem>.pdf` there;
    3. else copy the original's folder into `.paperz/disk-original/src/` and compile there (engine by `engine_of`, output in `.paperz/disk-original/`), write the stamp, return the PDF.
  - Stamp: `.paperz/disk-original/stamp.json` = newest modification time and total size of the `.tex`, `.bib`, `.sty`, `.cls`, `.bst` files under the original's folder (at most 2000 files).
  - Errors: original `.tex` missing → `OriginalError::OriginalMissing(String)` (new variant; command code `original_missing`).
  - `pub async fn rebuild_original(projects, tex, id, timeout) -> Result<Vec<u8>, OriginalError>` — deletes the stamp, then as above (never returns the on-disk PDF).
  - `pub async fn sync_original(projects, tex, id, line: u32) -> Result<Option<PdfSpot>, OriginalError>` — `synctex::view` over the lasting build (the original's main file, `line`), or over `<pdf>.synctex.gz` beside the disk PDF when that is what is shown; `Ok(None)` when neither exists.

- [ ] **Step 1: Write the failing tests:**
  - `an_existing_original_pdf_is_used_as_it_is`: disk PDF bytes returned with `tex: None` (no TeX needed).
  - `disk_original_missing_is_an_error_not_a_panic`: original `.tex` deleted → `Err(OriginalError::OriginalMissing(_))`.
  - `without_tex_a_build_is_no_tex`: `use_existing_pdf: false`, `tex: None` → `Err(NoTex)`.
  - `#[ignore] the_original_is_built_outside_its_folder` (real TeX): after `original_pdf`, the original's folder has no new files; `.paperz/disk-original/` holds the PDF and `.synctex.gz`; touching the `.tex` makes the next call rebuild (stamp changes).
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test folders` — Expected: FAIL.
- [ ] **Step 3: Implement** the `Disk` branch, `rebuild_original`, `sync_original`.
- [ ] **Step 4: Run** the tests, and the ignored one once with MiKTeX: `cargo test -p paperz-pipeline --test folders -- --ignored`.
- [ ] **Step 5: Commit** `feat(pipeline): build and show the original of a pair outside its folder`

### Task 6: The translation's own PDF, and saving the PDF into the folder

**Files:**
- Modify: `crates/core/src/projects.rs` (`existing_pdf`, `save_pdf_to_folder`)
- Test: `crates/core/tests/projects.rs`

**Interfaces:**
- Produces:
  - `Projects::existing_pdf(&self, id: &str) -> Result<Option<Vec<u8>>, ProjectError>` — for a folder project with `use_existing_pdf`, `<folder>/<main stem>.pdf` if it is a file; `None` otherwise.
  - `Projects::save_pdf_to_folder(&self, id: &str) -> Result<String, ProjectError>` — copies the preview over `<folder>/<main stem>.pdf` atomically (temp file in that folder, then rename); returns the written path relative to the folder. `NotFound(PREVIEW)` without a preview; `InvalidPath` for a project not on disk; `ReadOnly` when that path is protected.

- [ ] **Step 1: Write the failing tests:**
  - `the_folder_pdf_shows_until_the_first_compile`: `use_existing_pdf: true` with `main.pdf` present → bytes; `false` → `None`.
  - `saving_writes_the_preview_over_the_folder_pdf`: after `save_preview`, `save_pdf_to_folder` returns `"main.pdf"` and the folder's `main.pdf` equals the preview; no other file appears in the folder.
  - `saving_without_a_preview_is_refused`: `Err(NotFound(_))`, folder unchanged.
  - `saving_a_library_project_is_refused`: `Err(InvalidPath(_))`.
- [ ] **Step 2: Run** `cargo test -p paperz-core --test projects` — Expected: FAIL.
- [ ] **Step 3: Implement** both methods.
- [ ] **Step 4: Run** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(core): show a folder's own PDF and save the build over it`

### Task 7: Tauri commands and UI API

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/main.rs` (register), `ui/src/api/commands.ts`
- Test: `src-tauri/src/commands.rs` unit tests (error codes), `ui/src/api` typecheck

**Interfaces:**
- Consumes: Tasks 3–6.
- Produces (commands → TS wrappers):
  - `scan_folder(path: String) -> FolderScan` → `scanFolder(path: string): Promise<FolderScan>`
  - `open_folder_project(path: String, choice: FolderChoice) -> OpenedTex` → `openFolderProject(path: string, choice: FolderChoice): Promise<OpenedTex>`
  - `project_existing_pdf(project_id) -> Response (bytes) | empty` → `projectExistingPdf(projectId: string): Promise<Uint8Array | null>`
  - `save_pdf_to_folder(project_id) -> String` → `savePdfToFolder(projectId: string): Promise<string>`
  - `rebuild_project_original(project_id) -> Response` → `rebuildProjectOriginal(projectId: string): Promise<Uint8Array>` (same `compiles` slot `original:{id}` as `project_original`)
  - `sync_project_original(project_id, line: u32) -> Option<PdfSpot>` → `syncProjectOriginal(projectId: string, line: number): Promise<PdfSpot | null>`
  - `pickFolder(): Promise<string | null>` (Tauri dialog `open({ directory: true })`).
  - Codes: `read_only` (Task 2), `original_missing` (Task 5), others as `project_error`/`original_error` already map.

- [ ] **Step 1: Write the failing test** `original_errors_become_codes` gains `OriginalMissing` → `"original_missing"`; `project_errors_become_codes` gains `ReadOnly` → `"read_only"`.
- [ ] **Step 2: Run** `cargo test -p paperz` — Expected: FAIL.
- [ ] **Step 3: Implement** the commands (each validates and calls one pipeline/core function) and the TS wrappers with doc comments naming their reject codes.
- [ ] **Step 4: Run** `cargo test -p paperz`, `cargo clippy --workspace --all-targets -- -D warnings`, `cd ui && pnpm typecheck` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(app): commands to scan, open and save paired folders`

### Task 8: Outline of every heading level, as a tree

**Files:**
- Modify: `ui/src/write/outline.ts`
- Test: `ui/src/write/outline.test.ts`

**Interfaces:**
- Produces:
  - `OutlineItem { level: 0 | 1 | 2 | 3 | 4 | 5; title: string; line: number; label: string | null }` — levels: `part` 0, `chapter` 1, `section` 2, `subsection` 3, `subsubsection` 4, `paragraph` 5. `label`: the `\label{…}` on the heading's line or the next non-empty line, else `null`.
  - `outline(text: string): OutlineItem[]` (starred and short-title forms, comments skipped, as today).
  - `currentHeading(items: OutlineItem[], line: number): number | null` — index of the last heading at or before `line`.
  - `childrenEnd(items: OutlineItem[], index: number): number` — index after the last descendant (for folding).
- Callers relying on the old 1–3 levels (`ProjectFiles.tsx` indentation) are updated in Task 9.

- [ ] **Step 1: Write the failing tests:** `\part{Basics}` → level 0; `\paragraph{Note}` → level 5; `\section{A}\label{sec:a}` and a label on the next line both give `label: "sec:a"`; `currentHeading` at a line inside the second section gives 1; `childrenEnd` of a part spans its sections; existing tests keep passing with levels shifted (+1).
- [ ] **Step 2: Run** `cd ui && pnpm test outline` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(ui): the .tex outline reads parts to paragraphs, with labels`

### Task 9: The outline pane in the Files panel

**Files:**
- Modify: `ui/src/shell/ResizeHandle.tsx` (prop `orientation?: "vertical" | "horizontal"`, default `"vertical"`; horizontal: `aria-orientation="horizontal"`, ↑/↓ keys, pointer `clientY`)
- Create: `ui/src/write/OutlinePane.tsx`
- Modify: `ui/src/write/ProjectFiles.tsx` (tree and `OutlinePane` stacked with a horizontal `ResizeHandle`), `ui/src/App.tsx` (pass the cursor line from `onCursor`), `ui/src/styles.css`, locales
- Test: `ui/src/shell/ResizeHandle.test.tsx`, `ui/src/write/OutlinePane.test.tsx`, `ui/src/write/ProjectFiles.test.tsx`

**Interfaces:**
- Consumes: `OutlineItem`, `currentHeading`, `childrenEnd` (Task 8); `LatexEditor`'s `onCursor` (exists).
- Produces:
  - `OutlinePane({ items: OutlineItem[]; cursorLine: number | null; onGoto: (line: number, index: number) => void })` — foldable rows (a heading with children has a fold button; folded state per heading title+line kept in component state), the current heading marked with `aria-current="location"` and an outline mark (shape), indented by level.
  - Split height stored in `localStorage` key `paperz.filesOutlineSplit` (fraction 0.15–0.85, default 0.5); a collapse button on the pane's title row stores `paperz.filesOutlineCollapsed`.
  - `onGoto` passes the heading index too, for Task 12.

- [ ] **Step 1: Write the failing tests:**
  - ResizeHandle: horizontal orientation reports `aria-orientation="horizontal"`, ArrowDown/ArrowUp change the value by `step`, ArrowLeft does nothing.
  - OutlinePane: renders a part with two sections; clicking a section calls `onGoto(line, index)`; folding the part hides its sections; `cursorLine` inside section 2 marks it `aria-current`.
  - ProjectFiles: with an outline, both panes render with a separator between them; the stored split is read from `localStorage`; collapsing hides the list and is remembered.
- [ ] **Step 2: Run** `cd ui && pnpm test ResizeHandle OutlinePane ProjectFiles` — Expected: FAIL.
- [ ] **Step 3: Implement**; strings `files.outline`, `files.outlineCollapse`, `files.outlineExpand`, `files.outlineFold`, `files.outlineUnfold`, `files.outlineResize` in `vi` and `en`.
- [ ] **Step 4: Run** `pnpm lint && pnpm typecheck && pnpm test` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(ui): the outline is its own resizable pane under the files`

### Task 10: Open folder… and the confirm step

**Files:**
- Create: `ui/src/write/OpenFolder.tsx`
- Modify: `ui/src/App.tsx` (screen `"openFolder"`, entry points), `ui/src/read/LibraryPanel.tsx` (the Projects heading's folder button becomes a small menu: **Mở file .tex…**, **Mở folder…**; a project with `disk_original` shows a pair mark (an `EN → VI` text badge, `projects.pairMark`) in its row, and Ctrl+P's project rows show the same), the blank Write screen (a second button **Mở folder…**), `ui/src/styles.css`, locales
- Test: `ui/src/write/OpenFolder.test.tsx`, `ui/src/read/LibraryPanel.test.tsx`

**Interfaces:**
- Consumes: `pickFolder`, `scanFolder`, `openFolderProject` (Task 7); `openedTex` in `App.tsx` (exists).
- Produces: `OpenFolder({ scan: FolderScan; onOpen: (choice: FolderChoice) => Promise<void>; onCancel: () => void })`:
  - two pickers **Bản gốc** / **Bản dịch** over `scan.candidates`, preset from `scan.original`/`scan.translation`, a swap button;
  - **Dùng PDF có sẵn** checkbox, on by default, shown only when a chosen candidate `has_pdf`;
  - **Mở** disabled until both are chosen and differ;
  - a candidate list longer than 2 with no guess asks for both.
- Flow in `App.tsx`: pick → scan → if `candidates.length === 1`, `openFolderProject(path, { translation, original: null, use_existing_pdf: candidates[0].has_pdf })` directly; if 0, a notice (`openFolder.none`); else the `OpenFolder` screen; errors through the existing `texErrorText`.

- [ ] **Step 1: Write the failing tests:**
  - preset pair shows `EN/a_en.tex` as Bản gốc and `VI/a_vi.tex` as Bản dịch; swap exchanges them; **Mở** calls `onOpen({ translation: "VI/a_vi.tex", original: "EN/a_en.tex", use_existing_pdf: true })`.
  - no guess with three candidates: **Mở** disabled until both chosen; choosing the same file twice keeps it disabled.
  - no PDF anywhere: the checkbox is not shown and `use_existing_pdf: false` is sent.
  - LibraryPanel: the folder button opens a menu with both actions; **Mở folder…** calls `onOpenFolder`; a project with `disk_original` shows the pair mark, one without does not.
- [ ] **Step 2: Run** `pnpm test OpenFolder LibraryPanel` — Expected: FAIL.
- [ ] **Step 3: Implement**; strings `openFolder.title`, `openFolder.original`, `openFolder.translation`, `openFolder.swap`, `openFolder.useExisting`, `openFolder.open`, `openFolder.none`, `projects.openFolder`, `projects.pairMark` in `vi` and `en`.
- [ ] **Step 4: Run** `pnpm lint && pnpm typecheck && pnpm test` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(ui): open a folder, with a step to confirm the original and the translation`

### Task 11: The pair in the PDF pane

**Files:**
- Modify: `ui/src/write/PdfPane.tsx`, `ui/src/write/PdfViews.tsx`, `ui/src/App.tsx` (api wiring), locales, `ui/src/styles.css`
- Test: `ui/src/write/PdfPane.test.tsx`, `ui/src/write/PdfViews.test.tsx` (create if absent)

**Interfaces:**
- Consumes: `projectExistingPdf`, `savePdfToFolder`, `rebuildProjectOriginal` (Task 7); `project.disk_original`, `project.use_existing_pdf`.
- Produces:
  - `PdfPane` api gains `existing(projectId): Promise<Uint8Array | null>`, `saveToFolder(projectId): Promise<string>`, `rebuildOriginal(projectId): Promise<Uint8Array>`.
  - Translated side: while `preview` is `null` and `use_existing_pdf`, show `existing` bytes with a status note `pdf.existing` ("PDF có sẵn, chưa biên dịch").
  - Original side for `disk_original`: as for papers (`api.original`), plus a toolbar action **Biên dịch lại bản gốc** (`rebuildOriginal`); code `original_missing` shows `compare.originalMissing` with a **Chọn lại…** button that runs the open-folder flow for the scanned parent.
  - `PdfViews` prop `pageLinked: boolean` — `false` for a disk original: the link toggle is hidden and the two sides never scroll together.
  - **Lưu vào thư mục** in the save menu for a folder project, enabled only when `run.status === "done"` and `run.result.status === "ok"` with a PDF; on success a short note with the written file name; the existing save choices stay.

- [ ] **Step 1: Write the failing tests:**
  - with `use_existing_pdf` and no preview, the existing PDF's bytes are shown with the note; after a compile result, the preview is shown.
  - a disk original: `PdfViews` gets `pageLinked={false}` and the link toggle is absent.
  - save menu: **Lưu vào thư mục** disabled after a failed compile even with an older preview; enabled after an ok compile; clicking calls `saveToFolder`.
  - `original_missing` shows the missing note and **Chọn lại…**.
- [ ] **Step 2: Run** `pnpm test PdfPane PdfViews` — Expected: FAIL.
- [ ] **Step 3: Implement**; strings `pdf.existing`, `compare.originalMissing`, `compare.chooseAgain`, `compare.rebuildOriginal`, `save.toFolder`, `save.toFolderDone` in `vi` and `en`.
- [ ] **Step 4: Run** `pnpm lint && pnpm typecheck && pnpm test` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(ui): a pair's original beside its translation, and saving into the folder`

### Task 12: Section linking

**Files:**
- Create: `ui/src/write/sectionLink.ts`
- Modify: `ui/src/write/PdfView.tsx` (`PdfPages` prop `jump`), `ui/src/write/PdfViews.tsx` (pass `originalJump` to the original side), `ui/src/App.tsx` (on outline click: compute the target, read the original `.tex`, call bookmark or SyncTeX), `ui/src/api/commands.ts` (`readOriginalTex(projectId): Promise<string>` over a new thin command `read_project_original_tex` that reads `disk_original.tex`, max size as `read_text`)
- Test: `ui/src/write/sectionLink.test.ts`, `ui/src/write/PdfView.test.tsx`

**Interfaces:**
- Consumes: `OutlineItem` (Task 8), `OutlinePane.onGoto(line, index)` (Task 9), `syncProjectOriginal` (Task 7), `PdfOutlineItem` (`pdfjs.ts`).
- Produces:
  - `matchSections(translation: OutlineItem[], original: OutlineItem[]): (number | null)[]` — for each translation heading, the index of its original heading: same `label` first; the rest matched in order within the same level between matched neighbours; `null` when none.
  - `normalTitle(s: string): string` — TeX commands and braces removed, whitespace collapsed, lower case.
  - `findBookmark(outline: PdfOutlineItem[], originalItems: OutlineItem[], index: number): PdfOutlineItem | null` — flattens the bookmarks in order; among bookmarks whose `normalTitle` equals that of `originalItems[index]`, takes the k-th, where k counts earlier `originalItems` with the same normalized title.
  - `PdfPages` prop `jump?: { title: string; nth: number; seq: number } | null` — resolves through its loaded outline as an outline click does (same `follow`), only when `seq` changes; reports `onJumpMissed?: () => void` when no bookmark matches.
  - App: on outline click with a disk original shown: `matchSections` → index → `jump`; on `onJumpMissed`, `syncProjectOriginal(id, originalItems[index].line)` → show the spot (`target`); if `null`, a short note `compare.sectionNotFound`.

- [ ] **Step 1: Write the failing tests:**
  - `matchSections`: labels win over order; an extra section in the translation leaves the next ones matched by order; different levels never match.
  - `findBookmark` with three "Exercises" headings picks the second bookmark for the second one (Review Focus 4); TeX markup in a title (`\emph{Attention}`) matches the bookmark "Attention".
  - `PdfPages` with a `jump` whose title is in the outline scrolls to its destination (spy on `follow`/`goTo`); an unknown title calls `onJumpMissed`.
- [ ] **Step 2: Run** `pnpm test sectionLink PdfView` — Expected: FAIL.
- [ ] **Step 3: Implement**; string `compare.sectionNotFound` in `vi` and `en`; the Rust command with a test that it refuses a project without a disk original (`invalid_path`).
- [ ] **Step 4: Run** `pnpm lint && pnpm typecheck && pnpm test`, `cargo test -p paperz` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(ui): a heading of the translation moves the original to its section`

### Task 13: Docs and the whole check

**Files:**
- Modify: `architecture.md` (§6.3a pipeline `folders`, §6.1 core projects: disk original and read-only guard, §6.6 UI: outline pane, open folder, section linking), `AGENTS.md` (nothing unless a command was added), `README.md` (features line for 0.1.5), local `update.md` § "Built, not merged yet / For 0.1.5"
- Test: the full suite

- [ ] **Step 1: Update the docs** as listed; no new network place, no new dependency.
- [ ] **Step 2: Run everything:** `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo run -p xtask -- gen-schema --check`; `cd ui && pnpm lint && pnpm typecheck && pnpm test && pnpm gen-types:check`. Expected: all pass.
- [ ] **Step 3: Manual check with the maintainer's folder layout** (a copy in the scratchpad, never the real folder): open `LLM_Foundations`, confirm EN/VI, see both PDFs, click a `\section` in the outline, compile the VI side, save into the folder, check the EN copy is untouched (`git diff --no-index` or hashes).
- [ ] **Step 4: Commit** `docs: paired folders and the outline pane`
