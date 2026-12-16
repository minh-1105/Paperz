# PaperZ

PaperZ is a desktop app for reading scientific papers in English and translating them into Vietnamese. It runs on your own computer: the library, translations and glossary stay on disk, and paper text goes only to the LLM provider you pick. If your machine has no MiKTeX or TeX Live, PaperZ compiles with the Tectonic it ships, which downloads the TeX packages a document needs the first time (package files only, nothing from your papers).

It is also becoming a place to write LaTeX. You will be able to edit `.tex` projects, compile them with the TeX already on your machine, and turn a translated paper into a LaTeX project you can export as PDF.

## Who it is for

One researcher or student on their own computer who reads English papers and wants Vietnamese versions of them. Expect long sessions of close reading and editing on a desktop.

## What you can do with it

- Add papers from arXiv (LaTeX source, or the PDF when that is all arXiv has) or from a PDF on your disk.
- Read the original and the translation side by side, block by block.
- Translate one section at a time, in draft mode or in careful mode (careful adds a reviewer), and watch each block arrive.
- Fix a translation in place. Math, citations and references are locked, so an edit cannot break them.
- Approve or reject glossary terms that the agents suggest. A term reaches the glossary only after you approve it.
- See translations that were set aside after a re-import, because the original text under them changed.
- Choose the model for each mode and store API keys in the OS keychain.
- Write LaTeX: file tree, editor, compile, PDF preview, and an error list that jumps to the line.

PaperZ also ships an MCP server, so an external agent such as Claude Desktop or Claude Code can search, read and translate papers in the same library. The agent can translate with its own model and store the result with `save_translations`, so a Claude plan is enough and PaperZ needs no API key. PaperZ checks each translation the same way it checks its own: the locked math, citations and references must all be there, and a translation you wrote is never replaced. The installed app includes the MCP server, and Settings → "Translate with your own Claude" shows exactly what to paste into Claude Desktop or Claude Code, with a Copy button. By hand, Claude Desktop's `claude_desktop_config.json` needs this, with the folder of your PaperZ library (the app's data folder, `app.paperz.desktop`):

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

Then ask it, for example, to translate section 2 of a paper into Vietnamese. The MCP server has been tested with an in-memory client but not yet with Claude Desktop.

<!--## Design rules

- Black and white only. Status is shown by shape (outline style, marks), never by colour. No dark mode yet.
- The workspace is laid out like Overleaf: an icon rail, a side panel and two panes with a divider (the app is moving to this layout now). There is no OS title bar; the app draws round window buttons at the top right.
- Paper text is set in Noto Serif, the interface in Inter and the PaperZ name in the title bar in DM Sans. All three fonts ship with the app, so nothing is downloaded.
- The interface is in Vietnamese by default, with English as the second language.
- There is no AI chat box.-->

## Status

Early. The backend works: arXiv and PDF import, the translation pipeline, the glossary and the MCP server. Translation has only run against test doubles so far, not a real model. The desktop UI has its shell, the bilingual reader and the Add paper screen. Translating, editing, the glossary screen, settings and LaTeX writing are still to come in the app. The plan for them is in [`docs/superpowers/specs/`](docs/superpowers/specs/).

## Building it

PaperZ is a Tauri app: a Rust backend and a React interface in a native window, with a Python sidecar that parses PDFs. Install the tools in [`requirements.md`](requirements.md), then:

```bash
cd ui && pnpm install && cd ..
cargo tauri dev          # run the app
cargo test --workspace   # Rust tests
```

[`agents.md`](agents.md) lists every command (UI, Python sidecar, MCP server) and the rules for contributing. [`architecture.md`](architecture.md) explains how the parts fit together.

## License

MIT OR Apache-2.0.
