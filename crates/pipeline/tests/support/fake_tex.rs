//! A stand-in for `pdflatex`, `xelatex`, `bibtex` and `biber` in the compile tests.
//!
//! Copied by the tests to `<tmp>/bin/<program>(.exe)`. It finds `fake-tex.json` by walking
//! up from its working directory. The script maps a program name to a list of actions,
//! one per call of that program (the last one repeats). Each call is appended to
//! `fake-tex.calls` (next to the script) as one JSON line, then the action runs:
//! - `fail_if_contains`: `{"file", "text", "log"}`: if `file` (relative to the cwd) contains
//!   `text`, write `log` as `main.log` in the output folder and exit 1;
//! - `require_dirs`: folders (relative to the output folder) that must exist, else exit 1;
//! - `write`: files to write, relative to `-output-directory=` for engines, else the cwd;
//! - `spawn_child`: start a sleeping copy of itself and write its pid to `fake-child.pid`;
//! - `sleep_ms`, then exit with `code` (default 0).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use serde_json::{Value, json};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--sleep-child") {
        std::thread::sleep(Duration::from_secs(120));
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("fake-tex: {e}");
            ExitCode::from(101)
        }
    }
}

fn run(args: &[String]) -> Result<u8, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let script_path = find_script(&cwd).ok_or("fake-tex.json not found")?;
    let root = script_path.parent().ok_or("script has no parent")?;
    let script: Value =
        serde_json::from_str(&fs::read_to_string(&script_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;

    let program = args
        .first()
        .map(Path::new)
        .and_then(Path::file_stem)
        .and_then(|s| s.to_str())
        .ok_or("no program name")?
        .to_owned();
    let calls_path = root.join("fake-tex.calls");
    let previous = fs::read_to_string(&calls_path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|c| c["program"] == program.as_str())
        .count();

    let record = json!({
        "program": program,
        "args": &args[1..],
        "cwd": cwd.to_string_lossy(),
        "bibinputs": std::env::var("BIBINPUTS").ok(),
    });
    let mut calls = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&calls_path)
        .map_err(|e| e.to_string())?;
    writeln!(calls, "{record}").map_err(|e| e.to_string())?;

    let actions = script[&program].as_array().cloned().unwrap_or_default();
    let Some(action) = actions.get(previous).or_else(|| actions.last()).cloned() else {
        return Ok(0);
    };

    let out_dir = args
        .iter()
        .find_map(|a| a.strip_prefix("-output-directory="))
        .map(PathBuf::from)
        .map(|p| if p.is_absolute() { p } else { cwd.join(p) })
        .unwrap_or_else(|| cwd.clone());

    if let Some(check) = action["fail_if_contains"].as_object() {
        let file = check
            .get("file")
            .and_then(Value::as_str)
            .unwrap_or("main.tex");
        let text = check
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let source = fs::read_to_string(cwd.join(file)).unwrap_or_default();
        if !text.is_empty() && source.contains(text) {
            let log = check.get("log").and_then(Value::as_str).unwrap_or_default();
            fs::write(out_dir.join("main.log"), log).map_err(|e| e.to_string())?;
            return Ok(1);
        }
    }
    if let Some(dirs) = action["require_dirs"].as_array() {
        for dir in dirs.iter().filter_map(Value::as_str) {
            if !out_dir.join(dir).is_dir() {
                return Ok(1);
            }
        }
    }
    if let Some(files) = action["write"].as_object() {
        for (name, content) in files {
            let path = out_dir.join(name);
            fs::write(&path, content.as_str().unwrap_or_default())
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    if action["spawn_child"].as_bool() == Some(true) {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let child = std::process::Command::new(exe)
            .arg("--sleep-child")
            .spawn()
            .map_err(|e| e.to_string())?;
        fs::write(root.join("fake-child.pid"), child.id().to_string())
            .map_err(|e| e.to_string())?;
    }
    if let Some(ms) = action["sleep_ms"].as_u64() {
        std::thread::sleep(Duration::from_millis(ms));
    }
    Ok(action["code"]
        .as_u64()
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(0))
}

fn find_script(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .map(|d| d.join("fake-tex.json"))
        .find(|p| p.is_file())
}
