# LaTeX project from a paper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** "Tạo bản LaTeX" turns a translated paper into a LaTeX project that compiles (spec §8 step 8).

**Architecture:** `paperz-core::export::latex` renders a `Document` and its translations as
`main.tex` plus the list of figure files to copy (no file access, no fonts). `paperz-pipeline::
projects::project_from_paper` creates the project, installs the bundled fonts for XeLaTeX,
copies the figures from the paper's `assets/`, writes `main.tex`, and removes the half-made
project if a step fails. A thin Tauri command; the New project screen gains "from this paper".

**Tech Stack:** Rust, insta snapshots, React.

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.5, §6.

## Global Constraints

- Paper text is untrusted: escaped (`\ { } $ & # ^ _ % ~`). Placeholder values are written raw
  only where they came from the paper's own LaTeX (math, equations); citations are rebuilt as
  `\cite{keys}`, cross-references as their label in brackets (the generated paper has no
  labels), URLs through `\url` only when every character is safe, inline code unescaped then
  escaped into `\texttt`.
- Vietnamese and bilingual: XeLaTeX with the bundled Noto Serif (`FONTSPEC_PREAMBLE`). English:
  pdfLaTeX with T1 + Latin Modern, but XeLaTeX for PDF imports (their math holds Unicode
  symbols pdfLaTeX rejects).
- Markers: `% CHƯA DỊCH` before an untranslated unit in a Vietnamese/bilingual project,
  `% CẦN XEM LẠI` before a `needs_review` translation (which is used).
- Bibliography as `thebibliography`; no BibTeX run.

## Review Focus

- Every special character in titles, authors, paragraphs, captions, table cells, references.
- `align`-like equations stored with their environment are written as they are, not inside
  `\[ \]`.
- A figure whose asset is missing, EPS or SVG is not `\includegraphics`ed (a framed note).
- Two assets with the same file name in different folders get different names in `figures/`.
- A failure after the project folder was made leaves no half project behind.

---

### Task 1: core generator

**Files:** `crates/core/src/export/latex.rs` (new, `pub mod latex;` in `export.rs`),
`crates/core/src/projects.rs` (`ProjectMeta.source_language`, `Projects::remove`),
`crates/core/tests/export_latex.rs`, snapshots.

**Produces:**
- `LatexOptions { language: ExportLanguage, font_preamble: String, names: LatexNames }`,
  `LatexNames { abstract_name, references, figure, table }` with `LatexNames::vietnamese()`.
- `LatexExport { main_tex: String, figures: Vec<FigureFile { asset, file }>, untranslated }`
- `fn latex(doc, translations, options, has_asset: impl Fn(&str) -> bool) -> LatexExport`
- `fn escape(text: &str) -> String` (pub, tested on every special character)

Tests: `escapes_every_special_character`, `placeholders_restore_safely`, `markers_for_untranslated_and_review`,
`environment_equations_stay_as_they_are`, `figures_get_unique_names_and_missing_ones_a_note`,
`tables_become_booktabs`, snapshots `latex_import_{vietnamese,bilingual,english}` (fixture
`synthetic-short` with a few translations) and `pdf_import_vietnamese` (hand-built PDF-like document).

### Task 2: pipeline + command

`project_from_paper(library, projects, doc_id, name, language) -> Result<FromPaper, FromPaperError>`
with `FromPaper { project: ProjectMeta, untranslated: usize }`. Tests with a temp library: files
written, figures copied, fonts only for XeLaTeX, `source_doc` set, nothing left on failure (unknown
doc). `#[ignore]` test compiles a generated project with real TeX. Command
`new_project_from_paper(doc_id, name, language)`; `xtask` gains `from_paper`.

### Task 3: UI

- Read mode top bar: "Tạo bản LaTeX" button (disabled without an open paper) → New project
  screen with the paper preselected.
- New project: "Bắt đầu từ" empty / this paper (only when a paper is open), language
  (Tiếng Việt / Song ngữ / Tiếng Anh; engine is then chosen by the app), name (default the
  paper's title). Creating opens the project at `main.tex`.

### Task 4: docs and full check

Decisions open to correction: refs print as `[label]`; bilingual originals in small italics under
the translation; the title is not translated (the schema has no title unit).
