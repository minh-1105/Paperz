//! What TeX the app found, and the compile timeout setting (`paperz_pipeline::tex::config`).

use std::path::Path;

use paperz_core::library::Library;
use paperz_core::settings;
use paperz_pipeline::tex::config::{
    DEFAULT_TIMEOUT_SECS, TexConfigError, compile_timeout, set_compile_timeout, status_of,
};
use paperz_pipeline::tex::{Distribution, Engine, TexInstall};

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn touch(dir: &Path, program: &str) {
    let name = if cfg!(windows) {
        format!("{program}.exe")
    } else {
        program.to_owned()
    };
    ok(std::fs::write(dir.join(name), b""));
}

#[test]
fn status_lists_programs_present() {
    let dir = ok(tempfile::tempdir());
    for program in ["pdflatex", "lualatex", "bibtex", "synctex"] {
        touch(dir.path(), program);
    }
    let install = TexInstall {
        bin_dir: dir.path().to_path_buf(),
        distribution: Distribution::TexLive,
        version: "2025".into(),
        cache_dir: None,
    };
    let status = status_of(Some(install.clone()));
    assert_eq!(status.install, Some(install));
    assert_eq!(status.engines, [Engine::PdfLatex, Engine::LuaLatex]);
    assert!(status.bibtex && status.synctex && !status.biber);
}

#[test]
fn tectonic_stands_for_xelatex_and_bibtex_only() {
    let dir = ok(tempfile::tempdir());
    touch(dir.path(), "tectonic");
    let install = TexInstall {
        bin_dir: dir.path().to_path_buf(),
        distribution: Distribution::Tectonic,
        version: "0.17.0".into(),
        cache_dir: Some(dir.path().join("cache")),
    };
    let status = status_of(Some(install));
    assert_eq!(status.engines, [Engine::XeLatex]);
    assert!(status.bibtex && !status.biber && !status.synctex);
}

#[test]
fn no_install_lists_nothing() {
    let status = status_of(None);
    assert!(status.install.is_none() && status.engines.is_empty());
    assert!(!status.bibtex && !status.biber && !status.synctex);
}

async fn library() -> (tempfile::TempDir, Library) {
    let dir = ok(tempfile::tempdir());
    let library = ok(Library::open(dir.path()).await);
    (dir, library)
}

#[tokio::test]
async fn timeout_defaults_and_saves() {
    let (_dir, library) = library().await;
    let store = library.store();
    assert_eq!(ok(compile_timeout(store).await), DEFAULT_TIMEOUT_SECS);
    ok(set_compile_timeout(store, 90).await);
    assert_eq!(ok(compile_timeout(store).await), 90);
}

#[tokio::test]
async fn timeout_out_of_bounds_is_refused() {
    let (_dir, library) = library().await;
    let store = library.store();
    ok(set_compile_timeout(store, 120).await);
    for secs in [5, 1000] {
        let refused = set_compile_timeout(store, secs).await;
        assert!(matches!(refused, Err(TexConfigError::TimeoutOutOfRange(s)) if s == secs));
    }
    assert_eq!(ok(compile_timeout(store).await), 120);
}

#[tokio::test]
async fn bad_timeout_reads_as_default() {
    let (_dir, library) = library().await;
    let store = library.store();
    for bad in ["soon", "3", "99999"] {
        ok(settings::set(store, "tex.compile_timeout_secs", bad).await);
        assert_eq!(ok(compile_timeout(store).await), DEFAULT_TIMEOUT_SECS);
    }
}
