# Architecture — Paper Translator

> A desktop app for reading, translating (English → Vietnamese), editing and writing scientific papers, with AI agent integration over MCP.

This document describes the overall architecture, the boundaries between components and the key design decisions. Guidance for coding agents working on the repo is in [`agents.md`](./agents.md).

---

## 1. Goals and scope

### Goals
- Bilingual reading: original and translation side by side, with synchronized scrolling.
- Translate in proper academic style with consistent terminology, preserving formulas, citations and code.
- Allow editing translations and managing an EN–VI glossary.
- Let external agents (Claude Desktop, Claude Code, Cursor…) use the app's features over MCP.
- Local-first: data stays on the user's machine, and local models (Ollama) are supported.

### MVP scope
```
Import arXiv ID / PDF → parse content → translate paragraph by paragraph → bilingual view → edit → export
```

### Out of MVP scope
- Paper-writing assistance (style editing, citation insertion): phase 2. Writing and compiling LaTeX projects (Overleaf-style, offline with the installed TeX) is part of the UI phase; see the workspace spec.
- Advanced PDF parsing (formulas, complex layouts, scanned documents): phase 2.
- Cloud sync and multi-user collaboration: not planned.

---

## 2. Overview

```
┌──────────────────────────────────────────────────────────┐
│  UI (React + TypeScript, running in the Tauri webview)   │
│  Bilingual reader · Editor (TipTap + KaTeX) · Glossary   │
└───────────────────────────┬──────────────────────────────┘
                            │ Tauri commands + events (IPC)
┌───────────────────────────▼──────────────────────────────┐
│  src-tauri (Rust) — app shell, calls into the crates     │
│  ┌────────────┐ ┌────────────┐ ┌────────────┐            │
│  │ core       │ │ llm        │ │ agents     │            │
│  │ schema,    │ │ gateway,   │ │ translator,│            │
│  │ arXiv/LaTeX│ │ prompts,   │ │ reviewer,  │            │
│  │ DB, cache, │ │ providers  │ │ terminology│            │
│  │ glossary   │ │            │ │            │            │
│  └─────┬──────┘ └────────────┘ └────────────┘            │
└────────┼─────────────────────────────────────────────────┘
         │ MCP over stdio (rmcp client)
┌────────▼──────────────────────┐   ┌───────────────────────┐
│ sidecars/pdf-parser (Python)  │   │ crates/mcp-server     │
│ MCP server: parse_pdf         │   │ (Rust binary, rmcp)   │
│  basic: pypdfium2, pypdf      │   │ ← Claude Desktop,     │
│  full : Marker/MinerU/GROBID  │   │   Claude Code, Cursor │
└───────────────────────────────┘   └───────────────────────┘
```

Core principles:
1. All business logic lives in the `core` crate. The Tauri app and `mcp-server` are just two shells sharing `core`.
2. Every content source is normalized into the same **Document schema** (section 4). Translation does not need to know where content came from.
3. Only PDF parsing uses Python; everything else is written in Rust.
4. Local-first: there is no backend server. The network is used only for arXiv, LLM APIs, academic lookup APIs and the check for a newer version of the app.

---

## 3. Repo structure

```
paper-translator/
├── architecture.md
├── agents.md
├── Cargo.toml                 # workspace
├── crates/
│   ├── core/                  # schema, content import, DB, cache, glossary
│   ├── llm/                   # LLM gateway (genai), API keys, prompt templates
│   │   └── prompts/           # versioned .md prompts
│   ├── agents/                # Translator, Reviewer, Terminology, orchestrator (rig)
│   ├── pipeline/              # import → translate → save, over core + agents (D9)
│   └── mcp-server/            # MCP server binary sharing core
├── src-tauri/                 # Tauri app shell: commands, events, sidecar management
├── ui/                        # React + TS + Vite, TipTap, KaTeX
├── sidecars/
│   └── pdf-parser/            # Python (uv), stdio MCP server
├── schema/
│   └── document.schema.json   # generated from Rust (schemars), do not edit by hand
└── tests/
    └── fixtures/              # small sample papers (permissive licenses)
```

---

## 4. Document schema (the central data contract)

The **single source of truth** is the Rust structs in `crates/core/src/schema.rs`. `schema/document.schema.json` is generated from them with `schemars`. The Python side (pydantic) must validate against this exact JSON Schema.

```json
{
  "schema_version": 4,
  "doc_id": "sha256:…",
  "source": { "kind": "arxiv_latex | pdf_basic | pdf_full | jats", "ref": "2401.01234v2" },
  "title": "…",
  "authors": ["…"],
  "sections": [
    {
      "id": "s1",
      "heading": "Introduction",
      "level": 1,
      "blocks": [
        { "id": "s1.b1", "type": "paragraph", "text": "We propose ⟦M1⟧ with ⟦C1⟧ …", "page": 1 },
        { "id": "s1.b2", "type": "equation", "latex": "E = mc^2" },
        { "id": "s1.b3", "type": "figure", "caption": "…", "asset": "fig1.png",
          "labels": [
            { "id": "s1.b3.l1", "text": "Training loss", "kind": "vector",
              "box": { "page": 1, "x0": 52.1, "top": 80.4, "x1": 60.3, "bottom": 140.8 },
              "size": 7.5, "rotation": 90.0, "align": "center" },
            { "id": "s1.b3.l2", "text": "Encoder", "kind": "tikz" }
          ] },
        { "id": "s1.b4", "type": "table", "markdown": "| … |", "caption": "…" },
        { "id": "s1.b5", "type": "code", "lang": "python", "text": "…" }
      ]
    }
  ],
  "placeholders": {
    "M1": { "kind": "math_inline", "value": "\\mathcal{O}(n^2)" },
    "C1": { "kind": "citation", "value": "\\cite{vaswani2017}" }
  },
  "references": [{ "key": "vaswani2017", "text": "…" }]
}
```

Conventions:
- **Block IDs are stable**: of the form `s{section}.b{block}`. Translations, edits and comments all attach to these IDs.
- **Placeholders** have the form `⟦<KIND><n>⟧`. Prefix by kind: `M` (math), `C` (citation), `R` (ref/label), `U` (URL), `K` (inline code). Only the text outside placeholders is translated.
- **Formatting pairs** (schema version 2): `⟦F<n>⟧…⟦/F<n>⟧` around text that is translated, kind `format`, value `bold`, `italic` or `underline`; one ID per style in a paper, so a pair may repeat. The LaTeX importer makes them from `\textbf`, `\textit`/`\emph`/`\textsl` and `\underline`/`\uline` when there are words inside (bold math or an empty group is dropped as before); spaces just inside a pair move outside. `placeholder::check` counts opening and closing marks apart (an issue's `id` is `F1` or `/F1`) and, when every mark is there, reports `misnested` for a pair closed out of order or crossing another. Exports write `\textbf{…}`/`\emph{…}`/`\underline{…}` (LaTeX), `<b>`/`<i>`/`<u>` (Markdown, since `**` fails next to a space), and the in-place writer the paper's own command (the first one seen for that style). The reader renders `<strong>`/`<em>`/`<u>`; the editor shows each mark as an atom `⟨B` … `B⟩`. Version 1 documents have no pairs and load unchanged; no migration.
- **Figure labels** (schema version 3): a figure may carry `labels`, the words drawn inside it (axis titles, legend entries, the boxes of a diagram), each a translation unit with its own ID `<figure_id>.l<n>` and placeholders as in a paragraph. Only labels that are words are kept; math, numbers, units and code stay in the figure. `kind` says how the label is drawn and so how its translation goes back: `tikz` (text in the LaTeX source of a drawing, rewritten in the source), `vector` (a text object of an included PDF figure or of a figure region of a PDF paper, set again in the same box) or `raster` (read by OCR from an image). `vector` and `raster` labels have a `box` (page counted from 1, points, origin at the top left; the paper's page for a PDF paper, the figure file's own page for an included figure), and may have `size` (pt), `rotation` (degrees, counter-clockwise) and `align` (`left`, `center`, `right`). In the DB each label is a `blocks` row of type `figure_label` right after its figure (migration 0005); re-imports carry its translation over like any unit. A figure without labels writes no `labels` key, so version 2 documents load unchanged. **Since schema version 4 a table may carry `labels` too**: its cells that hold words (`vector`, a cell on several lines is one label), read only from PDFs; the lines of an algorithm with words are labels of the figure that shows it. Version 3 documents load unchanged. The figure-label prompt is `translate_figure`: all labels of one figure in one request, with the caption and the citing paragraph as context, one answer per label ID.
- Only `paragraph` blocks, plus figure/table `caption`s and `labels`, are translated. `equation` and `code` blocks never go through the LLM.
- Changing the schema requires bumping `schema_version`, regenerating the JSON Schema, and a migration for stored data.

---

## 5. Data flow

### 5.1 Content import

```
Input
 ├─ arXiv ID/URL ─► core::arxiv: download source (.tar.gz)
 │                    ├─ has LaTeX ─► core::latex: split sections/paragraphs, create placeholders ─► Document
 │                    └─ PDF only ─► (PDF branch)
 ├─ DOI ─► OpenAlex: PMCID? ─► (PMCID branch); arXiv copy? ─► (arXiv branch); else "no open full text"
 ├─ PMCID ─► PMC Article Datasets (XML + figures), else Europe PMC (XML only)
 │                    └─► core::jats: sections, paragraphs, MathML → LaTeX, placeholders ─► Document
 └─ PDF ─► pdf-parser sidecar (mode=basic by default)
             └─ if poor quality is detected (many formulas, garbled text)
                 → UI suggests re-running with mode=full
```

- `core::latex` is a pragmatic parser, not a TeX engine. It expands `\input`/`\include` (paths confined to the project, cycles and missing files reported), removes comments and `\iffalse…\fi`, maps the abstract, sections, paragraphs, lists, figures, tables (to Markdown), display math, code and the bibliography (inline or `.bbl`) to blocks, and turns inline math, citations, refs, URLs and inline code into placeholders. Formatting is dropped, footnotes become paragraphs after the paragraph citing them, and user macros are expanded over the whole source before parsing, in text and in math (`\newcommand`/`\renewcommand`/`\providecommand`/`\DeclareRobustCommand` with `[n]` parameters and an optional default, `\def` with `#1…#9`, `\DeclareMathOperator`; definitions apply from where they appear; verbatim is untouched; redefinitions of structural commands such as `\section` or `\cite` are ignored; depth, count and output size are capped). Math placeholders therefore hold plain LaTeX that KaTeX can render. Delimited `\def` parameters and `\newenvironment` are not supported. Common abbreviation macros that papers take from style files (`\eg`, `\ie`, `\etal`, `\cf`, `\vs`, `\wrt`…) have built-in expansions unless the paper defines them. Authors are split at `\and`/`\And`/`\AND` groups and at `\quad`/`\qquad`/`\hspace`/`~ ~` within name lines; affiliation and e-mail lines are dropped. A figure becomes one `figure` block per `\includegraphics`, in source order: a sub-figure's caption (`subfigure`/`minipage` with `\caption`, `\subfloat[…]`, `\subcaptionbox`) goes on its last image as `(a) …`, `(b) …`, and the figure's own caption goes on the last image if it has none, otherwise on an extra caption-only block. Text before the first heading (including a notice before `\maketitle`) stays in an untitled section, which has no heading to translate. Image paths are resolved against the source files: relative to the main file's directory, then `\graphicspath`, adding the extension LaTeX would; a file that is not there keeps its written path and gives a `missing_graphic` warning. Pictures drawn in LaTeX (TikZ, pgfplots…) are not rendered: the figure keeps its caption without an image, and a `drawings_skipped` warning gives their number. Their words become `tikz` figure labels (`core::latex::drawing`): TikZ node texts (`\node … {…}`, `node[…] {…}` on a path), `label=`/`pin=` options without their position, pgfplots `title`/`xlabel`/`ylabel`/`zlabel`, `legend entries`, `\legend`, `\addlegendentry`, `symbolic x/y coords` and `x/y/zticklabels` items, `\put(…){…}` texts (inside `\makebox`/`\framebox`/`\dashbox`) and forest node contents. A text is kept only if it is words: two or more letters, not all capitals, no capital after the first letter (`ReLU`, `ResNet`), not a unit or function name, and not part of a piece with a digit or code (a tag, `name=`, a call, a web address); math, numbers and symbols stay. The sidecar has the same rule for `vector` and `raster` labels (`figures.is_words`): change both together. Kept texts are converted like paragraphs (placeholders for math, formatting, refs); the others leave no placeholder behind. A drawing inside a sub-figure gives its labels to that sub-figure's last block; a drawing directly in a figure is a unit of its own, like an image, kept only when it has labels; a drawing outside any figure with labels becomes a figure block with neither caption nor asset. Whatever it cannot handle is returned as a warning, never silently lost.
- After parsing (cached or not), `core::assets::collect` replaces `papers/<dir>/assets/` with the figure files the Document refers to, under the same relative paths. Files are copied as they are; most arXiv figures are PDFs, so the UI renders those with pdf.js (D10).
- Parse results are cached in `parse_cache` by the download hash (the `doc_id`'s hex part), the parser name (`latex`) and `parser_version` = `latex::PARSER_VERSION` + `+schema<SCHEMA_VERSION>`, together with the warnings. **Bump `latex::PARSER_VERSION` in any change that alters the importer's output.** An entry that no longer deserializes is treated as a miss and replaced. Metadata fallbacks (title, authors) are applied after the cache, so they do not change what is cached.
- A PDF (`paperz_pipeline::pdf::import_pdf`) is parsed by the sidecar from where the user has it; the library then keeps a copy as `source/source.pdf` and the pictures the sidecar cut out in `assets/`. Its `doc_id` is `sha256:` of the file, computed on both sides and compared. The result is cached in `parse_cache` with the parser name and version the sidecar reports; a cached parse whose pictures are gone is made again. A failed import leaves the library as it was.
- `paperz_pipeline::arxiv::import_arxiv` joins the two branches: it downloads, then imports the LaTeX or, if arXiv has only a PDF, the PDF. The sidecar is started only in that case, or for LaTeX source whose figures include PDF, PNG or JPEG files, and stopped after the import. Those figure files are read with the sidecar's `figure_labels` just before the Document is saved (`core::arxiv::import_latex_with`, `paperz_pipeline::figure_files`): their words become `vector` labels of the figure block (`raster` for a picture, read only when the sidecar has OCR; without it pictures are not sent), numbered after its `tikz` labels, and their boxes (on the file's page 1; a picture is measured in points at its own dpi, 72 if it records none), rotation and free room go into the paper's `layout.json` with the file's page size (`Layout::figures`). The LaTeX parse cache holds the Document without them, so they are read again on each import. Without the sidecar, or for a file it cannot read, the figure has no such labels and the import goes on. Title and authors of such a paper come from arXiv, and `source.ref` is the arXiv ID with its version. If the import of the PDF fails, nothing is left in the library.
- A journal paper is imported by DOI or PMCID with `paperz_pipeline::doi::import_doi`. A DOI is looked up on OpenAlex (`core::academic`): with a PMCID the article is read from PubMed Central, with an arXiv copy (a location on arxiv.org, or an arXiv DOI `10.48550/arXiv.…`, which skips OpenAlex) it goes through `import_arxiv`, otherwise the import fails with `NoOpenFullText` and the URL of an open copy, if OpenAlex knows one. `core::jats::import_pmc` lists the article's versions in the PMC Article Datasets on AWS (`pmc-oa-opendata`, an S3 listing), reads the latest version's JSON record (license, XML and media keys, kept inside the article's folder), then the XML and up to 200 figure files; a figure that fails to download is reported, not fatal. An article not in the datasets is read from Europe PMC's `fullTextXML`, which has no figures. The XML is saved as `source/article.xml` with the figures beside it; `doc_id = sha256:` of the XML, so a re-import of the same version keeps its translations; `source.ref` is the PMCID. JATS imports are not cached in `parse_cache`: parsing XML is fast.
- `core::jats` reads JATS XML with its own small DOM over `quick-xml` (depth ≤ 256, the XHTML/MathML entities PMC uses). It maps the abstract (structured abstracts become paragraphs with a bold lead), body and back-matter sections (acknowledgements, appendices, notes), paragraphs (split around a nested list, formula or table), lists, display formulas (MathML converted to LaTeX, else the TeX alternative), figures and tables (Markdown, with captions) to blocks, and turns inline formulas, citations (a run of `xref`s becomes one `\cite{…}`, with ranges expanded), cross-references, links and `bold`/`italic`/`underline` into placeholders. Floats in `floats-group` go after the first paragraph that refers to them. Peer-review `sub-article`s are skipped. Elements it does not know are read for their text and named in an `unknown_elements` warning. `jats::PARSER_VERSION` names the parser for when JATS results are cached.
- The sidecar reports progress via MCP progress notifications, one per page. Tauri forwards them to the UI via the `parse://progress` event.

### 5.2 Translation

```
Block → [Cache lookup] ─hit─► return result
           │miss
           ▼
   Build context (paper title, abstract, section heading, previous paragraph)
           ▼
   Apply glossary (terms relevant to the block)
           ▼
   Translator agent → LLM
           ▼
   Check placeholders (all present, none extra, none modified)
     ├─ error → retry (at most 2 times) → still failing: mark `needs_review`
     └─ ok
           ▼
   (mode=careful) Reviewer agent → corrected translation, checked the same way
     └─ no usable answer after 2 retries → keep the translation, mark `needs_review`
           ▼
   Save to DB + cache → UI (event `translate://block`)
```

- **Progress:** `translate://block` carries `TranslateEvent` (`section_started`, `block_started`, `block_finished`) from `Pipeline::translate_section_with_progress` (§6.3a).
- **Cache key:** `sha256(source_text + glossary_snapshot_hash + model_id + prompt_version + mode)`. `model_id` is `<provider>::<model>`, because two providers can use the same model name. With a Reviewer, `model_id` and `prompt_version` also name its model and prompt (`1+review1`).
- **Section headings** are translated like blocks, with the same prompt, as the first unit of their section. A heading has no block in the Document schema; its translation is stored under the ID `<section_id>.h` (`Section::heading_id`, e.g. `s3.h`), which has a `heading` row in `blocks`. Untitled sections have none. Headings may contain placeholders (`Effect of ⟦M11⟧`), which are checked like any other text.
- **On-demand translation:** only translate the section the user is viewing or selects; do not translate the whole paper on import.
- **Two modes:** `draft` uses a cheap or local model and skips the Reviewer. `careful` uses a strong model and goes through the Reviewer. The app always translates with `careful`; `draft` is for MCP agents.
- Terminology convention: the first time a term appears in a paper, write "Vietnamese translation (English term)"; afterwards, write only the translation. Terms marked `keep_english` in the glossary are kept as-is.

### 5.3 Editing

- Users edit the translation block by block in the editor. Manual edits have `origin = human` and are not overwritten on re-translation unless the user confirms.
- Every edit is stored as a revision so it can be undone.
- A save (`core::edits::save_human_translation`) checks the text's placeholders against the block's stored source text and writes in one transaction. It takes no writing lock, so it does not wait for a translation run on the same section. A machine translation is replaced without asking; a human one only if the caller passes, as `replaces`, the current text it showed the user. Otherwise the answer is `kept_human` with the current text, and nothing is written.
- Translations a re-import set aside can be listed, dropped, or reused on a block the user picks: the reuse draft keeps the placeholders whose content the new block also has (renumbered) and removes the others, and the user finishes it in the editor.

### 5.4 Export

- Markdown (`core::export::markdown`, `Library::export_markdown`), in three languages: `original`, `translated` (the translation where usable, the source elsewhere) or `bilingual` (translation, then the source as a quote; headings as `Bản dịch (Original)`). A translation is used if it is `ok` or `origin = human` and its placeholders restore; the IDs of units exported in English are returned in `untranslated`. Placeholders become `$…$` math, `[n]` citations (numbered by the reference list), `[label]` cross-references, `<url>` autolinks and backtick code; paper text is escaped; equations become `$$` blocks and code fenced blocks. Labels ("Figure", "Table", "References") and the asset path prefix are options, so the UI can localize them. A PDF or EPS figure is written as a link, since Markdown viewers cannot show it as an image. `Library::export_markdown_file` writes `paper.<language>.md` next to `assets/`; if a file of that name has other content (perhaps the user's edits), it is kept and the export gets a numbered name.
- LaTeX (`core::export::latex::latex`), the `main.tex` of a project, in the same three languages: `article` with `amsmath`, `amssymb`, `graphicx`, `booktabs`, `hyperref` (`hidelinks`); the font lines come from the caller; LaTeX's own names (Abstract, References, Figure, Table) in Vietnamese for translated and bilingual projects. Paper text is escaped. Inline math is written as `\(…\)` with Unicode math symbols turned into commands (`α` → `\alpha`); citations are rebuilt as `\cite{keys}` (keys LaTeX cannot read are dropped), cross-references become `[label]` (the generated paper has no labels), URLs use `\url` only when every character is safe there, inline code is escaped into `\texttt`. Equations go in `\[ \]`, or as they are when stored with their environment (`align`). Figures are included from `figures/` (unique, safe file names; the list of files to copy is returned), or a framed note when the file is missing, EPS or SVG. Tables become `tabular` with `booktabs`, shrunk to the line width when wider. Code is `verbatim`. References are `thebibliography`, so no BibTeX run. A `needs_review` translation is used, after `% CẦN XEM LẠI`; a unit with no usable translation stays in English after `% CHƯA DỊCH`. Bilingual: the original in small italics under each translation. PDF headings lose their printed number. `pdflatex_can_typeset` says whether pdfLaTeX can set the text.
- LaTeX in the paper's own source (`core::latex::inplace::translate_in_place`), for papers imported with LaTeX: the translated paper keeps the paper's class, layout, figures, formulas, citations and links; only prose changes. Nothing is stored for this (no source map): the source in `papers/<doc>/source/` is read again, comments, `\iffalse` and `comment` blanked out with offsets kept, and the document body (the main file and the files it `\input`s) cut into the importer's units: paragraphs, section headings, captions (sub-figure captions matched without their `(a)` prefix), footnotes. Each unit is expanded with the paper's macros and converted with the importer's inline converter, which also records the TeX behind each placeholder and the commands it drops that must survive (`\label`, `\index`, `\nocite`, `\vspace`, `\noindent`; kept before or after the text). Units are matched to Document units by text (placeholder numbers ignored), in order. A unit is rewritten only when it matched, has a translation whose placeholders pass `placeholder::check` and is not in the skip set: the translation is escaped, its tokens replaced by the unit's raw TeX, footnotes re-attached at the end; everything else stays exactly as written and is reported (`InPlaceUnit { block_id, file, line, state: translated | skipped | no_translation | rejected | unmatched | no_room | keyed | kept }`). Formatting pairs are written back with the unit's own command and `}`. The words of drawings are units too: the walker cuts every drawing (anywhere in the body, and inside figures in source order with the captions) into the importer's label spans (`core::latex::drawing`), matched to the figures' `tikz` labels by text in their own key space, and replaced inside the drawing's code with the same checks; a replacement of an unbraced value (`xlabel=Epoch`, a legend item, a forest node) is written in braces so a comma or `]` in it cannot end the value. `symbolic x/y coords` items are matched but never rewritten, since `\addplot` uses them as coordinate names (their translations go into the caption key). Label units carry the label ID as `block_id`, so the skip set and `tex::bisect` treat each label like any unit: a label that breaks the compile stays in English. Text is inserted before `\documentclass` and `\begin{document}` of the main file (the caller's preamble). An included PDF figure with `vector` labels (or a PNG/JPEG one with `raster` labels) and a `Layout::figures` entry (`InPlaceOptions::figures`): each `\includegraphics` inside a figure environment is resolved like the importer does (`\graphicspath`, extensions) and takes the next figure block of that file; its labels are units in order, placed as in the PDF overlay (`label_place`: fit guess, growth into free room, smallest size) or reported `no_room`, and if any is placed the command becomes `\pzfigure{options}{pz-figures/<file>.pdf}{…}`: the copy of the file without the placed labels' text (`FigureStrip` in `InPlace::figures`, made by the caller with `strip_text`; for a picture a PNG copy, `pz-figures/<file>.png`, with the labels painted over by `clean_image`), shown with the same options in a `picture` whose `\unitlength` is the file's point scaled to the shown width, and each translation set with `\pzflabel` (`\pzlabel` in that unit, so the font scales with the figure) or, for a label on several lines, `\pzflabels`. The macros go before `\begin{document}` (`graphicx`, `xcolor`). Only plain scaling is supported: `angle`, `origin`, `trim`, `viewport`, `bb`, `page`, a second optional argument, or `width` with `height` but no `keepaspectratio`, leave the figure as written. Labels that cannot be set in their figure (no room, such a figure, a symbolic coordinate) go into a key at the end of the caption's translation, in the same paragraph because `\caption` takes only one (`Chữ trong hình: Epoch: Số vòng; …`, state `keyed`). The caption is the figure block's own, or the next one in the same run of figure blocks (`labels::key_captions`: the images of one LaTeX figure share the last one's caption); if it is not translated the labels stay in English. `InPlaceOptions::labels` is the `LabelMode`, as for the overlay below.
- A PDF paper's own pages (`core::export::overlay::overlay`), for papers read from a PDF: the `main.tex` of a project that includes each page of `original.pdf` (the paper's PDF with the translated units' text taken off by the sidecar's `strip_text`) with `pdfpages`, and sets each translation over it with `\put` at the box its original took (`layout.json`). A `\pzfit` macro shrinks the font by 6% steps, down to 45% of the original size, until the text fits the box's height. Its first line stands on the baseline of the original's first line. Headings keep their boldness, and text that is not black its colour; the label recorded with a unit goes back in front of its text (a heading's number, a caption's `Figure 2:` as `Hình 2:`, a list bullet hanging left, the original one taken off). A unit over several regions (into the next column or page) is split between them by room (width × lines), after its formatting marks are dropped. Citations are written as the paper printed them (`[3, 4]`), other placeholders as in the LaTeX export. Units without a translation, or whose placeholders do not restore, or in the skip set, are neither stripped nor overlaid: their original text stays. Equations and the rules of tables are never touched. A table's cells and the lines of an algorithm are labels with `drawn.in_line`: they are set on the baseline of their row; whatever the setting for figures, a table's label that does not fit keeps its original words (there is no key for a table), and only `keep` leaves them all out. The lines of the paper's table of contents (`layout.contents`) are not units: each takes the translation of the heading or caption it lists, with its own number, dots and page, and its title becomes `Mục lục`. A figure's `vector` labels (from their `layout` entry with `drawn`) are set on one line at the original's place with `\pzlabel` (shrinking by 6% steps to 70% of their size, not below 5 pt, until the line fits; a label the original wraps over several lines is set with `\pzlabels`, wrapped within the same width and height), turned as the original was (`\rotatebox`), centred on it or starting where it started if left-aligned, and may grow into the free room the parser measured beside them. (A layout of a parser version before 9 may mark a label `in_form`: its text is not stripped, so it is first covered by a white box.) `\pzpage` sets `\unitlength` itself, since pdfpages does not keep the preamble's. A `raster` label (read by OCR) is not stripped: a piece of the page around it (0.3 font sizes beyond its box) with the label painted over (`Overlay::patches`, written to `pz-patches/<label id with - for .>.png` by the sidecar's `raster_patches`) is set over the page first, then the translation; without OCR in the sidecar, `pdf_project` leaves such labels as they are. A translation that would not fit even at its smallest size (guessed at half a font size per character), or a label under 4 pt, goes instead into a key after the caption's translation (`Chữ trong hình: Epoch: Số vòng; …`) and the figure keeps its original words; the caption then takes the width of its column and up to one more line below, where no other unit is; without a placed caption such labels stay in English. `OverlayOptions::labels` (`core::labels::LabelMode`: `place`, `key_only`, `keep`) can put all labels in the key or leave them out. A label whose translation equals its source text, whoever wrote it (`labels::is_kept`), is left alone in every mode, by both writers. Only the pages the parser read are included (`MAX_PAGES`).
- PDF: generated with Typst, embedded as a Rust library (the `typst` crate) in `core::export`. Typst markup is built directly from the Document (not via Markdown), so the bilingual layout is fully controlled. LaTeX math is converted to Typst math; if a formula fails to convert, it falls back to an SVG render. Fonts with full Vietnamese diacritics (e.g. Noto Serif) are bundled with the app (see D8).
- DOCX: not in the MVP. Later, an optional add-on download (pandoc), installed only when the user first asks for DOCX, like the sidecar's `full` mode.
- Glossary: CSV/JSON.

---

## 6. Components in detail

### 6.1 `crates/core`
| Module | Responsibility |
|---|---|
| `schema` | Document, Block, Placeholder structs; derive `serde` + `schemars` |
| `arxiv` | Parse arXiv IDs/URLs; metadata from the Atom API; download `/e-print/` source (≤ 256 MiB) with one request per 3 s per client; unpack safely (plain names only, no links, ≤ 512 MiB / 10 000 files) into `papers/<dir>/source/`; detect the main `.tex`; `latex::parse_project`; title/authors fall back to arXiv metadata; save via `Library`. `doc_id = sha256:` of the download. `import` is `download` followed by `import_latex`; PDF-only papers return `PdfOnly`, and `Download::pdf` gives the PDF to `paperz-pipeline`. HTTP goes through a `Fetch` trait (`HttpFetch` = reqwest + rustls) so tests use recorded responses |
| `academic` | Academic API clients over the same `Fetch` trait: `PaperId::parse` (DOI or PMCID from what users paste), OpenAlex work lookup (title, authors, PMCID, arXiv copy, open URL), PMC Article Datasets (version listing, version record, files), Europe PMC full-text XML. Responses ≤ 32 MiB, figures ≤ 25 MiB; 404/410 are `NotFound` |
| `jats` | Parse JATS XML into a Document (`dom`, `mathml` → LaTeX); `import_pmc` downloads and saves an article with its figures |
| `latex` | Parse LaTeX into a Document: sections, paragraphs, placeholders, `\input` handling |
| `placeholder` | Create and restore placeholders, validate placeholders after translation |
| `glossary` | Select terms relevant to a block; `glossary::storage`: user add/edit/delete/approve/reject, agent `propose_term` (pending only, never touches existing terms, skips already-approved or identical pending proposals), approved terms for the Translator; `glossary::seed::seed_terms`: about twenty common terms of scientific writing (`dataset` → tập dữ liệu, `baseline` → mô hình cơ sở, `Transformer` kept in English…) proposed as `pending` with `proposed_by = paperz-seed`, once per library (the `glossary.seeded` setting), when the app opens it |
| `translation` | `TranslationMode` (`draft`/`careful`) and `TranslationStatus` (`ok`/`needs_review`), matching the DB values |
| `store` | SQLite (sqlx) and migrations |
| `cache` | Translation cache (key + get/put) and parse cache (`ParseKey` → Document and warnings JSON), used by `arxiv::import` |
| `carry_over` | Re-import: block IDs and placeholder numbers are positional, so translations are matched to the new Document by content (source text with placeholder values instead of numbers). A match moves the translation and its revisions to the new ID and renumbers their tokens; without one, they go to `outdated_translations`. Applies to human edits too: nothing is deleted, but a translation never stays on a text it was not made from. Returns `CarryOver { moved, outdated }` |
| `edits` | Writes a person makes to translations: `save_human_translation` (placeholder check, revision, optional removal of the set-aside row it came from; answers `saved` / `kept_human` / `rejected` / `empty`), `Library::set_aside` (set-aside translations as a view, with the section that now holds their block ID), `Library::reuse_draft`, `drop_set_aside` |
| `projects` | LaTeX projects in `<data-dir>/projects/<id>/` (`Projects`): create (id from the name, numbered when taken; metadata in `.paperz/project.json`: name, created, main file, `Engine`, source paper), list, file tree, read/write UTF-8 text (≤ 5 MiB, atomic writes), create file/folder, rename, delete, import (copy in, ` (2)` on a clash), set the engine, read a file's bytes (≤ 50 MiB, for the preview pane), the preview PDF (`.paperz/preview.pdf`: save, read, export), and where the untranslated paper's PDF is (`original_pdf`: `paper` = the library's `source/source.pdf`, `compiled` = `.paperz/original.pdf`; set only for projects in a paper's own layout, worked out on reading for projects made before it was recorded). Every path is relative and refused when absolute, with `..`, a drive, a forbidden character, under `.paperz/`, or reaching outside the folder through a link. Never overwrites a name the user did not ask to write |
| `library` | `Library` (data directory + DB): save/load `document.json` atomically, paper overview (TOC + progress), section view (blocks + translations); row reads/writes: papers, blocks, translations + revisions (never replaces `origin = human` without confirmation), `llm_usage`, `list_papers` |
| `assets` | Copies the figure files a Document refers to from `source/` to `assets/`; `Library::asset` finds one again with its media type |
| `search` | Case-insensitive search of titles, source text and translations: a plain scan, no index. A block hit carries its section's heading |
| `settings` | Key-value rows of the `settings` table; never API keys |
| `paths` | App data directory layout; validates `doc_id`s before using them in paths (`:` → `_` in directory names) |
| `export` | Markdown export, LaTeX project export, overlay of a PDF paper's own pages (`overlay`) (done); PDF (Typst) and glossary export later |
| `layout` | Where each unit of a PDF paper sits (`layout.json`, from the sidecar): types, load and atomic save |

### 6.2 `crates/llm`
- Multi-provider gateway: Anthropic, OpenAI, Gemini and Ollama, all via `genai`. Models are written `<provider>::<model>` (`ModelRef`); the provider is never guessed from the name.
- `LlmProvider` trait so it can be mocked in tests.
- Prompts live in `prompts/*.md` with a `version` front-matter field. The prompt version is part of the cache key.
- Measure tokens and cost per request, stored in the DB to show to the user.
- **Implemented (phase 1):** `LlmProvider` trait (native `async fn`, generic, not `dyn`), `MockProvider` (scripted responses, records requests), the prompt loader, and:
  - `GenaiProvider` (`gateway.rs`, the only file that uses `genai` types): one type for all four providers, so a runtime choice needs no `dyn`. It retries 500/502/503/504/529 at most 3 times and 429 at most 8 times (per-minute limits such as Gemini's free tier need waits that add up to more than a minute), waiting as long as `retry-after`/`retry-after-ms` or Google's `RetryInfo.retryDelay` asks, up to 5 minutes (a longer ask ends the call), or 2 s doubling up to 60 s when nothing is asked. A Google 429 whose `QuotaFailure` names a per-day quota (`quotaId` containing `PerDay`) is `LlmError::DailyLimit` and is not retried. An optional `OnWait` hook is called before each wait; only the quota ID and the retry delay are read from the body, never the message, which may quote the request. It never falls back to another provider and never follows redirects (they could carry the key and the paper elsewhere). `genai` errors can contain request and response bodies, so they are replaced by `LlmError`s with our own wording.
  - `KeyStore`: `Keychain` (`keyring`, service `paperz`, one entry per provider) and `MemoryKeys` for tests. Calls block; use `spawn_blocking` from async code.
  - `prices`: estimated cost from a table of published prices. An unlisted model has no cost rather than a guessed one; Ollama costs 0.
  - Feature `test-util`: `testing::FakeServer`, a scripted local HTTP server.
- **Known limit:** `genai` cannot send Ollama's `num_ctx`. If the model's context is too small, Ollama may cut the prompt without an error; set `OLLAMA_CONTEXT_LENGTH` on the Ollama side (or `num_ctx` in a Modelfile).
- **Prompt file format:** front matter (`name`, `version`), then a `# System` section (trusted instructions, no variables allowed) and a `# User` section (template with `{{variable}}`s). Paper content goes only into the User section, inside XML-style tags the System section declares as data. Rendering is single-pass, so `{{…}}` inside paper content is never expanded; every variable must be provided and every provided variable used. Built-in prompts are compiled in with `include_str!`.

### 6.3 `crates/agents`
See section 7.

**Translator (implemented, phase 1):** `Translator<P: LlmProvider>` with the `translate` prompt, which also carries the Vietnamese style rules (formal register, "được" rather than "bị" for neutral passives, few "đã/sẽ", unpacked noun chains and "của" stacks, hedging kept as strong as the source, model and dataset names in English, en dash ranges, punctuation spacing). Per block it selects the approved glossary terms that occur in the text (`core::glossary::relevant`, whole-word, case-insensitive), marks terms not yet in `introduced_terms` as first mentions, and asks for JSON `{"translation": "…"}` (`TranslatorOutput`, unknown fields rejected). Each answer is parsed and run through `placeholder::check`; a rejected answer is retried with the problems sent back as a follow-up user message, at most `max_retries` (default 2) times, then the outcome is `needs_review` with the last parsed text kept for the user. Provider errors are returned, not retried. Text with nothing but placeholders, digits and punctuation is returned unchanged without an LLM call. `equation`/`code` blocks and figures without captions return `NotTranslatable`.

**Reviewer (implemented, phase 4):** `Reviewer<P: LlmProvider>` with the `review` prompt, used in careful mode. It gets the source, the translation, the relevant glossary terms, the title, the section heading and the previous paragraph, and answers in one call with JSON `{"issues": [{"kind", "explanation"}], "corrected_translation", "terms": [...]}` (`ReviewerOutput`; `terms` may be left out and has the Terminology agent's shape and checks: each must occur in the source as a whole word and not already be in the glossary shown). Kinds: `wrong_meaning`, `omission`, `addition`, `wrong_term`, `language`. No issues means approved, and the translation stays as it is. With issues, the correction must differ from the translation, must not be the English source (seen with weak models given a poor draft), and must pass `placeholder::check`; otherwise the answer is retried like the Translator's. If no answer is usable, the original translation is kept with status `needs_review`. Issues are returned in `BlockResult`, not stored. The terms of the answer that was used are stored by the pipeline as `pending` glossary terms; the user approves them, as with the Terminology agent.

**Terminology (implemented, phase 4):** `Terminology<P: LlmProvider>` with the `terminology` prompt. `suggest(title, text, glossary)` reads one part of a paper and returns `TermInput`s. JSON `{"terms": [{"source_term", "target_term", "keep_english", "note"}]}`; an answer that does not parse is retried. Suggestions are then checked one by one and dropped if the term does not occur in the text as a whole word (the Translator could never use it), is already in the glossary, contains a placeholder token, or has no translation; at most 15 per answer are kept.

### 6.3a `crates/pipeline` (`paperz-pipeline`)
Orchestrates import → translate → save, independent of Tauri (decision D9). `Pipeline` wraps a `Library`, a `Translator` and, through `with_reviewer`, an optional `Reviewer`. `Pipeline::import_document` writes `document.json` plus the paper and block rows. `Pipeline::translate_section(doc_id, section_id, options)` loads the Document and the approved glossary, then translates one section on demand: its heading first (unit ID `<section_id>.h`, context `previous_paragraph = (none)`), then its blocks. Per translatable unit:
1. A human translation is kept unless `retranslate` and `user_confirmed_overwrite` are both set; a machine translation is skipped unless `retranslate` is set.
2. Cache lookup (§5.2 key; the glossary part is `glossary::snapshot_hash` over the terms sent with the block and their first-mention flags). A hit is saved without an LLM call.
3. Otherwise the Translator runs, then the Reviewer if there is one and the translation passed every check. Usage goes to `llm_usage` (one row per block and agent, summed over retries); a translation that passed every check is cached; any translation text is saved with its status (`needs_review` included). If no answer parsed, nothing is saved.

A term counts as introduced once it occurs in any earlier heading or block of the paper (by source text, translated or not), so the first-mention form and cache keys do not depend on the order sections are translated in. Context sent: title, the Abstract section's text, the section heading, and the previous translatable block in paper order. Provider errors stop the section; blocks already saved stay saved.

`translate_section_with_progress` does the same and calls back with a `TranslateEvent` as work proceeds: `SectionStarted { total }`, then per unit `BlockStarted { index, block_id }` and `BlockFinished { index, report }`, the latter only after the translation is saved. The callback runs inline and must not block. The caller knows the paper and section, so events do not repeat them.

`terminology::propose_terms(library, agent, doc_id, on_progress)` reads a whole paper in parts of at most 12,000 bytes, split between blocks, and stores the suggestions after each part as `pending` terms with `proposed_by = agent:terminology`. A term that is in the glossary with any status, also `rejected`, is not proposed again. A part without a usable answer is skipped and counted; provider errors stop the run and keep what was proposed. `terminology::propose_section_terms` does the same for one section (the app's "propose terms for this section"). `config::terminology_for` builds the agent with the `careful` model.

`projects::new_project(projects, name, engine)` creates an empty LaTeX project from a template (`article`, `amsmath`, `amssymb`, `graphicx`, `hyperref`; XeLaTeX/LuaLaTeX load the bundled Noto Serif through `fontspec` and get `fonts/`, pdfLaTeX uses `lmodern`), with the name escaped into `\title`.

`config` reads which LLM to use: the `settings` rows `llm.model.draft`, `llm.model.careful`, `llm.model.review` (all `<provider>::<model>`, no default) and `llm.ollama.base_url`. `config::pipeline_for(library, keys, mode)` builds the pipeline for a mode; a mode without a model uses the other mode's (the app sets `careful` only). In careful mode the Reviewer runs with `llm.model.review` if it is set (with that provider's key; the cache key holds both models, so changing the review model does not reuse translations reviewed by another), otherwise with the translation model.

#### LaTeX writing: TeX compile and bundled fonts (`paperz_pipeline::tex`)
PaperZ compiles a user's LaTeX project with the TeX installed on the machine (MiKTeX or TeX Live), offline; without one, the installed app falls back to the Tectonic it ships. No `latexmk` (MiKTeX has no Perl). The code lives in `paperz-pipeline`, not `core`, because killing a compile's process tree needs `process-wrap` (Rust 1.88; `core` stays at 1.85). Spec: `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md`.
- `tex::discover`: `discover()` looks in `PATH`, then the usual install folders (`%LOCALAPPDATA%\Programs\MiKTeX\miktex\bin\x64`, `C:\Program Files\MiKTeX\…`, `C:\texlive\<year>\bin\windows`, `/usr/local/texlive/<year>/bin/x86_64-linux`, `/Library/TeX/texbin`), and reads the distribution and version from `pdflatex --version` (10 s timeout). Returns `TexInstall { bin_dir, distribution, version, cache_dir }` or `None`. `tectonic(program, cache_dir)` describes a Tectonic program (version from `tectonic --version`); it stands for `xelatex` and `bibtex` only (no pdfLaTeX, LuaLaTeX, Biber or `synctex` program). The app (`tex_install` in `src-tauri`) uses it only when `discover()` finds nothing: `PAPERZ_TECTONIC`, else `tectonic` next to the app's program, with its cache in `<data-dir>/tectonic-cache`.
- Tectonic (0.17.0, MIT, XeTeX-based) is the one part of TeX compiling that uses the network: it downloads the TeX support files a document needs from Tectonic's online bundle on first use, then works from its cache (`TECTONIC_CACHE_DIR`). Only TeX package files are fetched; no paper text or user data is sent. `tex::compile` runs it as one program (`tectonic --untrusted --keep-logs --keep-intermediates --synctex --outdir <build> <main>`, plus `--pass tex` for a single pass), which runs BibTeX and the reruns itself, with at least 15 minutes for the first download. SyncTeX files are written, but without the `synctex` program PDF ↔ source jumps are unavailable.
- `tex::args`: engine flags per distribution, always: `-interaction=nonstopmode -synctex=1 -output-directory=<project>/.paperz/build`, file:line errors, shell escape off, log lines of 10,000 characters (MiKTeX `-c-style-errors -disable-write18 -max-print-line=10000`; TeX Live `-file-line-error -no-shell-escape`, env `max_print_line=10000`).
- `tex::compile::compile(tex, req)`: engine → `biber` (a `.bcf` was written) or `bibtex` (the `.aux` has `\bibdata`, cwd = build folder, `BIBINPUTS=<project>`) → engine, then the engine again while the log asks for a rerun, at most 4 engine passes; it stops at the first pass whose log has an error. Output only in `<project>/.paperz/build/` (project subfolders are mirrored there first, for `\include`). Every program runs in a job object (Windows) or process group (Unix) without a console window, arguments passed one by one, never through a shell. One timeout covers the whole compile; on timeout, or when the future is dropped, the whole process tree is killed. Result: `CompileOutcome { status: success | failed | timed_out, pdf, synctex, messages, log, engine_passes, ran, millis }`; a missing program is `CompileError::ToolMissing`.
- `projects::compile_project(projects, tex, id, timeout)`: compiles a project with its engine and main file. Only a PDF from a `success` compile is copied to `.paperz/preview.pdf`, so a failed compile leaves the last good PDF to show. Log file names are made relative to the project (`/` between parts; `None` for files outside it, such as class files). Result: `ProjectCompile { status, messages, log, millis, preview }`.
- `projects::project_from_paper(library, projects, doc_id, name, language)`: a project from a paper and its translations (empty name = the title). Vietnamese and bilingual use XeLaTeX with the bundled fonts; English uses pdfLaTeX unless the text has characters it cannot set (then XeLaTeX). Writes `main.tex`, copies the figures from the paper's `assets/` into `figures/`, records `source_doc` and `source_language` in `project.json`; if a step fails the project folder is removed. Result: `FromPaper { project, untranslated }`.
- `source_project::project_from_source(library, projects, tex, doc_id, name, labels, timeout, start_sidecar)`: a project from a LaTeX paper's own source with its translations written in place (`core::latex::inplace`). The source folder is checked by `tex::guard` first (refused: `FromSourceError::Refused`), copied into a new project marked `untrusted`, the bundled fonts added; the main file gets `PDFTEX_SHIM` before `\documentclass` (pdfTeX counters such as `\pdfoutput` defined when XeTeX lacks them) and `vietnamese_preamble()` before `\begin{document}` (fontspec + Noto Serif, `\figurename` and the other names, and hyperref's `\autoref` names such as `\figureautorefname`, in `\AtBeginDocument`); with etoolbox's `\patchcmd`, a class that prints `Abstract` itself gets `\abstractname`, one that prints `Figure` or `Table` before a caption's number gets `\figurename` or `\tablename`, and every `wrapfigure`/`wraptable` may move on as if placed `R`, so a longer translation does not run into the footnotes. Engine XeLaTeX; `tex::compat` rewrites what older sources use and XeTeX refuses (`px` lengths of `\includegraphics`, the `\transparent` package, a patch error of old ACL styles). A file whose units are all left in English is the paper's own again. With TeX installed it compiles; if the translated paper fails but the same source without translations compiles (one engine pass), `tex::bisect::find_culprits` finds up to 5 units to blame (prefix search over the translated units, one engine pass per probe) and leaves them in English; if even the untranslated source fails, the translated files stay for the user to fix (`original_fails`). The included figures with placed labels need copies without their text: the sidecar is started only then (if it cannot start, those figures keep their words) and strips each figure file into `pz-figures/` every time the source is written, so a label the bisection reverts shows its original again. Result: `FromSource { project, units, translated, culprits, compile, original_fails }`.
- `pdf_project::project_from_pdf(library, projects, tex, start_sidecar, doc_id, name, labels, timeout)`: a project from a PDF paper's own pages (`core::export::overlay`). Needs `layout.json` (`FromPdfError::NoLayout` for papers imported before it was kept: import the PDF again). New project marked `untrusted`, engine XeLaTeX, the bundled fonts; the sidecar strips `source/source.pdf` into `original.pdf`. With TeX installed it compiles (one pass); on failure, if the pages without any overlay compile, `tex::bisect` finds up to 5 units to blame, which are left as they were and put back on the page by stripping again. Result: `FromPdf { project, translated, kept, culprits, compile }`.
- `original::original_pdf(library, projects, tex, id, timeout)`: the untranslated paper as a PDF, to read beside the translation. For a PDF paper that is its `source/source.pdf`; for a LaTeX paper `.paperz/original.pdf`, compiled from an untouched copy of the source in `.paperz/original/` (removed afterwards) with pdfLaTeX, or XeLaTeX with the `tex::compat` changes when pdfLaTeX is missing (Tectonic) or fails. `project_from_source` makes it once the translation compiles (a failure there is only logged); this function makes it later when a project has none. The two PDFs can differ in page count.
- `tex::guard`: before compiling TeX from elsewhere. `check_dir`/`check_text` read `.tex .sty .cls .ltx .def` files without comments and refuse Lua (`\directlua`, `\latelua`, `\luaexec`, `\luadirect`, `luacode`) and file names that are absolute or have a `..` part (control sequences and braces taken out first) in `\input`, `\include`, `\InputIfFileExists`, `\IfFileExists`, `\includegraphics`, `\includepdf`, `\lstinputlisting`, `\verbatiminput`, `\inputminted`, `\bibliography`, `\addbibresource`, `\import`/`\subimport`/`\includefrom` (both groups), `\subfile`, `\usepackage`, `\documentclass`, `\graphicspath`, `\openin`, `\openout`. Findings carry file and line. `compile_project` runs it first for a project whose `project.json` has `untrusted: true` and returns `ProjectCompileError::Refused`. Shell escape is already off for every compile.
- `tex::compat`: changes to the project's copy of a paper's source so that today's XeLaTeX compiles what pdfLaTeX did: `px` lengths in the options of `\includegraphics` and `\pzfigure` become `bp`, the "patch failed" error of the 2018/2019 ACL styles is taken out, and `\transparent` is defined with driver specials.
- `tex::bisect::find_culprits(count, max, builds)`: `builds(reverted)` compiles with those units kept in the source language; each round finds the shortest failing prefix of the remaining units, whose last unit is a culprit. `CompileRequest.single_pass` runs one engine pass, enough to see errors.
- `tex::synctex` and `projects::{sync_to_pdf, sync_to_source}`: the `synctex` program of the TeX distribution (`synctex view` / `synctex edit`, no console window, 15 s at most) against the last compile's `.paperz/build/<main>.pdf`. SyncTeX records absolute paths, so source files are passed absolute and answers are made project-relative (drive letters compared without case on Windows). `PdfSpot { page, x, y, h, v, width, height }` in PDF points from the page's top-left; `SourceSpot { file, line }`; `None` before a compile or when SyncTeX knows nothing there.
- `latest::Latest`: one run per key at a time, the newest winning; a new run makes the older one resolve `None` and drops its future (for a compile, that kills its process tree). The app keys it by project id.
- `tex::log`: `parse_log` turns the `.log` into `LogMessage { severity: error | warning | info, file, line, message }` (file:line errors, `!` errors with the line from `l.N`, LaTeX and package warnings, over/underfull boxes); `needs_rerun` spots label/reference/outline reruns, not Biber requests.
- `tex::fonts`: Noto Serif Regular/Bold/Italic/BoldItalic (static TTF, SIL OFL 1.1, about 3 MB) and `OFL.txt` are embedded; `install_fonts(project)` writes them into `<project>/fonts/` and `FONTSPEC_PREAMBLE` loads them by path, so a Vietnamese project compiles with XeLaTeX without a system font.

### 6.4 `crates/mcp-server`
See section 8. Run as `mcp-server --data-dir <dir>` (or with `PAPERZ_DATA_DIR`); `<dir>` is the app data directory of section 9. `--pdf-parser <program>` names the PDF sidecar; without it, arXiv papers that have only a PDF cannot be imported. Logs go to stderr; crates that see API keys or paper text (`genai`, `reqwest`, `hyper`, `h2`) are silenced whatever `RUST_LOG` says.

For using the server without the app's Settings, the binary also has commands for the user: `show-config`, `set-model` (`draft`, `careful`, or `review` with a model or `same`), `set-ollama-url`, `set-key` (reads stdin) and `delete-key`. They are not MCP tools, so an external agent cannot change where paper text is sent.

### 6.5 `src-tauri`
- Binary `paperz` (crate `paperz-app`). Opens the library in the OS app-data directory, or in `PAPERZ_DATA_DIR`.
- Registers Tauri commands (a thin layer calling into `paperz-pipeline`), in `src/commands.rs`.
- Holds one write lock over import and translation, like `mcp-server`, and uses the same log filter (`paperz_llm::log::may_log`).
- Starts the `pdf-parser` sidecar for each PDF import and stops it after (`paperz_pipeline::pdf::Sidecar`). The program is `PAPERZ_PDF_PARSER`, or in a debug build the one in `sidecars/pdf-parser/.venv`; the packaged app has its own (`pipeline::pdf::bundled_parser`).
- Import commands (`import_arxiv`, `import_doi`, `import_pdf`) report pages read over a Tauri channel and return `paperz_pipeline::summary::ImportSummary`.
- `translate_section(doc_id, section_id, mode, on_event)` builds the pipeline with `paperz_pipeline::config::pipeline_with_waits` (keys from the keychain), holds the write lock, streams `TranslateEvent`s over a channel (including `waiting { millis }` from the provider's `OnWait` hook, which the UI shows as a countdown; **Dừng** still works during the wait, because stopping drops the request future) and returns the `BlockReport`s. Options `retranslate` and `overwrite_human` (sent only after the user confirmed in the UI). A missing model or key is returned as a code (`model_not_set:<mode>`, `missing_key:<provider>`; a used-up daily quota as `daily_limit:<provider>`) that the UI turns into its own text. `cancel_translation` stops the running translation (a `watch` counter in the app state; the run rejects with `cancelled`, blocks already saved stay).
- `paper_asset(doc_id, asset)`: a figure file of a paper as raw bytes (a `tauri::ipc::Response`), for the reader; codes `not_found`, `too_large` (over 50 MiB).
- Edit commands: `save_translation(doc_id, block_id, text, replaces, from_set_aside)` (returns `paperz_core::edits::HumanSave`; no write lock), `keep_label(doc_id, label_id, kept)`, `set_aside(doc_id)`, `reuse_draft(doc_id, set_aside_id, block_id)`, `drop_set_aside(doc_id, id)`.
- Glossary commands: `glossary_terms`, `add_term` (the user's term, approved), `approve_term`, `reject_term`, `delete_term` (`already_approved` and `invalid_term` come back as codes), and `propose_section_terms(doc_id, section_id, on_progress)` (Terminology, terms stored as `pending`; no write lock, since it only adds pending rows; missing settings as for `translate_section`). `search_library(query)` returns at most 50 hits and the total.
- TeX commands: `tex_settings` (what `tex::discover` found, as `tex::config::TexStatus`: install, engines, BibTeX, Biber, SyncTeX; plus the compile timeout), `rediscover_tex`, `set_compile_timeout(secs)` (10–600 s, default 60). TeX is looked for on first use and the answer kept in `AppState::tex` for the app's run; one lookup at a time.
- Project commands (`async`, so file work stays off the main thread): `list_projects`, `new_project`, `project_tree`, `read_project_file`, `write_project_file`, `create_project_file`, `create_project_dir`, `rename_project_path`, `delete_project_path` (the UI asks first), `import_project_file` (a file the user picked in the OS dialog), `new_project_from_paper`, `new_project_from_source` (codes `not_latex`, `refused:<file>:<line>`), `new_project_from_pdf` (codes `not_pdf`, `no_layout`, `pdf_parser_missing`; `compile_project` also rejects `refused:<file>:<line>` for an untrusted project), `sync_to_pdf`, `sync_to_source` (codes `no_tex`, `no_synctex`). Errors the user can act on are codes: `invalid_path`, `not_found`, `exists`, `not_text`, `too_large`.
- Compile commands: `compile_project` (TeX found on first use; timeout from Settings; one compile per project through `Latest`, an older one rejecting `cancelled`; codes `no_tex`, `main_missing`, `tool_missing:<program>`), `set_project_engine`, `project_original` (the untranslated paper, compiled first if need be, in its own `Latest` slot; codes `paper_missing`, `no_tex`, `does_not_compile`, `timed_out`, `tool_missing:<program>`, `refused:<file>:<line>`), `project_preview` and `read_project_bytes` (raw bytes as a `tauri::ipc::Response`, no JSON; an empty preview means none yet), `export_project_pdf` (to a path picked in the OS save dialog), `export_project_zip` (the project's files without `.paperz/` and LaTeX build leftovers, under a folder named after the project, with the translated PDF as `<name>.pdf`; to a path picked in the save dialog).
- Update commands (`update.rs`): `check_update` (`UpdateInfo` or `null`), `download_update` (bytes through a channel, signature checked), `install_update` (on Windows the installer closes the app and opens the new version). The UI (`ui/src/update/`) shows a bar under the top bar; after the download it saves the open file and installs at once, or waits for the user while a translation, an import, a compile or an edit is going on. The NSIS hooks move a running `mcp-server.exe` aside, since Claude may be holding it.
- Settings commands: `llm_settings` (models, Ollama address, and whether each API key is set, from `paperz_pipeline::config::llm_settings`; never a key), `set_model`, `list_models` (what the provider offers with the user's key, models that do not take text left out), `check_model` (one short fixed sentence, one try, 30 s; no paper text), `set_ollama_url`, `set_api_key`, `delete_api_key` (keychain calls in `spawn_blocking`). A model's failure reaches the UI as `<code>:<provider>[:<model>]` (`missing_key`, `bad_key`, `unknown_model`, `rate_limited`, `overloaded`, `no_answer`, `unreachable`), worded in `ui/src/settingsErrors.ts`.
- Stores API keys in the OS keychain (`paperz_llm::Keychain`), never in config files.

### 6.6 `ui`
- React + TypeScript + Vite. Design and approved dependencies: `docs/superpowers/specs/2026-12-15-ui-design.md` (black and white; original and translation side by side).
- Look (`src/styles.css`): bars and panels sit on light grey with hairlines; ink is kept for the paper, for status and for one main action per screen. Colours, lines, radii and type sizes are custom properties at the top of the file. Progress is a shape (`shell/ProgressMark.tsx`): an empty ring, a growing slice, a full disc with a check; a dashed `!` marks sections with passages to review.
- `src/components/ui/` holds affectUI items (MIT, one file each, clean style): segmented control, tooltip, empty state, skeleton, spinner. They are kept as published and themed only through the `--aui-*` tokens in `styles.css`; ESLint skips the folder.
- Types for data from Rust are generated: `xtask gen-schema` writes `schema/api.schema.json`, and `pnpm gen-types` turns it into `ui/src/api/generated.ts`.
- Workspace shell (`src/shell/`, after Overleaf; spec `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §5.1): a top bar (brand, side-panel toggle, mode switch Đọc & dịch / Viết LaTeX, the mode's view switch, paper title, the mode's actions, Layout menu, window controls; the switches come before the title so that nothing moves them), a 48 px icon rail, a side panel resizable between 180 and 420 px, and the main area. `Ctrl/Cmd+B` toggles the panel. Mode, open panel, panel width, split per mode and layout (both panes, left only, right only) are kept in `localStorage["paperz.shell"]`, repaired field by field when unreadable (`shell/layout.ts`).
- Read-mode panels live in `src/read/`: Library (papers, Add paper) and Contents (sections of the open paper, its progress). The Library panel also lists LaTeX projects (**Dự án mới** opens New project: name and engine, XeLaTeX by default).
- Write mode (`src/write/`): the open project, its open file and expanded folders are kept in `localStorage["paperz.project"]`. The Files panel shows the tree (folders first), new file / new folder / upload into the folder last clicked, rename inline, delete after an inline question, a dot on the open file while it has unsaved edits, and the outline (`\section`, `\subsection`, `\subsubsection`) of the open `.tex`. The left pane is the editor: CodeMirror 6 with the stex mode and a black-and-white highlight style (commands bold, environment names underlined, comments grey italic, math on a light grey ground), line numbers, undo, search and replace, bracket matching, `\begin…\end` folding, wrapped lines. Ctrl+S saves; opening another file, project or paper saves first, and a failed save keeps the file open. Binary or large files say they cannot be edited here. The right pane compiles and shows the PDF: Compile button and Ctrl+Enter (the open file is saved first; no compile if that fails), engine select (saved in `project.json`), auto compile 1.5 s after typing stops (off by default, `localStorage["paperz.autoCompile"]`), status by shape (turning arc running, disc success, filled square failed, outline square timed out). Pages are drawn with `pdfjs-dist` (one canvas per page, zoom steps and fit width, Save PDF); a new PDF replaces the pages only once it has loaded. After a failed compile the last good PDF stays, with a note. The log list below puts errors (filled square), warnings (outline triangle) and the rest (ring) in that order; a message with a file opens it at the line, and the raw log is in a closed section. Error lines of the open file get a hatched gutter mark. No TeX → the pane says how to install it and opens Settings. An image or PDF picked in Files shows in this pane, with a way back to the compiled PDF. When `synctex` was found, the divider carries two arrows: source → PDF (the editor's cursor line; the place is scrolled to and outlined with a dashed box) and PDF → source (the point a third of the way down the visible pages); a double-click on a page also jumps to its source. The top bar's **Mã / Trực quan** switch (remembered in `localStorage["paperz.writeView"]`) shows a `.tex` file read-only, block by block: title, headings, paragraphs with bold/italic/code, math through KaTeX, code, and other commands small; clicking a block goes back to its line in the code.
- Comparing with the original (`PdfViews.tsx`): the PDF pane of a project with `original_pdf` has a switch, translation / original / side by side (original left), remembered per project in `localStorage["paperz.pdfView"]`. One zoom applies to both; scrolling keeps both at the same page and the same part of it (`pdfPlace.ts`) unless "scroll together" is off, and changing the view or the zoom keeps the place. The original is asked for the first time it is looked at; without one, the pane says why and offers to try again. Pages are drawn only within a screen of the visible part.
- Translate section (read mode): **Dịch mục này** in the top bar, always in careful mode. While it runs, the translation header shows "Đang dịch n/m" and a bar, units not reached yet have a dotted outline, and the section is re-read after each finished block. One translation at a time; it keeps running if the user opens another section. While it runs the button reads **Dừng**. Its menu has **Dịch lại cả mục**; if the section holds translations the user wrote, an inline bar asks whether to keep or replace them before anything is sent. In the PDF view, where no section is on screen, the button is **Dịch** and goes through every section that still lacks translations, one after the other; the note above the PDFs shows how much of the paper is translated, and the PDF has to be exported again to show the new translations. **Dừng** or an error ends the whole run. When a block gets no answer for a minute, a note says the model may be overloaded.
- Renaming and deleting (Library panel): each paper and project has a **⋯** button that opens both under the row; deleting asks first. A new paper title lasts until the paper is imported again; a project's folder keeps its name. `delete_paper` removes the paper's rows and files (`Library::remove_paper`; glossary, caches and projects stay) and rejects with `busy` during an import or translation; `delete_project` stops its compile and removes the folder. Only the app deletes; MCP agents cannot.
- PDFs in read mode (`src/read/PaperPdf.tsx`): the top bar's **Văn bản / PDF song song** switch (remembered in `localStorage["paperz.readView"]`) shows the original and the translated PDF of the paper's newest project in its own layout, with the same viewer as the PDF pane; the Layout menu picks both or one. Without such a project it offers the export. Choosing a section goes back to the text.
- Make LaTeX (read mode): **Xuất PDF dịch** in the top bar opens New project with the open paper chosen; a project in the paper's own layout then opens as PDFs in read mode, any other in write mode. New project offers an empty project (name, engine) or, when a paper is open, the paper (name, empty = its title; language Vietnamese / bilingual / English, the engine then follows). The project opens at `main.tex`.
- Settings (`src/settings/`, rail icon at the bottom, full main area, Esc closes): the app's language (`vi`/`en`, applied at once, remembered in `localStorage["paperz.language"]`), the version with the update check, the translation model (`provider::model`, saved as the `careful` one; picked from the provider's list or typed, tried on **Lưu** and with **Kiểm tra**), API keys into the OS keychain (shown only as set / not set), the Ollama address, and TeX: the distribution, version and folder found, each program as a check or a dash, **Dò lại**, how to install TeX when none is found, and the compile timeout. The "no model / no key" message opens it.
- Two-pane bilingual reader: each original block and its translation share a row, so the panes stay level with one scrollbar. A divider runs between them: drag it (or ←/→ on it) to resize, ⇄ on it to swap sides. Clicking a block highlights its counterpart on the other side. Figures are drawn in both panes (`src/read/FigureView.tsx`, fetched once per figure and paper import): images in an `<img>`, PDF figures as their first page with `pdfjs-dist`, as wide as the pane; an EPS/PS figure, a missing file or one that cannot be drawn shows a dashed box with the file name and the reason.
- Figure labels (`src/read/FigureLabels.tsx`): under the translated caption of a figure or a table, a list of the words inside it: the original, the translation, and where it goes in a translated PDF (`LabelView.placement`, from `core::labels::placement` with the same fit guess as the writers: in the figure, in the key, or kept; shown by the tag's outline). It follows the paper's label setting, chosen when making a project in the paper's own layout and kept per paper in `localStorage["paperz.labelMode.<doc_id>"]`. Double-click edits a label like a block. "Giữ nguyên" (`keep_label`, `core::edits::set_label_kept`) stores the source text as the user's own translation, so agents leave it and re-imports carry it; "Dịch" brings the latest other text back from `revisions`, or leaves the label untranslated. Known limit: the words of `symbolic x coords` show as "in the figure" although they go into the key, since the Document does not mark them.
- Translation checks (`core::checks`, no LLM): when a section is viewed, each translation is checked against its source and the approved glossary, and the problems come with the view (`BlockView.checks`, `SectionView.heading_checks`); they are never stored. Numbers missing or added (each number read in its English and Vietnamese forms, the best fit taken), digits of another script, text still mostly English (common English function words), an approved term not written as the glossary says, length outside 80–160% of a source of 40+ characters, a space before punctuation or just inside brackets, colloquial words (`nhé`, `ạ`…), a heading ending with a period. The reader lists them under the translation, after a `?` on a dotted rule.
- Edit in place (`src/edit/`): double-click a unit's translation cell to edit it with TipTap. The text is one paragraph; each `⟦…⟧` placeholder is an inline atom rendered with KaTeX (or as its citation/reference text) that cannot be changed, only removed, and a removed one is offered again in a tray to put back. Lưu saves as `origin = human`; Esc cancels only the editor. If the stored human text changed after the editor opened, an inline bar under the block asks before replacing it. Equation and code blocks are not editable.
- Glossary panel (`src/panels/`, both modes; rail badge = pending terms): add a term (or keep it in English), approve or reject pending ones, delete decided ones; pending terms first, rejected ones struck through. In read mode, **Đề xuất thuật ngữ cho mục này** runs Terminology on the open section, shows "Đang đọc n/m" and then how many terms it proposed.
- Search panel (both modes): searches the library 250 ms after typing stops; only the latest query's answer shows. A hit names its paper and section, marks the query words (bold, underlined) and shows placeholders as `⋯`. Opening one switches to read mode, opens its paper and section and outlines the block.
- Set-aside panel (read-mode rail, badge = count): translations a re-import set aside, with their old original. **Bỏ** drops one; **Dùng lại** opens the section where its block ID now is and asks the user to pick a block (Esc cancels); picking a block with a translation the user wrote asks first, then the reuse draft opens in the editor.
- i18n: the UI ships `vi` (default) and `en`.

### 6.7 `sidecars/pdf-parser` (Python)
- Managed with `uv`, runs as an **MCP server over stdio**.
- `parse_pdf(path, mode, assets_dir)` returns `{ document, warnings, layout }`: a Document conforming to the schema, where each translatable unit sits (`layout`: page sizes, and per heading `sN.h`, paragraph and caption its regions, one per column and page, with font size, first-line indent, line count, boldness, colour if not black, and a `label` for a caption's `Figure 2:`, a heading's number or a bullet; per figure label `<figure>.l<n>` its box and `drawn`: rotation, alignment, the free room before and after it along its line, and `in_line` for a table's cell or a line of an algorithm; `contents`: the lines of the table of contents with the unit each lists; the app keeps it as `layout.json`), and what could not be read well (`garbled_text`, `many_formulas`, `missing_pictures`, `empty_tables`, `too_many_pages`), from which the UI can suggest another mode. Pictures go into `assets_dir`. `capabilities()` reports the parser name, its version, the schema version and the modes. A file that cannot be parsed (damaged, password, scan without text) is a tool error with a message for the user.
- `strip_text(path, out_path, regions)` writes a copy of the PDF without the text objects whose centre lies inside a region (within 0.3 font sizes), those of included figures (form XObjects) too; pictures and drawings stay (`overlay.py`), except the thin bars of fractions and roots inside the regions of running text. An operator that draws a whole row of a table is cut at its wide gaps (`runs.py`), so one cell can go while the others stay where they are; a cell that cannot be cut out is not offered as a label. The text is taken off by editing the content stream with pypdf (`unshow.py`): PDFium writing a page again loses Type 3 text and some colours, so it only gives the positions. PDFium has one text object per text-showing operator and one form object per drawn form, in the same order; a form is changed in a copy, because other pages may draw it too. If the numbers differ, that page is written by PDFium after all and text inside forms is covered in white.
- `figure_labels(path)` reads the words of a figure kept in a file of its own (an included figure of a LaTeX paper): a PDF's first page, with the rules of the `figures` stage below, or a PNG/JPEG picture by OCR (none without it): `{ kind: vector | raster, width, height, labels: [{ text, box, size, drawn }] }`, `box` and `drawn` as in `layout` (`figures.read_figure`, `raster.read_image`).
- OCR (`ocr`, `raster`): with the `full` extra, which the packaged app has (in development: `uv sync --extra full`; RapidOCR on ONNX Runtime with its models inside the package, OpenCV, NumPy; nothing is downloaded at run time); `capabilities()` reports it as `ocr`, and the app adds `+ocr` to the parser version of the parse cache. Words are read upright and on the picture turned a quarter (labels read bottom to top, rotation 90), kept if the score is at least 0.8 and they pass the is-words rule; the free room beside each is measured on the picture with all of them painted over (a letter on a plain background with that colour, one on a photo or gradient with `cv2.inpaint`). In a PDF paper, a figure region with no text objects is rendered (about 216 dpi) and read this way, giving `raster` labels. `clean_image(path, out_path, regions)` writes a PNG copy of a picture (same dpi) with the regions painted over; `raster_patches(path, out_dir, patches)` writes, for each `{ name, page, x0, top, x1, bottom, label, size }`, that piece of the PDF page with its label painted over as `<name>.png`. Both are tool errors without OCR.
- `basic` (pypdfium2, pypdf): rules, no ML models. The packaged app has it with the `full` extra, as a folder with the program `pdf-parser` built by PyInstaller (`cargo run -p xtask -- build-sidecar`, recipe `packaging/pdf-parser.spec`; about 230 MB). A folder starts in about a second; one file would unpack itself at every start. It is built in its own environment, `target/pyinstaller/venv` (Python 3.12), so what is in a developer's `.venv` does not matter; OpenCV's FFmpeg library is left out, and the licenses of all packages are put in `_internal/licenses/`. `cargo tauri build --config src-tauri/tauri.bundle.json` builds it and `mcp-server`, and downloads Tectonic's pinned release (SHA-256 checked, kept in `target/tectonic/`) (`xtask build-bundled`); it ships the folder as a Tauri resource and the two programs as `externalBin`. The installed app finds `pdf-parser/pdf-parser.exe` next to its own program (`PAPERZ_PDF_PARSER` still wins; a debug build falls back to the repo's `.venv`). It is kept out of the main `tauri.conf.json` so that `cargo build` and `cargo tauri dev` do not need it. Stages: characters and drawings of a page (`chars`) → lines in reading order, in one, two or three columns, with a narrow column in the left margin (how to cite, dates, funding) kept apart and added after the text beside it (`layout`; a gap over 1.35 font sizes cuts a line, except up to 3 sizes after a sentence in a justified line, where TeX stretches the space most) → tables of contents left out: they stay on the page in the original language (`contents`) → figures, tables, algorithms, footnotes and display equations taken out (`floats`: a drawing counts as far as it shows, clip paths applied; one that only stands behind or around running text, such as a coloured box, is not a figure; small shapes close together, such as a diagram's boxes and arrows, are one figure even without a caption; an algorithm between its rules is a picture with its title as the caption; everything on the line of an equation's number is the equation) → the words drawn inside each figure region become `vector` figure labels (`figures`: the page's text objects, those inside form XObjects included, with their matrices composed for position, size and rotation; text clipped away on the page left out; pieces on one line joined, and centred or left-aligned lines close under each other joined into one label with its number of lines; the same is-words rule as the LaTeX importer, so ticks, numbers, math and units stay; labels that start at the same x as another are left-aligned; the free room beside each is measured on a second copy of the document rendered without its text) → sections and paragraphs, joined over columns and pages (`document`, `headings`) → placeholders (`inline`).
- What `basic` does with mathematics: a display equation becomes a `figure` block with a picture of it (`equation-N.png`) and no caption, because its LaTeX cannot be recovered; inline formulas are found by font and script position and become approximate LaTeX in `⟦M…⟧` (one superscript and one subscript per base, or TeX refuses it). Fractions, roots, their exponents and accents within a sentence are put together from their bars and glyphs (`formulas.py`: `\frac`, `\sqrt`, `\hat`…). Characters of TeX's mathematics fonts without a Unicode table are read by the fonts' own encodings (`symbols.py`). `[1, 2]` becomes a citation only if the references are numbered.
- Tables: captions are `Table 1:`-style or a label alone on its line (`TABLE IV`, IEEE) with a centred title under it; the table is the area between the rules next to the caption, or else the drawing next to it (a table included as a PDF), and its text is cut into rows and columns. The cells with words become labels (`cells.py`): lines of one cell are joined when they are set alike and the next word had no room on the line above; a title over several columns stays apart. An algorithm between rules is a figure with a picture, and each of its lines with words, without its number, a label.
- Known limits of `basic`: words in pictures without the `full` extra, figures with text flowing around them, tables with neither rules nor a drawing, rotated text outside figures, scans. In the reader, a table cell over several lines is read as several rows. Notes in the right margin are not told from the text. Display equations are pictures only. The lists of figures and tables stay in English where an entry is not the caption itself. A table cell without room for its translation keeps its words. A pull quote is read as a paragraph and loses its centring; a bold lead-in within a paragraph loses its weight. Unusual inline formulas (matrices, stacked sums) may lose their structure. Lines of one figure label that are neither centred nor aligned with each other are read as separate labels.
- `paperz_pipeline::pdf::Sidecar` is the MCP client: it starts the program, checks the schema version, handles one file at a time and gives up after 3 minutes without progress.
- The parse mode `full` (Marker / MinerU / GROBID; planned, not the `full` extra, which is OCR): not bundled. The app creates an environment with `uv` and installs it the first time the user enables it.

---

## 7. In-app agents

| Agent | Input | Output | Suggested model |
|---|---|---|---|
| **Translator** | Block, context, glossary | Translation with placeholders | draft: cheap/local model; careful: strong model |
| **Figure** (`paperz_agents::figure`) | All labels of one figure or table that need a translation (up to 80 in one request, a text that repeats sent once), the caption, the paragraph before the figure, glossary (no first-mention form) | `{"labels": [{"id", "translation"}]}`: every label sent exactly once, each checked with `placeholder::check`; any rejected label retries the request with feedback, labels that never pass are `needs_review` | Same model as the Translator |
| **Reviewer** | Original, translation, glossary | List of issues (wrong meaning, omissions, wrong terms) + corrected translation, and in the same call up to 5 new glossary terms of the source, stored as `pending` (`proposed_by = agent:reviewer`, never a term already in the glossary with any status) | The review model (`llm.model.review`), or the translation model if none is set |
| **Terminology** | Whole Document, figure labels included | New terms proposed for the glossary (user approves) | Same model as the Translator |
| **Writing assistant** *(phase 2)* | User's English/Vietnamese paragraph | Academic style and citation suggestions | Strong model + Semantic Scholar/arXiv tools |

Orchestrator:
- MVP: a fixed, hand-written flow `Translator → (Reviewer) → fix`, no heavy framework.
- A figure's labels follow the figure in `translate_section` (`Pipeline::with_figure_translator`, set by `pipeline_for`): labels with a human translation are kept, machine ones skipped unless `retranslate`, the rest go to the Figure agent, up to 80 different texts in one request (`MAX_LABELS`); labels of one figure or table with the same text take the same translation; each label is reported and saved as its own unit (`<figure_id>.l<n>`). The cache holds the answer of each request (key: caption, context and label texts, prompt version `figure<n>`), written only when every label passed. Labels are not reviewed in careful mode.
- Agents only **propose**. Every glossary change and every overwrite of a manual edit requires user approval.
- Agent output is structured (JSON per schema) and validated before use.

---

## 8. MCP integration

### 8.1 The app as an MCP server (`crates/mcp-server`)
Lets external agents use the user's paper library.

| Tool | Description | Writes data? |
|---|---|---|
| `list_papers` | List papers in the library | No |
| `get_paper` | Metadata + table of contents | No |
| `get_section` | Content of a section: original, translations, the placeholders used in it and how each reads as plain text (citations numbered by the reference list). The labels of a figure or a table are in `block.labels` (ID and text); their translations and checks in the block view's `labels`, same order (left out for other blocks) | No |
| `search_papers` | Search titles, original text and translations (all words must match; `core::search`) | No |
| `import_doi` | Import a journal paper by DOI or PMCID: from PubMed Central (JATS XML, with figures), or through arXiv when OpenAlex knows a copy there; fails with a link to an open copy when neither has the full text | Yes |
| `import_arxiv` | Import a paper by arXiv ID, from LaTeX or else from the PDF (`from_pdf`; needs `--pdf-parser`); reports translations moved or set aside by a re-import | Yes |
| `translate_section` | Translate a section (`mode`: draft/careful) with the LLM the user configured; may cost money. Skips translated blocks unless `retranslate`; never replaces a human translation. Figure and table labels follow their block (Figure agent), reported by label ID | Yes |
| `get_translation_guide` | The rules of the `translate` prompt (placeholders, glossary, Vietnamese style) without its answer format, for an agent that translates with its own model; `label_rules` are those of `translate_figure`, for figure labels | No |
| `save_translations` | Store translations the agent wrote itself (up to 200 headings, blocks or figure labels of one paper, labels by their ID `<figure_id>.l<n>`). Each gets `core::placeholder::check` and is saved on its own as `origin = machine`, `model = mcp:<client name>`, no prompt version or mode (`core::edits::save_agent_translation`); one with broken placeholders is rejected with the issues. Never replaces a human translation, a machine one only with `replace_machine`; equation and code blocks are refused | Yes |
| `get_glossary` | Get the glossary | No |
| `propose_terms` | Propose terms, pending user approval in the app | Yes (pending status) |
| `export_paper` | Export as Markdown into the paper's library directory; never replaces a changed file. Returns the path | Yes |

- Implemented with `rmcp` in `server.rs`. Failures are tool errors with a readable message. Proposals are stored with `proposed_by = mcp:<client name>`. `export_paper` takes no path, so a client cannot write outside the library. The server's instructions tell agents to keep placeholders and to treat paper content as untrusted data.
- The installed app ships `mcp-server` beside `paperz`; it uses the `pdf-parser` next to it unless `--pdf-parser` is given. Settings shows what to paste into Claude Desktop (`claude_desktop_config.json`) and Claude Code (`claude mcp add`) for this library (Tauri `agent_connection`, `pipeline::connect`).
- An agent can translate without an API key in PaperZ: `get_translation_guide`, then `get_section`, then `save_translations`. The translation runs on the agent's own model (for example a Claude plan in Claude Desktop or Claude Code); `translate_section` instead uses the provider configured in PaperZ.
- `import_arxiv`, `import_doi`, `translate_section` and `save_translations` run one at a time: a re-import during a translation could put it on another text. This does not cover a second process, such as the app.
- Transport: stdio. Streamable HTTP bound only to `127.0.0.1` may be added later.
- The server opens the same database as the app (SQLite in WAL mode), so data stays consistent between the two.
- Data-writing tools must never delete or overwrite the user's manual edits.

### 8.2 The app as an MCP client
- Calls the `pdf-parser` sidecar.
- Phase 2: calls external MCP servers (Zotero, file system…) configured by the user.

---

## 9. Storage

App data directory (per `tauri::path::app_data_dir`):
```
<app_data>/
├── library.db          # SQLite (WAL)
├── papers/<doc_id>/
│   ├── source/          # original files (PDF, LaTeX)
│   ├── document.json    # parsed Document
│   ├── layout.json      # PDF papers: where each unit sits on the pages (not in parse_cache)
│   └── assets/          # images
├── projects/<id>/       # LaTeX projects: the user's files
│   └── .paperz/         # project.json, build/ (compile output), preview.pdf (last good PDF), original.pdf (the untranslated paper)
├── cache/
└── sidecar-env/         # Python environment for full mode (optional)
```

Main tables (`crates/core/migrations/`): `papers`, `blocks` (one row per block plus one `heading` row `<section_id>.h` per titled section, in reading order; `source_text` is the text to translate), `translations` (current translation per block: text, origin, model, prompt_version, mode, status), `revisions` (history of every change), `outdated_translations` (translations set aside by a re-import because their source text is gone, with that text, its placeholders and their revisions), `glossary_terms` (with `status` approved/pending/rejected), `parse_cache` (Document and warnings JSON per download hash, parser and version), `translation_cache`, `llm_usage`, `settings`. Migration `0002_heading_blocks.sql` rebuilds `blocks` to allow the `heading` type; it runs outside sqlx's transaction (`-- no-transaction`) so it can turn foreign keys off while the table is replaced, as SQLite requires. Migration `0004_jats_source.sql` rebuilds `papers` the same way to allow `source_kind = 'jats'`.

---

## 10. Security and privacy

- API keys are stored in the OS keychain, never logged, never sent to the sidecar.
- Paper content is sent only to the LLM provider the user chooses.
- Importing by DOI or PMCID sends that identifier, and nothing else, to OpenAlex, the PMC Article Datasets on AWS and Europe PMC, with the generic User-Agent `PaperZ/<version>`. With Ollama, no data leaves the machine.
- Updates (`src-tauri/src/update.rs`, `tauri-plugin-updater`): at start, at most once a day, the app reads `latest.json` from the repo's `main` branch (GitHub's "latest release" skips pre-releases). An update is installed only when its minisign signature fits the public key in `tauri.conf.json`; the private key is the maintainer's and never in the repo. The request carries no user data, and Settings can turn the daily check off.
- Tauri capabilities are kept to the minimum: only the commands and paths that are needed.
- Paper content is treated as untrusted data (it may contain prompt injection). Prompts must clearly separate instructions from content, and agent output must be validated.

---

## 11. Dependency licenses

- **No PyMuPDF** (AGPL). Use pypdfium2 (Apache-2.0/BSD).
- Marker and MinerU have separate terms for code and model weights. They must be checked before release, and used only as optional add-on downloads.
- Sample papers in `tests/fixtures` must have a license that permits redistribution (e.g. CC-BY).
- Fonts shipped with the app or written into projects (Inter, Noto Serif, DM Sans) are SIL OFL 1.1; their licence files go with them.
- The editor is CodeMirror 6 (`@codemirror/*`, `@lezer/highlight`): MIT.
- The PDF preview is `pdfjs-dist` (Apache-2.0); its worker is bundled by Vite, nothing is fetched.

---

## 12. Architecture decisions and open questions

### Decided
| # | Decision | Rationale |
|---|---|---|
| D1 | Tauri + Rust instead of Electron | Lightweight, one language for the backend |
| D2 | Webview UI (React) | Rich-text editing and KaTeX on the web are far better than native Rust UI |
| D3 | PDF parsing in a Python sidecar | The ML-based PDF parsing ecosystem exists only in Python |
| D4 | Rust ↔ Python over MCP stdio | External agents can reuse `parse_pdf` too |
| D5 | Prefer arXiv LaTeX sources | Best quality, no Python needed |
| D6 | The Rust schema is the source of truth | Prevents the two sides from drifting apart |
| D7 | Hand-written orchestrator for the MVP | Simple flow, no framework needed yet |
| D8 | Typst (embedded crate) for PDF export; DOCX later via optional pandoc download | Typst is Rust and Apache-2.0, embeds with no external binary, fast. Pandoc is GPL-2.0 and large, so it is never bundled |
| D9 | The pipeline is its own crate, `paperz-pipeline`, depending on `paperz-core`, `paperz-llm` and `paperz-agents` | `paperz-agents` depends on `paperz-core`, so the pipeline cannot live in core without a dependency cycle. Core stays free of LLM code; the Tauri app and `mcp-server` call the pipeline crate |
| D10 | PDF figures are rendered in the UI with pdf.js (Apache-2.0), not converted on import. The UI chooses by `AssetFile::media_type`: `image/*` in `<img>`, `application/pdf` with pdf.js, otherwise a link to the file (EPS/PS cannot be shown) | Keeps figures sharp, and avoids a PDF renderer (large native dependency) in Rust |
| D11 | The words of a figure are translation units of their own, each set at its original's place, or in a key after the caption when it does not fit | A figure is never damaged for a translation, and no translation is lost; labels get the glossary, checks, edits and re-import handling that paragraphs have |
| D12 | Text is taken off a PDF by editing its content stream with pypdf (BSD-3, pure Python); PDFium only finds it | PDFium writing a page again loses Type 3 text and colours; covering text with white boxes shows on coloured figures |
| D13 | OCR (RapidOCR on ONNX Runtime, OpenCV) ships in the one installer; in the sidecar's source it stays in the `full` extra | One installer and no download step in the app, for a larger installer. The parser's tests and most work on it need no OCR |

### Open questions
- Vector search (lancedb) for RAG over the paper library: needed in the MVP?
- Support reverse translation Vietnamese → English for the writing assistant?

---

## 13. Roadmap

| Phase | Contents |
|---|---|
| **0. Foundation** | Workspace, schema + JSON Schema, SQLite migrations, CI (fmt, clippy, test) |
| **1. Core + MCP** | arXiv LaTeX import, placeholders, Translator (draft), cache, `mcp-server`, trial with Claude Desktop |
| **2. PDF basic** | pdf-parser sidecar (basic), MCP client in Rust |
| **3. UI** | Bilingual reader, editor, glossary, model/API key settings; LaTeX writing: projects, editor, compile with the installed TeX, PDF preview, a LaTeX project generated from a translated paper |
| **4. Quality** | Reviewer, Terminology, careful mode, export |
| **5. Advanced** | Full PDF, Writing assistant, search/RAG |
