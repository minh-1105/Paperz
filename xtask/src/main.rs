//! Repo maintenance tasks.
//!
//! - `cargo run -p xtask -- gen-schema`          write the JSON Schemas in `schema/`
//! - `cargo run -p xtask -- gen-schema --check`  fail if one is out of date (for CI)
//! - `cargo run -p xtask -- build-sidecar`       build the PDF sidecar program the app ships
//! - `cargo run -p xtask -- build-bundled`       build the sidecar and `mcp-server`, and fetch
//!   Tectonic, for the app
//! - `cargo run -p xtask -- release-files <notes.txt>`  after a signed `cargo tauri build`:
//!   write `SHA256SUMS.txt` beside the bundles and `latest.json` in the repo root
//!
//! `schema/document.schema.json` is the Document contract shared with the PDF sidecar.
//! `schema/api.schema.json` holds the types the desktop app returns to its UI; `ui` generates
//! its TypeScript types from it (`pnpm gen-types`).

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail};
use paperz_core::edits::{HumanSave, SetAside};
use paperz_core::glossary::storage::{StoredTerm, TermInput};
use paperz_core::labels::LabelMode;
use paperz_core::library::{PaperOverview, PaperSummary, SectionView};
use paperz_core::projects::{FileEntry, ProjectMeta};
use paperz_core::search::SearchResults;
use paperz_core::translation::TranslationMode;
use paperz_pipeline::config::LlmSettings;
use paperz_pipeline::connect::AgentConnection;
use paperz_pipeline::folders::{FolderChoice, FolderScan};
use paperz_pipeline::pdf::PageProgress;
use paperz_pipeline::pdf_project::{FromPdf, ReadEdits};
use paperz_pipeline::projects::{FromPaper, OpenedTex, ProjectCompile};
use paperz_pipeline::source_project::FromSource;
use paperz_pipeline::summary::ImportSummary;
use paperz_pipeline::terminology::TermsReport;
use paperz_pipeline::tex::config::TexSettings;
use paperz_pipeline::tex::synctex::{PdfSpot, SourceSpot};
use paperz_pipeline::update::{UpdateInfo, UpdateProgress};
use paperz_pipeline::xliff::ImportXliff;
use paperz_pipeline::{BlockReport, TranslateEvent};
use schemars::JsonSchema;

/// Every type the app sends to its UI. Only its `$defs` are used by the UI; the struct
/// itself is a way to put them in one schema.
#[allow(dead_code)]
#[derive(JsonSchema)]
struct Api {
    paper_summary: PaperSummary,
    paper_overview: PaperOverview,
    section_view: SectionView,
    import_summary: ImportSummary,
    page_progress: PageProgress,
    translation_mode: TranslationMode,
    translate_event: TranslateEvent,
    block_report: BlockReport,
    llm_settings: LlmSettings,
    human_save: HumanSave,
    label_mode: LabelMode,
    set_aside: SetAside,
    stored_term: StoredTerm,
    term_input: TermInput,
    terms_report: TermsReport,
    search_results: SearchResults,
    tex_settings: TexSettings,
    agent_connection: AgentConnection,
    project_meta: ProjectMeta,
    file_entry: FileEntry,
    project_compile: ProjectCompile,
    from_paper: FromPaper,
    opened_tex: OpenedTex,
    from_source: FromSource,
    from_pdf: FromPdf,
    read_edits: ReadEdits,
    import_xliff: ImportXliff,
    pdf_spot: PdfSpot,
    source_spot: SourceSpot,
    update_info: UpdateInfo,
    update_progress: UpdateProgress,
    folder_scan: FolderScan,
    folder_choice: FolderChoice,
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["gen-schema"] => gen_schema(false),
        ["gen-schema", "--check"] => gen_schema(true),
        ["build-sidecar"] => build_sidecar(),
        ["build-bundled"] => {
            build_sidecar()?;
            build_mcp_server()?;
            fetch_tectonic()
        }
        ["release-files", notes] => release_files(Path::new(notes)),
        _ => bail!(
            "usage: cargo run -p xtask -- gen-schema [--check] | build-sidecar | build-bundled \
             | release-files <notes.txt>"
        ),
    }
}

fn gen_schema(check: bool) -> anyhow::Result<()> {
    let schemas = [
        (
            "document.schema.json",
            paperz_core::schema::document_json_schema(),
        ),
        (
            "api.schema.json",
            serde_json::Value::from(schemars::schema_for!(Api)),
        ),
    ];
    let mut stale = Vec::new();
    for (name, schema) in schemas {
        let path = repo_root().join("schema").join(name);
        let mut expected = serde_json::to_string_pretty(&schema)?;
        expected.push('\n');
        if check {
            let actual = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?
                .replace("\r\n", "\n");
            if actual == expected {
                eprintln!("{} is up to date", path.display());
            } else {
                stale.push(path.display().to_string());
            }
        } else {
            std::fs::write(&path, expected)
                .with_context(|| format!("writing {}", path.display()))?;
            eprintln!("wrote {}", path.display());
        }
    }
    if !stale.is_empty() {
        bail!(
            "out of date: {}; run `cargo run -p xtask -- gen-schema`",
            stale.join(", ")
        );
    }
    Ok(())
}

/// Builds `sidecars/pdf-parser`, OCR included, into a folder with its program
/// (`packaging/pdf-parser.spec`) with PyInstaller, through `uv`, and puts it where
/// `cargo tauri build` takes it from: `src-tauri/binaries/pdf-parser/`. The app looks for it
/// in the folder next to its own program (`paperz_pipeline::pdf::bundled_parser`).
fn build_sidecar() -> anyhow::Result<()> {
    let root = repo_root();
    let work = root.join("target").join("pyinstaller");
    let dist = work.join("dist");
    let status = Command::new("uv")
        .current_dir(root.join("sidecars").join("pdf-parser"))
        // An environment of its own, so what is in a developer's `.venv` does not matter.
        .env("UV_PROJECT_ENVIRONMENT", work.join("venv"))
        .args(["run", "--exact", "--no-default-groups"])
        // RapidOCR's package does not support later versions.
        .args(["--python", "3.12"])
        .args(["--extra", "full", "--group", "package", "pyinstaller"])
        .args(["--noconfirm", "--clean", "--log-level", "WARN"])
        .arg("--distpath")
        .arg(&dist)
        .arg("--workpath")
        .arg(work.join("build"))
        .arg(Path::new("packaging").join("pdf-parser.spec"))
        .status()
        .context("running uv; is it installed? (see requirements.md)")?;
    if !status.success() {
        bail!("PyInstaller failed: {status}");
    }
    let target = root.join("src-tauri").join("binaries").join("pdf-parser");
    if target.exists() {
        std::fs::remove_dir_all(&target)
            .with_context(|| format!("removing the earlier {}", target.display()))?;
    }
    copy_dir(&dist.join("pdf-parser"), &target)?;
    eprintln!("wrote {}", target.display());
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    for entry in std::fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Builds `mcp-server` (release) for `cargo tauri build` to ship beside the app, so Claude
/// Desktop or Claude Code can be pointed at it (`paperz_pipeline::connect`).
fn build_mcp_server() -> anyhow::Result<()> {
    let root = repo_root();
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&root)
        .args(["build", "--release", "-p", "mcp-server"])
        .status()
        .context("running cargo build")?;
    if !status.success() {
        bail!("building mcp-server failed: {status}");
    }
    let built = root
        .join("target")
        .join("release")
        .join(format!("mcp-server{}", std::env::consts::EXE_SUFFIX));
    bundle(&built, "mcp-server")
}

/// The Tectonic release the app ships, the TeX it compiles with when the machine has no MiKTeX
/// or TeX Live (`paperz_pipeline::tex::discover::tectonic`).
const TECTONIC_VERSION: &str = "0.17.0";

/// Tectonic's release archive for each target the app is packaged on, with its SHA-256.
const TECTONIC_ASSETS: &[(&str, &str, &str)] = &[(
    "x86_64-pc-windows-msvc",
    "tectonic-0.17.0-x86_64-pc-windows-msvc.zip",
    "f61ce51f0b0ade1015b7de7ef368541c5424e9756ecbd0d7af97d6d48030845f",
)];

/// Downloads Tectonic's release for this host (kept in `target/tectonic/`), checks its hash,
/// and ships the program beside the app.
fn fetch_tectonic() -> anyhow::Result<()> {
    let triple = host_triple()?;
    let Some((_, asset, sha256)) = TECTONIC_ASSETS.iter().find(|(t, _, _)| *t == triple) else {
        bail!("no Tectonic release is pinned for {triple}: add it to TECTONIC_ASSETS in xtask");
    };
    let dir = repo_root()
        .join("target")
        .join("tectonic")
        .join(TECTONIC_VERSION);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let archive = dir.join(asset);
    if !archive.is_file() || hash_of(&archive)? != *sha256 {
        let url = format!(
            "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%40{TECTONIC_VERSION}/{asset}"
        );
        eprintln!("downloading {url}");
        let status = Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--output",
            ])
            .arg(&archive)
            .arg(&url)
            .status()
            .context("running curl")?;
        if !status.success() {
            bail!("downloading Tectonic failed: {status}");
        }
        let got = hash_of(&archive)?;
        if got != *sha256 {
            let _ = std::fs::remove_file(&archive);
            bail!("{asset} has SHA-256 {got}, expected {sha256}");
        }
    }
    let status = Command::new("tar")
        .current_dir(&dir)
        .arg("-xf")
        .arg(asset)
        .status()
        .context("running tar")?;
    if !status.success() {
        bail!("unpacking {asset} failed: {status}");
    }
    let program = dir.join(format!("tectonic{}", std::env::consts::EXE_SUFFIX));
    bundle(&program, "tectonic")
}

/// Where a release's files are downloaded from.
const RELEASES: &str = "https://github.com/minh-1105/Paperz/releases/download";

/// Writes the two files a release needs beside its installers: `SHA256SUMS.txt` (which
/// `install.ps1` checks) and `latest.json` (which installed apps read from `main`), with the
/// text of `notes` as what the app shows.
fn release_files(notes: &Path) -> anyhow::Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let bundles = repo_root().join("target").join("release").join("bundle");
    let notes = std::fs::read_to_string(notes)
        .with_context(|| format!("reading {}", notes.display()))?
        .replace("\r\n", "\n");
    let mut sums = String::new();
    let mut platforms = serde_json::Map::new();
    let files = [
        ("nsis", format!("PaperZ_{version}_x64-setup.exe")),
        ("msi", format!("PaperZ_{version}_x64_en-US.msi")),
    ];
    for (kind, name) in files {
        let file = bundles.join(kind).join(&name);
        sums.push_str(&format!("{}  {name}\n", hash_of(&file)?));
        let sig = bundles.join(kind).join(format!("{name}.sig"));
        let signature = std::fs::read_to_string(&sig).with_context(|| {
            format!(
                "reading {}: was the build signed (tauri.release.json)?",
                sig.display()
            )
        })?;
        let entry = serde_json::json!({
            "signature": signature.trim(),
            "url": format!("{RELEASES}/v{version}/{name}"),
        });
        // An app updates with the kind of installer it came from; the plain key is for one
        // that does not know.
        if kind == "nsis" {
            platforms.insert("windows-x86_64".to_owned(), entry.clone());
        }
        platforms.insert(format!("windows-x86_64-{kind}"), entry);
    }
    let latest = serde_json::json!({
        "version": version,
        "notes": notes.trim(),
        "platforms": platforms,
    });
    for (path, text) in [
        (bundles.join("SHA256SUMS.txt"), sums),
        (
            repo_root().join("latest.json"),
            serde_json::to_string_pretty(&latest)? + "\n",
        ),
    ] {
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        eprintln!("wrote {}", path.display());
    }
    Ok(())
}

/// The SHA-256 of a file, in hex.
fn hash_of(path: &Path) -> anyhow::Result<String> {
    use sha2::Digest;

    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let digest = sha2::Sha256::digest(&bytes);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Copies `built` to `src-tauri/binaries/<name>-<target triple>[.exe]`, where Tauri's
/// `externalBin` takes it from (`src-tauri/tauri.bundle.json`).
fn bundle(built: &Path, name: &str) -> anyhow::Result<()> {
    let exe = std::env::consts::EXE_SUFFIX;
    let target = repo_root()
        .join("src-tauri")
        .join("binaries")
        .join(format!("{name}-{}{exe}", host_triple()?));
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::copy(built, &target)
        .with_context(|| format!("copying {} to {}", built.display(), target.display()))?;
    eprintln!("wrote {}", target.display());
    Ok(())
}

/// The target triple Tauri names an external program by: rustc's host.
fn host_triple() -> anyhow::Result<String> {
    let out = Command::new("rustc")
        .arg("-vV")
        .output()
        .context("running rustc -vV")?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(|host| host.trim().to_owned())
        .context("rustc -vV printed no host")
}

fn repo_root() -> PathBuf {
    // xtask lives at <root>/xtask.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
