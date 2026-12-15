//! Finding the installed TeX and the engine's command line (`paperz_pipeline::tex`).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use paperz_pipeline::tex::args::{engine_args, engine_env};
use paperz_pipeline::tex::discover::{
    Distribution, candidate_dirs, discover, discover_in, parse_version,
};

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn reads_miktex_version() {
    let out = "MiKTeX-pdfTeX 4.23 (MiKTeX 25.12)\n© 1982 D. E. Knuth, © 1996-2024 Hàn Thế Thành\n";
    assert_eq!(
        parse_version(out),
        Some((Distribution::Miktex, "25.12".to_owned()))
    );
}

#[test]
fn reads_tex_live_version() {
    let out = "pdfTeX 3.141592653-2.6-1.40.27 (TeX Live 2025)\nkpathsea version 6.4.1\n";
    assert_eq!(
        parse_version(out),
        Some((Distribution::TexLive, "2025".to_owned()))
    );
}

#[test]
fn rejects_unknown_version_output() {
    assert_eq!(parse_version("garbage"), None);
    assert_eq!(parse_version(""), None);
}

#[test]
fn path_entries_come_first_without_duplicates() {
    let a = PathBuf::from("first-dir");
    let b = PathBuf::from("second-dir");
    let path = ok(std::env::join_paths([&a, &b, &a]));
    let dirs = candidate_dirs(Some(&path), None, None);
    assert_eq!(dirs[0], a);
    assert_eq!(dirs[1], b);
    assert_eq!(dirs.iter().filter(|d| **d == a).count(), 1);
}

#[test]
fn no_path_still_lists_standard_dirs() {
    let dirs = candidate_dirs(None, None, Some(Path::new("LAD")));
    assert!(!dirs.is_empty());
    let unique: std::collections::BTreeSet<_> = dirs.iter().collect();
    assert_eq!(unique.len(), dirs.len());
}

fn has(args: &[OsString], flag: &str) -> bool {
    args.iter().any(|a| a == OsStr::new(flag))
}

#[test]
fn miktex_engine_args() {
    let out = Path::new("proj").join(".paperz").join("build");
    let main = Path::new("main.tex");
    let args = engine_args(Distribution::Miktex, &out, main);
    for flag in [
        "-interaction=nonstopmode",
        "-synctex=1",
        "-c-style-errors",
        "-disable-write18",
        "-max-print-line=10000",
    ] {
        assert!(has(&args, flag), "missing {flag}");
    }
    let mut dir_flag = OsString::from("-output-directory=");
    dir_flag.push(&out);
    assert!(args.contains(&dir_flag));
    assert!(!has(&args, "-file-line-error"));
    assert!(!has(&args, "-no-shell-escape"));
    assert_eq!(args.last().map(OsString::as_os_str), Some(main.as_os_str()));
    assert!(engine_env(Distribution::Miktex).is_empty());
}

#[test]
fn tex_live_engine_args() {
    let out = Path::new("build");
    let main = Path::new("main.tex");
    let args = engine_args(Distribution::TexLive, out, main);
    for flag in [
        "-interaction=nonstopmode",
        "-synctex=1",
        "-file-line-error",
        "-no-shell-escape",
    ] {
        assert!(has(&args, flag), "missing {flag}");
    }
    assert!(!has(&args, "-c-style-errors"));
    assert!(!has(&args, "-disable-write18"));
    assert_eq!(args.last().map(OsString::as_os_str), Some(main.as_os_str()));
    assert_eq!(
        engine_env(Distribution::TexLive),
        vec![(OsString::from("max_print_line"), OsString::from("10000"))]
    );
}

#[tokio::test]
async fn empty_dir_has_no_tex() {
    let dir = ok(tempfile::tempdir());
    assert_eq!(discover_in(&[dir.path().to_path_buf()]).await, None);
}

#[tokio::test]
#[ignore = "needs TeX installed on this machine"]
async fn discovers_real_tex() {
    let tex = discover().await;
    assert!(tex.is_some(), "no TeX found");
    if let Some(tex) = tex {
        assert!(tex.has("pdflatex"));
        assert!(tex.has("xelatex"));
        eprintln!("{tex:?}");
    }
}
