# TeX compile runner and bundled fonts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** PaperZ compiles a LaTeX project with the TeX installed on the machine (MiKTeX or TeX Live), without `latexmk` or Perl, and can put Noto Serif into a project so Vietnamese compiles anywhere with XeLaTeX.

**Architecture:** A new module `paperz_pipeline::tex` (pipeline, not core: `process-wrap` needs Rust 1.88 and `core` stays at 1.85). It finds TeX, runs engine → bibtex/biber → engine until no rerun is asked (≤ 4 engine passes) inside a process group / job object with one timeout for the whole compile, and parses the log into messages. Fonts are embedded with `include_bytes!` and written into `fonts/` of a project. No UI, no Tauri command in this plan.

**Tech Stack:** Rust 2021, tokio, `process-wrap` 11.1 (already in the lockfile via `rmcp`), thiserror, schemars, tempfile (tests).

**Spec:** `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` (§3, §4.2, §5.3, §6.2, §7, §9).

## Global Constraints

- Library code: `thiserror`, no `unwrap()`/`expect()` (workspace lints warn; clippy `-D warnings`), log with `tracing`, never paper content at `info`+.
- No network anywhere in this module. Only local processes.
- Engine flags always: `-interaction=nonstopmode`, `-synctex=1`, `-output-directory=<project>/.paperz/build`, file:line errors on, shell escape off, long log lines.
  - TeX Live: `-file-line-error -no-shell-escape`, env `max_print_line=10000`.
  - MiKTeX: `-c-style-errors -disable-write18 -max-print-line=10000`.
- At most 4 engine passes per compile. One timeout covers the whole compile (default 60 s). On timeout or when the compile future is dropped, the whole process tree is killed.
- Build output only in `<project>/.paperz/build/`; the user's files are never written by a compile.
- Fonts: Noto Serif static TTF, OFL-1.1, files `NotoSerif-{Regular,Bold,Italic,BoldItalic}.ttf` from `https://raw.githubusercontent.com/notofonts/notofonts.github.io/main/fonts/NotoSerif/hinted/ttf/`, with `OFL.txt` beside them.
- New dependency for `paperz-pipeline`: `process-wrap = { version = "11.1", default-features = false, features = ["tokio1", "job-object", "process-group", "kill-on-drop"] }` (Apache-2.0 OR MIT; already approved via rmcp). State it in the PR.
- Commits: Conventional Commits, no `Co-Authored-By`, **ask the user before each commit**.

## Review Focus

1. A project whose main file `\include`s files in subfolders (`sections/a.tex`): with `-output-directory`, TeX fails to write `build/sections/a.aux` unless that folder exists. The runner mirrors the project's folders into the build dir before the first pass (test in Task 4).
2. TeX not installed, or only partly (engine present, `bibtex` missing): discovery returns `None`; a missing bib tool gives `CompileError::ToolMissing("bibtex")`, not a panic or a silent success (tests in Tasks 2 and 4).
3. A compile that hangs (MiKTeX waiting on a package-install dialog, `\loop` without end): the timeout fires, the status is `TimedOut`, no engine process is left running (test in Task 4 with a fake that sleeps, and a check that its child is gone).
4. Log lines from a real distribution (wrapped, nested `(./file.tex` groups, `! LaTeX Error: File 'x.sty' not found.` with no file:line form): every error in the recorded fixtures becomes a message with severity `Error` (Task 3 fixtures from both distributions).
5. Paths with spaces and Vietnamese letters (`C:\Users\Minh Tú\Luận văn`): every path is passed as a separate `OsString` argument, never through a shell (Task 4 test with such a project folder).

---

### Task 1: Bundled Noto Serif fonts

**Files:**
- Create: `crates/pipeline/assets/fonts/NotoSerif-{Regular,Bold,Italic,BoldItalic}.ttf`, `crates/pipeline/assets/fonts/OFL.txt` (download from the URL in Global Constraints; `OFL.txt` from `https://raw.githubusercontent.com/notofonts/latin-greek-cyrillic/main/OFL.txt`, check it names Noto Serif / The Noto Project Authors)
- Create: `crates/pipeline/src/tex/mod.rs`, `crates/pipeline/src/tex/fonts.rs`
- Modify: `crates/pipeline/src/lib.rs` (add `pub mod tex;`)
x
- Test: `crates/pipeline/tests/tex_fonts.rs`

**Interfaces:**
- Produces:
  - `pub const FONT_DIR: &str = "fonts";`
  - `pub fn install_fonts(project_dir: &Path) -> Result<Vec<PathBuf>, std::io::Error>` — writes the four TTFs and `OFL.txt` into `<project_dir>/fonts/`, creating it; overwrites only files with these exact names; returns written paths.
  - `pub const FONTSPEC_PREAMBLE: &str` — exactly:
    ```latex
    \usepackage{fontspec}
    \setmainfont{NotoSerif}[Path=fonts/, Extension=.ttf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]
    ```

- [ ] **Step 1: Write the failing tests** — `installs_four_fonts_and_license` (files exist, sizes equal the embedded bytes, first 4 bytes of each TTF are `00 01 00 00`), `keeps_other_files_in_fonts_dir` (a pre-existing `fonts/mine.otf` is untouched), `preamble_points_at_installed_files` (every `*-<Style>` in `FONTSPEC_PREAMBLE` matches an installed file name).
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test tex_fonts` — expected: FAIL (module missing).
- [ ] **Step 3: Download the five files, implement `fonts.rs`** with `include_bytes!` for each file.
- [ ] **Step 4: Run** the tests — expected: PASS.
- [ ] **Step 5: Ask the user, then commit** `feat(pipeline): bundle Noto Serif for LaTeX projects`.

### Task 2: Find TeX and build engine arguments

**Files:**
- Create: `crates/pipeline/src/tex/discover.rs`, `crates/pipeline/src/tex/args.rs`
- Test: `crates/pipeline/tests/tex_discover.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum Engine { PdfLatex, XeLatex, LuaLatex }          // program names pdflatex, xelatex, lualatex
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  #[serde(rename_all = "snake_case")]
  pub enum Distribution { Miktex, TexLive }
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
  pub struct TexInstall { pub bin_dir: PathBuf, pub distribution: Distribution, pub version: String }
  pub fn candidate_dirs(path_var: Option<&OsStr>, home: Option<&Path>, local_app_data: Option<&Path>) -> Vec<PathBuf>;
  pub fn parse_version(output: &str) -> Option<(Distribution, String)>;
  pub async fn discover() -> Option<TexInstall>;           // reads env, runs `<engine> --version` with a 10 s timeout
  pub async fn discover_in(dirs: &[PathBuf]) -> Option<TexInstall>;
  impl TexInstall { pub fn program(&self, name: &str) -> PathBuf; pub fn has(&self, name: &str) -> bool; }
  pub fn engine_args(dist: Distribution, out_dir: &Path, main: &Path) -> Vec<OsString>;
  pub fn engine_env(dist: Distribution) -> Vec<(OsString, OsString)>;
  ```
- `candidate_dirs` order: every `PATH` entry, then (Windows) `<LOCALAPPDATA>\Programs\MiKTeX\miktex\bin\x64`, `C:\Program Files\MiKTeX\miktex\bin\x64`, each `C:\texlive\<year>\bin\windows` newest year first; (Linux) `/usr/bin`, `/usr/local/texlive/<year>/bin/x86_64-linux`; (macOS) `/Library/TeX/texbin`. Duplicates removed, order kept.
- `program` appends `.exe` on Windows. `discover_in` picks the first dir where `pdflatex` exists and `--version` parses.

- [ ] **Step 1: Write the failing tests**
  - `parse_version("MiKTeX-pdfTeX 4.23 (MiKTeX 25.12)\n…") == Some((Miktex, "25.12"))`
  - `parse_version("pdfTeX 3.141592653-2.6-1.40.27 (TeX Live 2025)\n…") == Some((TexLive, "2025"))`
  - `parse_version("garbage") == None`
  - `candidate_dirs` keeps PATH order first and removes duplicates.
  - `engine_args(Miktex, out, main)` contains exactly `-interaction=nonstopmode`, `-synctex=1`, `-c-style-errors`, `-disable-write18`, `-max-print-line=10000`, `-output-directory=<out>`, and ends with `main`; for `TexLive` contains `-file-line-error`, `-no-shell-escape` and neither MiKTeX flag; `engine_env(TexLive)` has `("max_print_line","10000")`, `engine_env(Miktex)` is empty.
  - `discover_in(&[empty_tempdir])` returns `None`.
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test tex_discover` — FAIL.
- [ ] **Step 3: Implement** `discover.rs` and `args.rs`; add `process-wrap` to `crates/pipeline/Cargo.toml` and tokio feature `process` if not already enabled through the workspace.
- [ ] **Step 4: Run** — PASS. Also `cargo test -p paperz-pipeline --test tex_discover -- --ignored discovers_real_tex` (an `#[ignore]` test that calls `discover()` and asserts `Some`): PASS on the user's machine with `Miktex`.
- [ ] **Step 5: Ask, then commit** `feat(pipeline): find the installed TeX distribution`.

### Task 3: Log parser

**Files:**
- Create: `crates/pipeline/src/tex/log.rs`
- Create fixtures: `crates/pipeline/tests/data/tex-logs/{miktex-undefined-cs,miktex-missing-sty,miktex-citation,texlive-undefined-cs,texlive-overfull,rerun}.log` — record the MiKTeX ones by compiling tiny broken files on the user's machine; write the TeX Live ones from the TeX Live log format (same `file:line:` / `LaTeX Warning:` lines) and say so in a comment at the top of `log.rs` tests.
- Test: `crates/pipeline/tests/tex_log.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)] #[serde(rename_all = "snake_case")]
  pub enum Severity { Error, Warning, Info }
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
  pub struct LogMessage { pub severity: Severity, pub file: Option<String>, pub line: Option<u32>, pub message: String }
  pub fn parse_log(log: &str) -> Vec<LogMessage>;
  pub fn needs_rerun(log: &str) -> bool;
  ```
- Rules: `^(.+?):(\d+): (.+)$` → Error with file and line; `^! (.+)$` → Error (line from the next `^l\.(\d+)` within 10 lines, file `None`) unless already reported as file:line; `LaTeX Warning: …( on input line (\d+))?\.` → Warning; `Package <p> Warning: …` → Warning (first line, continuation lines starting with `(<p>)` joined); `^(Overfull|Underfull) \\[hv]box .* at lines? (\d+)` → Info. Order kept, exact duplicates dropped. `needs_rerun`: `Rerun to get`, `Label(s) may have changed`, `Please rerun LaTeX`, `(rerunfilecheck)` with `Rerun`, `Please (re)run Biber` returns false (biber is handled by the runner).

- [ ] **Step 1: Write the failing tests** — one per fixture with the exact expected messages, e.g. `miktex-missing-sty` → `[LogMessage { severity: Error, file: Some("./main.tex"), line: Some(3), message: "LaTeX Error: File `nosuch.sty' not found." }]`; `rerun` → `needs_rerun == true`; a clean log → `parse_log` empty and `needs_rerun == false`; a duplicate error twice in the log → reported once.
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test tex_log` — FAIL.
- [ ] **Step 3: Implement** `log.rs`.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Ask, then commit** `feat(pipeline): read TeX logs into messages`.

### Task 4: The compile runner

**Files:**
- Create: `crates/pipeline/src/tex/compile.rs`
- Create: `crates/pipeline/tests/support/fake_tex.rs` and in `crates/pipeline/Cargo.toml` a `[[bin]] name = "fake-tex"`, `path = "tests/support/fake_tex.rs"`, `test = false`, `doc = false`
- Test: `crates/pipeline/tests/tex_compile.rs`

**Interfaces:**
- Consumes: `TexInstall`, `Engine`, `engine_args`, `engine_env` (Task 2); x.
- Produces:
  ```rust
  pub const BUILD_DIR: &str = ".paperz/build";
  pub const MAX_ENGINE_PASSES: u8 = 4;
  pub struct CompileRequest { pub project_dir: PathBuf, pub main_file: PathBuf /* relative */, pub engine: Engine, pub timeout: Duration }
  #[derive(Serialize, JsonSchema)] #[serde(rename_all = "snake_case")]
  pub enum CompileStatus { Success, Failed, TimedOut }
  #[derive(Serialize, JsonSchema)]
  pub struct CompileOutcome { pub status: CompileStatus, pub pdf: Option<PathBuf>, pub synctex: Option<PathBuf>,
      pub messages: Vec<LogMessage>, pub log: String, pub engine_passes: u8, pub ran: Vec<String> /* program names in order */, pub millis: u64 }
  #[derive(Debug, thiserror::Error)]
  pub enum CompileError { #[error("main file not found: {0}")] MainMissing(PathBuf),
      #[error("{0} is not installed")] ToolMissing(String), #[error(transparent)] Io(#[from] std::io::Error) }
  pub async fn compile(tex: &TexInstall, req: &CompileRequest) -> Result<CompileOutcome, CompileError>;
  ```
- Algorithm (the part tests do not fully pin):
  1. Check `main_file` exists and stays inside `project_dir` (else `MainMissing`). Create `BUILD_DIR` and mirror every subfolder of the project (skip `.paperz`) into it.
  2. Pass loop: run engine (cwd = `project_dir`). After pass 1: if `build/<stem>.bcf` exists → run `biber --input-directory <project_dir> --output-directory <build> <stem>` (cwd = build); else if `build/<stem>.aux` contains `\bibdata{` → run `bibtex <stem>` with cwd = build and `BIBINPUTS=<project_dir><path-list-sep>` (MiKTeX: also `-include-directory=<project_dir>`). Then run the engine again. Then while `needs_rerun(log)` and passes < 4, run the engine.
  3. Stop the loop early when the log has an `Error` message; status `Failed`. Status `Success` when the last engine exit code is 0 and the PDF exists.
  4. Every child is spawned through `process-wrap` (`JobObject` on Windows, `ProcessGroup` on Unix, `KillOnDrop`), stdin null, stdout/stderr discarded (the `.log` file is the source). `tokio::time::timeout` wraps the whole loop; on elapse kill the current child and return `TimedOut` with whatever log exists.
  5. `log` = contents of `build/<stem>.log` read lossily (UTF-8 with replacement), `messages = parse_log(&log)`.
- `fake_tex.rs`: finds `fake-tex.json` by walking up from its cwd; looks up its own program name (`argv[0]` file stem: `pdflatex`, `xelatex`, `bibtex`, `biber`); appends `{"program","args","cwd","bibinputs"}` (the `BIBINPUTS` env value or null) as one JSON line to `fake-tex.calls`; performs the scripted action for this call index: write named files (paths relative to the `-output-directory` argument, or cwd for bibtex/biber), `sleep_ms`, spawn a sleeping child when `spawn_child` is set (writing its pid to `fake-child.pid`), then exit with `code`. The test copies the built binary (`env!("CARGO_BIN_EXE_fake-tex")`) to `<tmp>/bin/pdflatex(.exe)`, `bibtex(.exe)` etc. and builds `TexInstall { bin_dir, distribution: TexLive, version: "test" }`.

- [ ] **Step 1: Write the failing tests** (each with a fake script):
  - `single_pass_success`: engine writes `main.pdf`, `main.synctex.gz`, a clean `main.log` → `Success`, `engine_passes == 1`, `ran == ["pdflatex"]`, `pdf` points into `.paperz/build/`.
  - `bibtex_then_two_passes`: pass 1 writes `main.aux` with `\bibdata{refs}` → `ran == ["pdflatex","bibtex","pdflatex"]`; the recorded bibtex call has cwd = build dir, args ending in `main`, and `bibinputs` starting with the project dir.
  - `biber_when_bcf_exists`: `ran` contains `biber` with `--input-directory <project>`.
  - `rerun_until_stable`: passes 1–2 log `LaTeX Warning: Label(s) may have changed. Rerun to get cross-references right.`, pass 3 clean → `engine_passes == 3`.
  - `stops_at_four_passes`: every pass asks to rerun → `engine_passes == 4`.
  - `error_stops_and_fails`: log has `./main.tex:12: Undefined control sequence.` and exit 1 → `Failed`, one pass, message line 12.
  - `timeout_kills_tree`: engine `sleep_ms: 30000`, `spawn_child: true`, `timeout: 1s` → `TimedOut` within 5 s, and the pid in `fake-child.pid` is no longer running (Windows: `OpenProcess` via `tasklist /FI "PID eq n"` output check; Unix: `kill -0` fails).
  - `mirrors_subfolders`: project has `sections/a.tex` → `.paperz/build/sections/` exists before pass 1 (fake asserts the folder and exits 1 if missing).
  - `path_with_spaces_and_vietnamese`: project dir `Luận văn của Tú/` → `Success`; recorded args contain the full path unsplit.
  - `missing_main_file` → `Err(MainMissing)`; `missing_bibtex` (no `bibtex` in bin dir, aux asks for it) → `Err(ToolMissing("bibtex"))`.
  - `#[ignore] real_xelatex_vietnamese`: a temp project with `install_fonts` + `FONTSPEC_PREAMBLE` + text `Tiếng Việt có dấu: ắ ằ ẳ ẵ ặ đ ơ ư` and one `\cite` with a `refs.bib`, compiled with `discover()` and `XeLatex` → `Success`, PDF > 1 kB, `ran` contains `bibtex`.
- [ ] **Step 2: Run** `cargo test -p paperz-pipeline --test tex_compile` — FAIL.
- [ ] **Step 3: Implement** `compile.rs` and `fake_tex.rs` per the algorithm above.
- [ ] **Step 4: Run** the tests — PASS; then `cargo test -p paperz-pipeline --test tex_compile -- --ignored` on the user's machine — PASS (this is the real proof that MiKTeX without Perl works and the bundled font renders Vietnamese).
- [ ] **Step 5: Ask, then commit** `feat(pipeline): compile LaTeX projects with the installed TeX`.

### Task 5: Docs and full check

**Files:**
- Modify: `docs/superpowers/specs/2026-12-15-workspace-and-latex-design.md` §7 (runner lives in `paperz-pipeline::tex` because of `process-wrap`'s Rust 1.88; timeout covers the whole compile), `architecture.md` (new writing section: the runner, flags, build dir, fonts; §13 writing in this phase), `agents.md` repo map (`crates/pipeline` now also "TeX compile, bundled fonts") and the commands list (`cargo test -p paperz-pipeline --test tex_compile -- --ignored  # compile with the real TeX`).
- Modify: `handoff.md` is written by the handoff skill at the end of the session, not here.

- [ ] **Step 1:** Update the docs above.
- [ ] **Step 2: Run the full check** — `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run -p xtask -- gen-schema --check`; UI and sidecar untouched. All pass.
- [ ] **Step 3: Ask, then commit** `docs: TeX compile runner and bundled fonts`.
