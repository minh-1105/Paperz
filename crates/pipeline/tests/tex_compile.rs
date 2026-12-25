//! The compile runner (`paperz_pipeline::tex::compile`), driven against `fake-tex`
//! (tests/support/fake_tex.rs), plus one ignored test with the real XeLaTeX.

#[path = "support/place.rs"]
mod place;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use paperz_pipeline::tex::compile::{
    BUILD_DIR, CompileError, CompileOutcome, CompileRequest, CompileStatus, compile,
};
use paperz_pipeline::tex::log::Severity;
use paperz_pipeline::tex::{Distribution, Engine, TexInstall};
use serde_json::{Value, json};

use place::place;

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

const CLEAN_LOG: &str = "This is fake TeX.\nOutput written on main.pdf (1 page).\n";
const RERUN_LOG: &str =
    "LaTeX Warning: Label(s) may have changed. Rerun to get cross-references right.\n";

struct Setup {
    _root: tempfile::TempDir,
    root: PathBuf,
    project: PathBuf,
    tex: TexInstall,
}

impl Setup {
    /// A temp folder with `bin/` (fake programs), `fake-tex.json` and a project folder
    /// named `project_name` holding `main.tex`.
    fn new(programs: &[&str], script: Value, project_name: &str) -> Self {
        let dir = ok(tempfile::tempdir());
        let root = dir.path().to_path_buf();
        let bin = root.join("bin");
        ok(fs::create_dir_all(&bin));
        for program in programs {
            let mut name = (*program).to_owned();
            if cfg!(windows) {
                name.push_str(".exe");
            }
            ok(place(env!("CARGO_BIN_EXE_fake-tex"), bin.join(name)));
        }
        ok(fs::write(root.join("fake-tex.json"), script.to_string()));
        let project = root.join(project_name);
        ok(fs::create_dir_all(&project));
        ok(fs::write(
            project.join("main.tex"),
            "\\documentclass{article}\n",
        ));
        let tex = TexInstall {
            bin_dir: bin,
            distribution: Distribution::TexLive,
            version: "test".to_owned(),
            cache_dir: None,
        };
        Setup {
            _root: dir,
            root,
            project,
            tex,
        }
    }

    fn request(&self, timeout: Duration) -> CompileRequest {
        CompileRequest {
            project_dir: self.project.clone(),
            build_dir: None,
            main_file: PathBuf::from("main.tex"),
            engine: Engine::PdfLatex,
            timeout,
            single_pass: false,
        }
    }

    async fn compile(&self) -> CompileOutcome {
        ok(compile(&self.tex, &self.request(Duration::from_secs(30))).await)
    }

    fn calls(&self) -> Vec<Value> {
        fs::read_to_string(self.root.join("fake-tex.calls"))
            .unwrap_or_default()
            .lines()
            .map(|l| ok(serde_json::from_str(l)))
            .collect()
    }
}

fn ran(outcome: &CompileOutcome) -> Vec<&str> {
    outcome.ran.iter().map(String::as_str).collect()
}

#[tokio::test]
async fn single_pass_success() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF", "main.synctex.gz": "x"}}]}),
        "paper",
    );
    let out = s.compile().await;
    assert!(matches!(out.status, CompileStatus::Success));
    assert_eq!(out.engine_passes, 1);
    assert_eq!(ran(&out), ["pdflatex"]);
    let build = s.project.join(BUILD_DIR);
    assert_eq!(out.pdf, Some(build.join("main.pdf")));
    assert_eq!(out.synctex, Some(build.join("main.synctex.gz")));
    assert!(out.messages.is_empty());
    assert_eq!(out.log, CLEAN_LOG);
}

#[tokio::test]
async fn bibtex_then_two_passes() {
    let s = Setup::new(
        &["pdflatex", "bibtex"],
        json!({
            "pdflatex": [
                {"write": {"main.log": CLEAN_LOG, "main.aux": "\\bibdata{refs}\n", "main.pdf": "%PDF"}},
                {"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF"}}
            ],
            "bibtex": [{"write": {"main.bbl": "\\begin{thebibliography}{1}\\end{thebibliography}"}}]
        }),
        "paper",
    );
    let out = s.compile().await;
    assert!(matches!(out.status, CompileStatus::Success));
    assert_eq!(ran(&out), ["pdflatex", "bibtex", "pdflatex"]);
    assert_eq!(out.engine_passes, 2);

    let calls = s.calls();
    let bibtex = calls
        .iter()
        .find(|c| c["program"] == "bibtex")
        .unwrap_or_else(|| panic!("bibtex not called"));
    let build = s.project.join(BUILD_DIR);
    assert_eq!(
        Path::new(bibtex["cwd"].as_str().unwrap_or_default()),
        build.as_path()
    );
    let args = bibtex["args"].as_array().cloned().unwrap_or_default();
    assert_eq!(args.last().and_then(Value::as_str), Some("main"));
    let bibinputs = bibtex["bibinputs"].as_str().unwrap_or_default();
    assert!(
        bibinputs.starts_with(&*s.project.to_string_lossy()),
        "BIBINPUTS = {bibinputs}"
    );
}

#[tokio::test]
async fn biber_when_bcf_exists() {
    let s = Setup::new(
        &["pdflatex", "biber"],
        json!({
            "pdflatex": [
                {"write": {"main.log": CLEAN_LOG, "main.bcf": "<bcf/>", "main.pdf": "%PDF"}},
                {"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF"}}
            ]
        }),
        "paper",
    );
    let out = s.compile().await;
    assert_eq!(ran(&out), ["pdflatex", "biber", "pdflatex"]);
    let calls = s.calls();
    let biber = calls
        .iter()
        .find(|c| c["program"] == "biber")
        .unwrap_or_else(|| panic!("biber not called"));
    let args: Vec<&str> = biber["args"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let pos = args
        .iter()
        .position(|a| *a == "--input-directory")
        .unwrap_or_else(|| panic!("no --input-directory in {args:?}"));
    assert_eq!(Path::new(args[pos + 1]), s.project.as_path());
    assert_eq!(args.last(), Some(&"main"));
}

#[tokio::test]
async fn rerun_until_stable() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [
            {"write": {"main.log": RERUN_LOG, "main.pdf": "%PDF"}},
            {"write": {"main.log": RERUN_LOG, "main.pdf": "%PDF"}},
            {"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF"}}
        ]}),
        "paper",
    );
    let out = s.compile().await;
    assert!(matches!(out.status, CompileStatus::Success));
    assert_eq!(out.engine_passes, 3);
}

#[tokio::test]
async fn stops_at_four_passes() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"write": {"main.log": RERUN_LOG, "main.pdf": "%PDF"}}]}),
        "paper",
    );
    let out = s.compile().await;
    assert_eq!(out.engine_passes, 4);
    assert_eq!(s.calls().len(), 4);
}

#[tokio::test]
async fn error_stops_and_fails() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"write": {"main.log": "./main.tex:12: Undefined control sequence.\nl.12 \\foo\n"}, "code": 1}]}),
        "paper",
    );
    let out = s.compile().await;
    assert!(matches!(out.status, CompileStatus::Failed));
    assert_eq!(out.engine_passes, 1);
    assert_eq!(out.messages.len(), 1);
    assert_eq!(out.messages[0].severity, Severity::Error);
    assert_eq!(out.messages[0].line, Some(12));
    assert_eq!(out.pdf, None);
}

fn process_running(pid: u32) -> bool {
    if cfg!(windows) {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    } else {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[tokio::test]
async fn timeout_kills_tree() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"spawn_child": true, "sleep_ms": 30000}]}),
        "paper",
    );
    let started = Instant::now();
    // Long enough for the fake TeX to start its child on a busy machine.
    let out = ok(compile(&s.tex, &s.request(Duration::from_secs(4))).await);
    assert!(matches!(out.status, CompileStatus::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(15));

    let pid: u32 = ok(ok(fs::read_to_string(s.root.join("fake-child.pid")))
        .trim()
        .parse());
    let mut gone = false;
    for _ in 0..20 {
        if !process_running(pid) {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(gone, "child {pid} still running");
}

#[tokio::test]
async fn mirrors_subfolders() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"require_dirs": ["sections", "sections/deep"], "write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF"}}]}),
        "paper",
    );
    ok(fs::create_dir_all(s.project.join("sections").join("deep")));
    ok(fs::write(s.project.join("sections").join("a.tex"), "A"));
    let out = s.compile().await;
    assert!(matches!(out.status, CompileStatus::Success));
    assert!(s.project.join(BUILD_DIR).join("sections").is_dir());
    assert!(!s.project.join(BUILD_DIR).join(".paperz").exists());
}

#[tokio::test]
async fn path_with_spaces_and_vietnamese() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"write": {"main.log": CLEAN_LOG, "main.pdf": "%PDF"}}]}),
        "Luận văn của Tú",
    );
    let out = s.compile().await;
    assert!(matches!(out.status, CompileStatus::Success));
    let calls = s.calls();
    let args: Vec<&str> = calls[0]["args"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let build = s.project.join(BUILD_DIR);
    let expected = format!("-output-directory={}", build.display());
    assert!(args.contains(&expected.as_str()), "{args:?}");
    assert_eq!(args.last(), Some(&"main.tex"));
}

#[tokio::test]
async fn missing_main_file() {
    let s = Setup::new(&["pdflatex"], json!({}), "paper");
    let mut req = s.request(Duration::from_secs(5));
    req.main_file = PathBuf::from("nosuch.tex");
    assert!(matches!(
        compile(&s.tex, &req).await,
        Err(CompileError::MainMissing(_))
    ));
    req.main_file = PathBuf::from("../outside.tex");
    ok(fs::write(s.root.join("outside.tex"), "x"));
    assert!(matches!(
        compile(&s.tex, &req).await,
        Err(CompileError::MainMissing(_))
    ));
}

#[tokio::test]
async fn missing_bibtex() {
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"write": {"main.log": CLEAN_LOG, "main.aux": "\\bibdata{refs}\n", "main.pdf": "%PDF"}}]}),
        "paper",
    );
    let result = compile(&s.tex, &s.request(Duration::from_secs(30))).await;
    assert!(
        matches!(&result, Err(CompileError::ToolMissing(t)) if t == "bibtex"),
        "{result:?}"
    );
}

#[tokio::test]
async fn missing_engine() {
    let s = Setup::new(&["bibtex"], json!({}), "paper");
    let result = compile(&s.tex, &s.request(Duration::from_secs(5))).await;
    assert!(
        matches!(&result, Err(CompileError::ToolMissing(t)) if t == "pdflatex"),
        "{result:?}"
    );
}

#[tokio::test]
#[ignore = "needs TeX (XeLaTeX and BibTeX) installed on this machine"]
async fn real_xelatex_vietnamese() {
    use paperz_pipeline::tex::discover::discover;
    use paperz_pipeline::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};

    let tex = discover().await.unwrap_or_else(|| panic!("no TeX found"));
    let dir = ok(tempfile::tempdir());
    let project = dir.path().join("Luận văn");
    ok(fs::create_dir_all(&project));
    ok(install_fonts(&project));
    let main = format!(
        "\\documentclass{{article}}\n{FONTSPEC_PREAMBLE}\\begin{{document}}\n\
         Tiếng Việt có dấu: ắ ằ ẳ ẵ ặ đ ơ ư \\cite{{knuth84}}.\n\
         \\bibliographystyle{{plain}}\n\\bibliography{{refs}}\n\\end{{document}}\n"
    );
    ok(fs::write(project.join("main.tex"), main));
    ok(fs::write(
        project.join("refs.bib"),
        "@book{knuth84, author={Donald E. Knuth}, title={The {\\TeX}book}, publisher={Addison-Wesley}, year={1984}}\n",
    ));
    let req = CompileRequest {
        project_dir: project.clone(),
        build_dir: None,
        main_file: PathBuf::from("main.tex"),
        engine: Engine::XeLatex,
        timeout: Duration::from_secs(300),
        single_pass: false,
    };
    let out = ok(compile(&tex, &req).await);
    eprintln!(
        "{:?} passes={} ran={:?} {} ms",
        out.status, out.engine_passes, out.ran, out.millis
    );
    for m in &out.messages {
        eprintln!("{m:?}");
    }
    assert!(matches!(out.status, CompileStatus::Success), "{}", out.log);
    let pdf = out.pdf.unwrap_or_else(|| panic!("no pdf"));
    assert!(ok(fs::metadata(&pdf)).len() > 1024);
    assert!(out.ran.iter().any(|r| r == "bibtex"));
    assert!(!out.messages.iter().any(|m| m.severity == Severity::Error));
}

#[tokio::test]
async fn stale_outputs_of_an_earlier_compile_are_ignored() {
    // The engine writes a PDF but no log; biblatex is no longer used, so no `.bcf`.
    let s = Setup::new(
        &["pdflatex"],
        json!({"pdflatex": [{"write": {"main.pdf": "%PDF"}}]}),
        "paper",
    );
    let build = s.project.join(BUILD_DIR);
    ok(fs::create_dir_all(&build));
    ok(fs::write(build.join("main.bcf"), "<bcf/>"));
    ok(fs::write(
        build.join("main.log"),
        "./main.tex:3: Undefined control sequence.\n",
    ));

    let out = s.compile().await;
    assert_eq!(ran(&out), ["pdflatex"]);
    assert!(out.messages.is_empty(), "{:?}", out.messages);
    assert!(matches!(out.status, CompileStatus::Success));
}

/// The Tectonic the app ships, given as `PAPERZ_TECTONIC`: a Vietnamese document with a
/// BibTeX citation, in one run. The first run fetches TeX files and takes minutes.
#[tokio::test]
#[ignore = "needs PAPERZ_TECTONIC=<tectonic program>; fetches TeX files on its first run"]
async fn real_tectonic_vietnamese() {
    use paperz_pipeline::tex::discover::tectonic;
    use paperz_pipeline::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};

    let program = std::env::var_os("PAPERZ_TECTONIC")
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set PAPERZ_TECTONIC"));
    let dir = ok(tempfile::tempdir());
    let cache = std::env::var_os("TECTONIC_CACHE_DIR")
        .map_or_else(|| dir.path().join("cache"), PathBuf::from);
    let tex = tectonic(&program, &cache)
        .await
        .unwrap_or_else(|| panic!("{} is not Tectonic", program.display()));
    let project = dir.path().join("Luận văn");
    ok(fs::create_dir_all(&project));
    ok(install_fonts(&project));
    let main = format!(
        "\\documentclass{{article}}\n{FONTSPEC_PREAMBLE}\\begin{{document}}\n\
         Tiếng Việt có dấu: ắ ằ ẳ ẵ ặ đ ơ ư \\cite{{knuth84}}.\n\
         \\bibliographystyle{{plain}}\n\\bibliography{{refs}}\n\\end{{document}}\n"
    );
    ok(fs::write(project.join("main.tex"), main));
    ok(fs::write(
        project.join("refs.bib"),
        "@book{knuth84, author={Donald E. Knuth}, title={The {\\TeX}book}, publisher={Addison-Wesley}, year={1984}}\n",
    ));
    let req = CompileRequest {
        project_dir: project.clone(),
        build_dir: None,
        main_file: PathBuf::from("main.tex"),
        engine: Engine::XeLatex,
        timeout: Duration::from_secs(60),
        single_pass: false,
    };
    let out = ok(compile(&tex, &req).await);
    eprintln!("{:?} ran={:?} {} ms", out.status, out.ran, out.millis);
    assert!(matches!(out.status, CompileStatus::Success), "{}", out.log);
    assert_eq!(out.ran, ["tectonic"]);
    assert!(out.synctex.is_some());
    assert!(ok(fs::metadata(out.pdf.unwrap_or_default())).len() > 1024);
    // The citation was resolved: BibTeX ran inside Tectonic.
    let bbl = ok(fs::read_to_string(project.join(".paperz/build/main.bbl")));
    assert!(bbl.contains("knuth84"), "{bbl}");

    // A broken source fails with its error read from the log.
    ok(fs::write(
        project.join("main.tex"),
        "\\documentclass{article}\\begin{document}\\undefinedthing\\end{document}\n",
    ));
    let out = ok(compile(
        &tex,
        &CompileRequest {
            single_pass: true,
            ..req
        },
    )
    .await);
    assert!(matches!(out.status, CompileStatus::Failed), "{}", out.log);
    assert!(
        out.messages
            .iter()
            .any(|m| m.severity == Severity::Error && m.line == Some(1)),
        "{:?}",
        out.messages
    );
}
