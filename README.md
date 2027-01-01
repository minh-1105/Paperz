<p align="center">
  <img src="src-tauri/icons/source/app-icon.svg" alt="PaperZ logo" width="112" height="112">
</p>

<h1 align="center">PaperZ</h1>

<p align="center"><strong>Read, translate and typeset scientific papers, English → Vietnamese, on your own computer.</strong></p>

<p align="center">
  <a href="https://github.com/minh-1105/Paperz/releases"><img src="https://img.shields.io/github/v/release/minh-1105/Paperz?include_prereleases&label=release" alt="Release"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-black" alt="License"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-black" alt="Platform">
</p>

PaperZ is a desktop app for people who read English research papers and want faithful Vietnamese versions of them. It imports a paper, translates it block by block with the language model you choose, lets you check and correct every block next to the original, and produces a translated PDF that keeps the paper's own layout. For now it translates only from English into Vietnamese; other languages will come in a later update.

Your library, translations and glossary stay on your disk. Paper text is sent only to the model provider you pick.

<p align="center">
  <img src="docs/screenshots/pdfs-side-by-side.png" alt="PaperZ showing a paper's original PDF on the left and its Vietnamese translation on the right, in the same layout">
</p>
<p align="center"><sub>The original PDF and the translated one, side by side. Paper: [*Representations as Language: An Information-Theoretic Framework for Interpretability*](https://arxiv.org/abs/2406.02449) by Henry Conklin and Kenny Smith, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); the Vietnamese translation was made with PaperZ.</sub></p>

## Download

**From PowerShell**, in one command. It downloads the newest release, checks it against the release's `SHA256SUMS.txt`, and installs it for your user account (no administrator rights needed):

```powershell
irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1 | iex
```

**From Command Prompt (cmd)**, the same thing through PowerShell:

```bat
powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1 | iex"
```

To pick a version, or only download and check the installer without running it (in PowerShell):

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1))) -Version v0.1.0
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/minh-1105/Paperz/main/install.ps1))) -DownloadOnly
```

The script is [`install.ps1`](install.ps1) in this repository; read it before running it if you prefer.

**By hand**: get `PaperZ_<version>_x64-setup.exe` (or the `.msi`) from the [Releases page](https://github.com/minh-1105/Paperz/releases).

> [!NOTE]
> PaperZ is in preview, and the installer is not code-signed yet. Windows SmartScreen may warn when you run a downloaded installer: choose **More info → Run anyway**. Each release has a `SHA256SUMS.txt` so you can check the download.

## Features

**Import**
- arXiv papers by ID, from their LaTeX source, or from the PDF when that is all arXiv has.
- Open-access papers by DOI or PMCID.
- Any PDF on your disk.

**Translate**
- Section by section, with each block shown as it arrives. A reviewer pass checks and corrects every block.
- Math, code, citations and cross-references are locked and never sent for translation, so they cannot be broken.
- The words inside figures (axis titles, legends, the boxes of a diagram) are translated too, each figure together with its caption. Words in screenshots and other pictures are read on your computer, with text recognition (OCR) that comes with the app. Numbers, math, units and code in a figure are left alone.
- A glossary keeps terms consistent. The agents only propose terms; nothing enters the glossary until you approve it.
- Works with OpenAI, Anthropic, Google Gemini or a local Ollama model. API keys are kept in the Windows Credential Manager.

**Review**
- The original and the translation side by side, block by block.
- Edit any translation in place. Your own edits are never overwritten by a later run.
- Under each figure, a list of its words shows the translation of each and where it will go. Edit one, or keep the original word.
- Rename or delete papers and LaTeX projects you no longer need, each on its own.
- After a re-import, translations whose source text changed are set aside for you to review, not silently reused.
- In a translated PDF made from a paper's PDF, edit the translations in `main.tex`, where each block sits below its English original, then save them back as your own with one button. PaperZ checks every formula and citation first and never replaces a translation you changed in the app without asking. With MiKTeX or TeX Live, clicking a block in the PDF opens its line in `main.tex`.
- Three themes in Settings: black and white (the default), ivory paper and night. PDF pages stay white, as printed.

**Publish**
- A translated PDF in the paper's original layout: written into the paper's own LaTeX source when there is one, or laid over the original PDF pages when there is only a PDF.
- One step from a partly translated paper to its translated PDF: tick **Translate the missing blocks first**, and PaperZ translates what is still in English, showing each block as it arrives, then makes the PDF.
- Figures in the translated PDF, one choice per paper:
  - **Translate in the figure**: each translation takes the place of the original word, at a size that fits. One that does not fit goes into a short key after the caption.
  - **Key only**: figures stay as they are, and all translations go into the key.
  - **Keep figures as they are**: only captions are translated.
- The translated PDF and the original side by side while you read, scrolling together page by page. Each side zooms on its own: its − and + buttons, Ctrl and the mouse wheel, or a pinch on the touchpad over it; drag with the left button to move the pages.
- Links in a PDF work in every PDF view: contents lines and `\ref` jump to their page, **Back** returns, and web links open in your browser.
- Save a paper as an XLIFF 2.1 file to translate or review it in another translation tool, then read the file back. Formulas and citations travel as tags that cannot be deleted; for a PDF paper the file also carries where each block sits on its page.
- A built-in LaTeX workspace: file tree, editor and PDF preview.
- The editor suggests about 290 LaTeX commands as you type `\`, each with a one-line description, plus the labels, citation keys, images and `.tex` files of your project inside `\ref`, `\cite`, `\includegraphics` and `\input`, and the commands you define. It closes `(`, `[`, `{` and `$` for you, adds `\end{…}` when you press Enter after `\begin{…}`, colours each kind of LaTeX token, previews the formula at the cursor, and has a font size of its own in Settings.
- Open a `.tex` file on your computer and edit it where it is, or write a new one wherever you save it. Builds and the preview stay in PaperZ's data, so the folder gets no build files, and removing the project from the list leaves your files alone.
- Open a folder that holds an English LaTeX original and your Vietnamese translation as one project. You edit the translation and see both PDFs side by side; PaperZ never writes to the original. Clicking a section in the translation's outline moves the original to the same section, and **Save into the folder** puts the compiled PDF beside your `.tex`, replacing the `<name>.pdf` already there.
- The outline of the open `.tex`, from parts down to paragraphs, has its own pane under the file tree, which you can resize, fold and collapse.
- Ctrl+P opens any paper, project, file or section by typing part of its name.

**Compile**
- Pick pdfLaTeX, XeLaTeX or LuaLaTeX for each project, then press **Compile** or Ctrl+Enter. The open file is saved first. Auto compile, which runs 1.5 seconds after you stop typing, is off until you turn it on.
- PaperZ uses MiKTeX or TeX Live when one is installed. Without them, the bundled Tectonic compiles XeLaTeX with BibTeX and downloads the TeX packages it needs the first time. BibTeX or Biber and the extra passes run on their own when the paper needs them.
- Errors and warnings are listed under the PDF. Click one to open its file at that line; lines with errors are also marked in the editor, with the error written at the end of the line. A failed compile leaves the last good PDF on screen.
- With MiKTeX or TeX Live you can jump from a line of the source to its place in the PDF and back. Double-clicking a page also goes to its source.
- If a translation breaks the compile, PaperZ finds the blocks at fault (up to five) and leaves them in English, so the rest of the paper still compiles.
- Before a paper's own LaTeX source is compiled, PaperZ checks that it runs no Lua code and reads no files outside the project. Shell escape is always off, and each compile stops at the time limit set in Settings (60 seconds by default).

## What it looks like

The bilingual reader, block by block, with the contents of the paper on the left:

![The reader: each English block on the left with its Vietnamese translation on the right, and a contents panel marking every section translated](docs/screenshots/reader.png)

The same in the night theme:

![The reader in the night theme](docs/screenshots/reader-night.png)

Making the translated PDF, with the missing blocks translated first:

![The New LaTeX project form, with the option to translate the 2 missing blocks first, then make the PDF](docs/screenshots/translate-first.png)

<sub>Paper shown: [*Representations as Language: An Information-Theoretic Framework for Interpretability*](https://arxiv.org/abs/2406.02449) by Henry Conklin and Kenny Smith, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); the Vietnamese translation was made with PaperZ.</sub>

## Using the glossary and the notes

### Glossary: decide how terms are translated

The glossary holds your choice for each term, and applies to every paper in the library. Open it with the **Glossary** button in the left rail; the number on the button is how many terms wait for your decision.

1. **Get terms.** A new library starts with a few common ones to decide on. To get more, open a section and press **Propose terms for this section** at the bottom of the panel: the model you chose in Settings reads the section and suggests terms. To add your own, type the English term and its Vietnamese translation at the top and press **Add**. Tick **Keep in English** for names that should not be translated, such as *Transformer*.
2. **Decide.** Press **Approve** or **Reject** on each proposed term. Only approved terms are used, and a rejected one is not proposed again. Terms you add yourself are approved at once. To change a term, delete it and add it again.
3. **Translate.** Press **Translate this section**. Each block is translated with the approved terms that occur in it. The first time a term appears, the translation gives the English term in parentheses after it. In the **PDFs side by side** view the button is **Translate**, and it translates every block of the paper that has no translation yet. The contents list marks the section being translated, and the status line gives an estimate of the time left; export the PDF again to see the result.

Approving a term does not change blocks that are already translated. To apply it to them, choose **Translate the whole section again** from the arrow beside **Translate this section**. If you edited blocks in that section, PaperZ asks whether to keep your edits.

### Notes: what to check

PaperZ writes these notes; they never become part of the translation or the PDF.

| Where | What it tells you |
|---|---|
| **?** under a translation | An automatic check found something to look at: numbers that differ from the original, a glossary term that was not used, a translation much longer or shorter than the original, text left in English, colloquial words, or wrong spacing. |
| **!** beside a block with a dashed outline | A formula or citation was lost in the translation, or its review did not finish properly. Read it against the original before you rely on it. |
| Under a term in the glossary | A short explanation of the term's meaning or of the suggested translation, and who proposed it. |
| Under a figure | The words in the figure, the translation of each, and whether it goes into the figure or into a key after the caption. |

To correct a translation, double-click it, edit, and press **Ctrl+Enter** to save. A note goes away once its cause is fixed.

## Translate with Claude, without an API key

PaperZ includes an [MCP](https://modelcontextprotocol.io) server. Claude Desktop or Claude Code can connect to it, read the papers in your library, translate them with your own Claude plan, and save the results back. PaperZ checks every translation it receives the same way it checks its own, and never replaces a translation you wrote.

In the app, open **Settings → Translate with your own Claude**. It shows the exact configuration to paste into Claude Desktop, or the command to run for Claude Code, with a Copy button. Then ask Claude, for example, to *"translate section 2 of the ResNet paper into Vietnamese"*.

<details>
<summary>Manual setup for Claude Desktop</summary>

Add this to `claude_desktop_config.json`, using your PaperZ install folder and library folder (the app's data folder, `app.paperz.desktop`):

```json
{
  "mcpServers": {
    "paperz": {
      "command": "<PaperZ install folder>/mcp-server",
      "args": ["--data-dir", "<your PaperZ library folder>"]
    }
  }
}
```

</details>

## Requirements

- Windows 10 or 11, x64.
- A model to translate with: an API key for one of the supported providers, a local Ollama model, or a Claude plan through the MCP server.
- Optional: [MiKTeX](https://miktex.org) or [TeX Live](https://tug.org/texlive). PaperZ uses them when present. Otherwise it compiles with the bundled [Tectonic](https://tectonic-typesetting.github.io), which supports XeLaTeX and BibTeX only and cannot jump between PDF and source.

## Known limits

- The words in pictures (screenshots, photos, scanned figures) are read by text recognition (OCR), which can miss or misread small or blurred ones.
- Papers read from a PDF come out less exact than papers with LaTeX source: unusual formulas inside a line of text can be misread, and a table cell without room for its translation keeps the English words.
- Scanned papers without a text layer cannot be imported.

## Privacy and network use

PaperZ connects to the network only for:

- the model provider you configure, which receives the text being translated;
- arXiv, OpenAlex and PubMed Central, when you import a paper from them;
- Tectonic's package bundle, only if you compile without MiKTeX or TeX Live. The first compile downloads the TeX packages it needs. Only package files are fetched; nothing from your papers is sent.

- GitHub, once a day when the app opens, to see whether there is a newer version (and to download it when you press **Update**). GitHub sees your IP address, as with any download; nothing about you or your papers is sent. Turn it off in **Settings → Version and updates**.

There is no telemetry and no account.

## Project status

PaperZ is early software, and the 0.x releases are previews. Import, translation, review, the glossary, the LaTeX workspace and layout-preserving PDF export all work end to end. Expect rough edges, and back up your library folder before upgrading. Only Windows builds are published for now.

Bug reports and suggestions are welcome in [Issues](https://github.com/minh-1105/Paperz/issues).

## Building from source

PaperZ is a [Tauri](https://tauri.app) app: a Rust backend, a React interface, and a Python sidecar that parses PDFs. Install the tools listed in [`requirements.md`](requirements.md), then:

```bash
cd ui && pnpm install && cd ..
cargo tauri dev                 # run the app in development mode
cargo test --workspace          # Rust tests

# full installer, with the PDF sidecar, MCP server and Tectonic bundled
cargo tauri build --config src-tauri/tauri.bundle.json
```

| Document | Contents |
|---|---|
| [`architecture.md`](architecture.md) | How the parts fit together: schema, pipeline, agents, MCP tools |
| [`agents.md`](agents.md) | Every command (Rust, UI, sidecar, MCP server) and the contribution rules |
| [`requirements.md`](requirements.md) | Toolchain versions |

## License

PaperZ is licensed under the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.

Bundled third-party components keep their own licenses, among them Be Vietnam Pro, Literata, JetBrains Mono, DM Sans and Noto Serif (SIL Open Font License 1.1), Tectonic (MIT), pypdfium2/PDFium (Apache-2.0 / BSD), pypdf (BSD), RapidOCR with the PaddleOCR models (Apache-2.0), ONNX Runtime (MIT), OpenCV (Apache-2.0) and GEOS (LGPL 2.1, as a separate library file). Some interface icons come from [Iconoir](https://github.com/iconoir-icons/iconoir) (MIT, © 2021 Luca Burgio; licence in `ui/src/shell/ICONOIR-LICENSE`). The licenses of everything in the PDF parser are in `pdf-parser/_internal/licenses` of the install folder.
