//! Compiling a project (`paperz_pipeline::projects::compile_project`) with `fake-tex`.

#[path = "support/place.rs"]
mod place;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use paperz_core::projects::Projects;
use paperz_pipeline::projects::{ProjectCompileError, compile_project, new_project, project_file};
use paperz_pipeline::tex::compile::{CompileError, CompileStatus};
use paperz_pipeline::tex::log::Severity;
use paperz_pipeline::tex::{Distribution, Engine, TexInstall};
use serde_json::{Value, json};

use place::place;

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

const CLEAN_LOG: &str = "This is fake TeX.\nOutput written on main.pdf (1 page).\n";
const ERROR_LOG: &str = "./main.tex:7: Undefined control sequence.\nl.7 \\foo\n";

struct Setup {
    _root: tempfile::TempDir,
    root: PathBuf,
    projects: Projects,
    id: String,
    tex: TexInstall,
}

impl Setup {
    /// fake `pdflatex` and `xelatex` running `script`, and a new pdfLaTeX project.
    fn new(script: Value) -> Self {
        let dir = ok(tempfile::tempdir());
        let root = dir.path().to_path_buf();
        let bin = root.join("bin");
        ok(fs::create_dir_all(&bin));
        for program in ["pdflatex", "xelatex"] {
            let name = if cfg!(windows) {
                format!("{program}.exe")
            } else {
                program.to_owned()
            };
            ok(place(env!("CARGO_BIN_EXE_fake-tex"), bin.join(name)));
        }
        ok(fs::write(root.join("fake-tex.json"), script.to_string()));
        let projects = Projects::new(root.join("projects"));
        let id = ok(new_project(&projects, "Paper", Engine::PdfLatex)).id;
        let tex = TexInstall {
            bin_dir: bin,
            distribution: Distribution::TexLive,
            version: "test".to_owned(),
            cache_dir: None,
        };
        Setup {
            _root: dir,
            root,
            projects,
            id,
            tex,
        }
    }

    fn programs_run(&self) -> Vec<String> {
        fs::read_to_string(self.root.join("fake-tex.calls"))
            .unwrap_or_default()
            .lines()
            .map(|l| ok(serde_json::from_str::<Value>(l))["program"].to_string())
            .collect()
    }
}

#[tokio::test]
async fn a_good_compile_becomes_the_preview() {
    let s = Setup::new(
        json!({"pdflatex": [{"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF good"}}]}),
    );
    let out = ok(compile_project(&s.projects, &s.tex, &s.id, Duration::from_secs(30)).await);
    assert_eq!(out.status, CompileStatus::Success);
    assert!(out.preview);
    assert_eq!(
        ok(s.projects.read_preview(&s.id)),
        Some(b"%PDF good".to_vec())
    );
}

#[tokio::test]
async fn a_failed_compile_keeps_the_last_preview() {
    let s = Setup::new(json!({"pdflatex": [
        {"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF good"}},
        {"write": {"main.log": ERROR_LOG, "main.pdf": "%PDF half"}, "code": 1}
    ]}));
    ok(compile_project(&s.projects, &s.tex, &s.id, Duration::from_secs(30)).await);
    let out = ok(compile_project(&s.projects, &s.tex, &s.id, Duration::from_secs(30)).await);
    assert_eq!(out.status, CompileStatus::Failed);
    assert!(out.preview, "the last good PDF is still there");
    assert_eq!(
        ok(s.projects.read_preview(&s.id)),
        Some(b"%PDF good".to_vec())
    );
    let error = out
        .messages
        .iter()
        .find(|m| m.severity == Severity::Error)
        .unwrap_or_else(|| panic!("no error in {:?}", out.messages));
    assert_eq!(error.file.as_deref(), Some("main.tex"));
    assert_eq!(error.line, Some(7));
}

#[tokio::test]
async fn a_failed_first_compile_has_no_preview() {
    let s = Setup::new(json!({"pdflatex": [{"write": {"main.log": ERROR_LOG}, "code": 1}]}));
    let out = ok(compile_project(&s.projects, &s.tex, &s.id, Duration::from_secs(30)).await);
    assert_eq!(out.status, CompileStatus::Failed);
    assert!(!out.preview);
}

#[tokio::test]
async fn the_project_engine_is_used() {
    let s =
        Setup::new(json!({"xelatex": [{"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF"}}]}));
    ok(s.projects.set_engine(&s.id, Engine::XeLatex));
    ok(compile_project(&s.projects, &s.tex, &s.id, Duration::from_secs(30)).await);
    assert_eq!(s.programs_run(), ["\"xelatex\""]);
}

#[tokio::test]
async fn a_missing_main_file_is_an_error() {
    let s = Setup::new(json!({}));
    ok(s.projects.delete(&s.id, "main.tex"));
    let err = compile_project(&s.projects, &s.tex, &s.id, Duration::from_secs(30)).await;
    assert!(matches!(
        err,
        Err(ProjectCompileError::Compile(CompileError::MainMissing(_)))
    ));
}

#[test]
fn log_files_become_project_paths() {
    let dir = Path::new(if cfg!(windows) {
        "C:\\data\\projects\\p"
    } else {
        "/data/projects/p"
    });
    assert_eq!(project_file("./main.tex", dir).as_deref(), Some("main.tex"));
    assert_eq!(project_file("main.tex", dir).as_deref(), Some("main.tex"));
    assert_eq!(
        project_file("./chapters\\intro.tex", dir).as_deref(),
        Some("chapters/intro.tex")
    );
    let inside = dir.join("chapters").join("a.tex");
    assert_eq!(
        project_file(&inside.to_string_lossy(), dir).as_deref(),
        Some("chapters/a.tex")
    );
    let outside = if cfg!(windows) {
        "C:\\texlive\\2025\\texmf-dist\\tex\\latex\\base\\article.cls"
    } else {
        "/usr/share/texlive/texmf-dist/tex/latex/base/article.cls"
    };
    assert_eq!(project_file(outside, dir), None);
    assert_eq!(project_file("../other.tex", dir), None);
    assert_eq!(project_file("", dir), None);
}

#[tokio::test]
async fn an_opened_folder_builds_outside_it() {
    let s = Setup::new(
        json!({"pdflatex": [{"write": {"main.log": ERROR_LOG, "main.pdf": "%PDF"}, "code": 1}]}),
    );
    let mine = s.root.join("mine");
    ok(fs::create_dir_all(&mine));
    ok(fs::write(
        mine.join("main.tex"),
        "\\documentclass{article}\n",
    ));
    let id = ok(s
        .projects
        .open_folder(&mine, "main.tex", Engine::PdfLatex, None))
    .id;
    let out = ok(compile_project(&s.projects, &s.tex, &id, Duration::from_secs(30)).await);
    assert_eq!(out.status, CompileStatus::Failed);
    let error = out
        .messages
        .iter()
        .find(|m| m.severity == Severity::Error)
        .unwrap_or_else(|| panic!("no error in {:?}", out.messages));
    assert_eq!(error.file.as_deref(), Some("main.tex"));
    let names: Vec<String> = ok(fs::read_dir(&mine))
        .map(|e| ok(e).file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["main.tex"], "the build stays in the library");
    assert!(s.projects.dir(&id).join(".paperz/build/main.log").is_file());
}

/// A new project compiles with the real TeX on this machine. Run with `-- --ignored`.
#[tokio::test]
#[ignore]
async fn compiles_a_new_project() {
    let tex = paperz_pipeline::tex::discover::discover()
        .await
        .unwrap_or_else(|| panic!("no TeX found"));
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let id = ok(new_project(
        &projects,
        "Thử nghiệm tiếng Việt",
        Engine::XeLatex,
    ))
    .id;
    let out = ok(compile_project(&projects, &tex, &id, Duration::from_secs(300)).await);
    assert_eq!(out.status, CompileStatus::Success, "{}", out.log);
    assert!(out.preview);
}

#[tokio::test]
async fn an_untrusted_project_is_checked_before_compiling() {
    let setup = Setup::new(
        json!({"pdflatex": [{"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF good"}}]}),
    );
    let mut meta = ok(setup.projects.meta(&setup.id));
    meta.untrusted = true;
    ok(setup.projects.save_meta(&meta));
    ok(setup.projects.write_text(
        &setup.id,
        "main.tex",
        "\\documentclass{article}\n\\begin{document}\n\\input{../../secret}\n\\end{document}\n",
    ));
    let result = compile_project(
        &setup.projects,
        &setup.tex,
        &setup.id,
        Duration::from_secs(30),
    )
    .await;
    match result {
        Err(ProjectCompileError::Refused(findings)) => {
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert_eq!(
                (findings[0].file.as_str(), findings[0].line),
                ("main.tex", 3)
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert!(setup.programs_run().is_empty());

    // The same file in a project of the user's own compiles.
    meta.untrusted = false;
    ok(setup.projects.save_meta(&meta));
    let out = ok(compile_project(
        &setup.projects,
        &setup.tex,
        &setup.id,
        Duration::from_secs(30),
    )
    .await);
    assert_eq!(out.status, CompileStatus::Success);
}
