# Rosettex items 1, 2, 3, 5 and 4b

Source: the "Reference: rosettex" section of `handoff.md`. User decision (2026-12-16): build
items 1–5, of item 4 only 4b (translate the paper's own `.tex` in place). Order: 5 → 3 → 4b → 1 → 2,
one stacked branch per item, committed when fmt/clippy/tests pass.

## 5. Guard for untrusted TeX (`pipeline::tex::guard`)
- `check_text(file, text)` / `check_dir(dir)`: comments stripped, then refuse
  - Lua: `\directlua`, `\latelua`, `\luaexec`, `\luadirect`, `\begin{luacode}`, `luacode*`;
  - paths that are absolute (`/x`, `\x`, `C:`) or have a `..` part in `\input`, `\include`,
    `\InputIfFileExists`, `\includegraphics`, `\includepdf`, `\lstinputlisting`,
    `\verbatiminput`, `\bibliography`, `\addbibresource`, `\import`/`\subimport`,
    `\graphicspath`, `\usepackage`, `\documentclass`, `\openin`, `\openout`.
- Second wall: TeX Live gets `openin_any=p` / `openout_any=p` for untrusted compiles;
  shell escape is already off for both distributions.
- `ProjectMeta.untrusted` (serde default `false`): set for projects made from a paper's
  source. `compile_project` runs the guard first for those and refuses with the findings.

## 3. Bisect (`pipeline::tex::bisect`)
- `find_culprits(n, max, probe)`: `probe(reverted)` builds with the units in `reverted`
  kept in the source language and says whether it compiled. Prefix search: the smallest
  `k` such that translating units `0..k` (minus culprits found) fails names unit `k-1`;
  repeat until the build passes or `max` (5) culprits. Probes compile one engine pass
  (`CompileRequest.single_pass`).

## 4b. Translate the paper's own `.tex` in place
- No stored source map: `core::latex::inplace` re-reads the paper's source at build time.
  It masks comments / `\iffalse` / `comment` (same offsets), walks the document body of
  the main file and the files it `\input`s, and cuts the same units the importer makes:
  paragraphs, section headings, captions (sub-figure captions with their `(a)` prefix),
  footnotes inside a paragraph. Each unit is expanded with the paper's macros and
  converted with the importer's `Inline`, which also records each placeholder's raw TeX
  and the commands it dropped that must survive (`\label`, `\index`, `\vspace`, `\noindent`…).
- Units are matched to Document units by text (placeholder IDs ignored, in order). A unit
  is rewritten only when it matched, has a translation that passes `placeholder::check`,
  and is not in the skip set; everything else stays as written (reported).
- Output text: translation escaped for TeX, tokens replaced by the raw TeX of the unit,
  footnotes re-attached as `\footnote{…}` at the end, kept commands before/after.
- Preamble: a shim before `\documentclass` (`\pdfoutput` & co. for XeTeX), then before
  `\begin{document}` fontspec + bundled Noto Serif and the Vietnamese names
  (`\figurename`…) in `\AtBeginDocument`.
- `pipeline::projects::project_from_source`: copy `papers/<doc>/source` into a new
  project (untrusted), guard, rewrite, fonts; if TeX is installed compile; when the
  translated build fails but the untranslated one (same preamble) builds, bisect and
  keep the culprits in English. Tauri command + a button next to "Tạo bản LaTeX".

## 1. Deterministic checks (`core::checks`)
- Numbers kept (multiset, Vietnamese decimal comma and dot thousands), no non-ASCII
  digits; untranslated text (≥3 English function words and >15 %); approved glossary
  term not used; length ratio 0.8–1.6 (only for texts of 40+ characters); Vietnamese
  lint (space before `, . ; : ? !`, space inside parentheses, "nhé"/"ạ", heading ending
  with a period). Computed when a section is viewed (`BlockView.checks`), never stored,
  shown as marks in the reader. (Stale source is already covered by outdated translations.)

## 2. Vietnamese style and seed terms
- Style rules into `translate.md` (version bump). Seed terms (`dataset`, `baseline`,
  `fine-tuning`, …) proposed as `pending` glossary terms on first library open, never
  approved directly; proposing is idempotent.
