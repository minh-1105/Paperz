//! Repo maintenance tasks.
//!
//! - `cargo run -p xtask -- gen-schema`          write `schema/document.schema.json`
//! - `cargo run -p xtask -- gen-schema --check`  fail if the file is out of date (for CI)

use std::path::PathBuf;

use anyhow::{Context, bail};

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
        _ => bail!("usage: cargo run -p xtask -- gen-schema [--check]"),
    }
}

fn gen_schema(check: bool) -> anyhow::Result<()> {
    let path = repo_root().join("schema").join("document.schema.json");
    let mut expected = serde_json::to_string_pretty(&paperz_core::schema::document_json_schema())?;
    expected.push('\n');

    if check {
        let actual = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?
            .replace("\r\n", "\n");
        if actual != expected {
            bail!(
                "{} is out of date; run `cargo run -p xtask -- gen-schema`",
                path.display()
            );
        }
        eprintln!("{} is up to date", path.display());
    } else {
        std::fs::write(&path, expected).with_context(|| format!("writing {}", path.display()))?;
        eprintln!("wrote {}", path.display());
    }
    Ok(())
}

fn repo_root() -> PathBuf {
    // xtask lives at <root>/xtask.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
