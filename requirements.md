# Development requirements

Tools needed to build and test the project. Versions listed are the minimum supported; the "Verified" column records what the reference dev machine (Windows 11) runs.

When you add a tool or raise a minimum version, update this file in the same PR.

## System

| Tool | Minimum | Verified | Used for | Install |
|---|---|---|---|---|
| Git | 2.40 | 2.54.0 | Source control | https://git-scm.com |
| Rust toolchain (stable, `x86_64-pc-windows-msvc`) with `rustfmt`, `clippy` | 1.88 (edition 2024, `rmcp`); 1.92 for `src-tauri` (Tauri 2.13) | 1.100.0 | All Rust crates, `src-tauri` | https://rustup.rs |
| MSVC C++ build tools (Windows) | VS 2022 | VS Community 2022 | Linking Rust on Windows | Visual Studio Installer → "Desktop development with C++" |
| WebView2 runtime (Windows) | — | 158.0 | Tauri webview | Preinstalled on Windows 11 |
| Node.js | 20 | 26.13.1 | UI build (Vite) | https://nodejs.org |
| pnpm | 9 | 11.5.2 | UI package manager | `npm install -g pnpm` |
| Python | 3.11 | 3.12.0 | `sidecars/pdf-parser` | https://python.org |
| uv | 0.5 | 0.13.6 | Python env and dependency management | https://docs.astral.sh/uv |

On Linux, Tauri also needs the WebKitGTK system packages; see https://tauri.app/start/prerequisites/.

## Cargo tools

| Tool | Minimum | Used for | Install |
|---|---|---|---|
| `tauri-cli` | 2.0 | `cargo tauri dev` / `cargo tauri build` | `cargo install tauri-cli --version "^2" --locked` |
| `sqlx-cli` (SQLite only) | 0.9 | Creating and running migrations in `crates/core/migrations/` | `cargo install sqlx-cli --no-default-features --features sqlite,rustls --locked` |
| `cargo-insta` | 1.40 | Reviewing snapshot test changes (`cargo insta review`) | `cargo install cargo-insta --locked` |

## Project-local tools (no global install)

These are installed per project by the package managers, not globally:

- Python: `pytest`, `ruff`, `pyright` — dev dependencies of `sidecars/pdf-parser`, installed by `uv sync`. The manual end-to-end check from Rust also starts the sidecar with `uv`.
- UI: ESLint, TypeScript, Vitest — dev dependencies in `ui/package.json`, installed by `pnpm install`.

## Optional

| Tool | Used for |
|---|---|
| Ollama | Running local LLMs for `draft` mode and manual testing without an API key |

## Not needed as separate installs

- Typst: used as a Rust library (`typst` crate) for PDF export, pulled in by Cargo. No `typst` CLI is required.
- Pandoc: only an optional runtime download for DOCX export (later phase). Not a development requirement.
