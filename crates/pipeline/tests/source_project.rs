//! A project made from a paper's own source with translations written in place
//! (`paperz_pipeline::source_project`), compiled with `fake-tex`.

#[path = "support/place.rs"]
mod place;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use paperz_core::labels::LabelMode;
use paperz_core::latex::{DirSource, LatexMeta, parse_project};
use paperz_core::library::{self, Library, MachineTranslation};
use paperz_core::projects::{Engine, OriginalPdf, ProjectMeta, Projects};
use paperz_core::schema::{Document, SourceKind};
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_pipeline::original::{OriginalError, original_pdf};
use paperz_pipeline::pdf::{Sidecar, SidecarError};
use paperz_pipeline::source_project::{FromSourceError, project_from_source};
use paperz_pipeline::tex::compile::CompileStatus;
use paperz_pipeline::tex::{Distribution, TexInstall};
use serde_json::{Value, json};

use place::place;

const DOC_ID: &str = "sha256:source";

const MAIN: &str = "\\pdfoutput=1\n\\documentclass{article}\n\\begin{document}\n\
\\section{Introduction}\n\
First paragraph with $x$.\n\
\n\
Second paragraph.\n\
\n\
Third paragraph.\n\
\\end{document}\n";

/// MAIN with hyperref, which picks its driver by asking whether the engine makes PDF the
/// pdfTeX way (`\ifpdf`, from `\pdfoutput`).
const MAIN_HYPERREF: &str = "\\pdfoutput=1\n\\documentclass{article}\n\\usepackage{hyperref}\n\\begin{document}\n\
\\section{Introduction}\n\
First paragraph with $x$.\n\
\n\
Second paragraph.\n\
\\end{document}\n";

const CLEAN_LOG: &str = "This is fake TeX.\nOutput written on main.pdf (1 page).\n";
const ERROR_LOG: &str = "./main.tex:7: Undefined control sequence.\nl.7 \\foo\n";

async fn no_sidecar() -> Result<Sidecar, SidecarError> {
    Err(SidecarError::NotSetUp)
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    library: Library,
    projects: Projects,
    doc: Document,
}

/// A library holding a LaTeX paper whose source is `main`, with `translate` applied to the
/// source text of every unit.
async fn fixture(main: &str, translate: impl Fn(&str) -> String) -> Fixture {
    fixture_with(main, &[], translate).await
}

/// As `fixture`, with more files (path, text) beside the main one.
async fn fixture_with(
    main: &str,
    files: &[(&str, &str)],
    translate: impl Fn(&str) -> String,
) -> Fixture {
    let dir = ok(tempfile::tempdir());
    let root = dir.path().to_path_buf();
    let library = ok(Library::open(root.join("library")).await);
    let source = ok(library.paths().source_dir(DOC_ID));
    ok(fs::create_dir_all(&source));
    ok(fs::write(source.join("main.tex"), main));
    for (path, text) in files {
        ok(fs::write(source.join(path), text));
    }
    let meta = LatexMeta {
        doc_id: DOC_ID.into(),
        source_ref: "2401.00001".into(),
    };
    let doc = ok(parse_project(&DirSource::new(&source), "main.tex", meta)).document;
    ok(library.save_document(&doc).await);
    for section in &doc.sections {
        let units = section
            .translatable_heading()
            .map(|h| (section.heading_id(), h.to_owned()))
            .into_iter()
            .chain(section.blocks.iter().filter_map(|b| {
                b.translatable_text()
                    .map(|t| (b.id().to_owned(), t.to_owned()))
            }))
            .chain(
                section
                    .blocks
                    .iter()
                    .flat_map(|b| b.labels())
                    .map(|l| (l.id.clone(), l.text.clone())),
            );
        for (id, text) in units {
            let text = translate(&text);
            let t = MachineTranslation {
                doc_id: DOC_ID,
                block_id: &id,
                text: &text,
                model: "mock::m",
                prompt_version: "1",
                mode: TranslationMode::Draft,
                status: TranslationStatus::Ok,
            };
            ok(library::save_machine_translation(library.store(), &t, false).await);
        }
    }
    let projects = Projects::new(root.join("projects"));
    Fixture {
        _dir: dir,
        root,
        library,
        projects,
        doc,
    }
}

impl Fixture {
    /// A fake `xelatex` running `script`.
    fn tex(&self, script: Value) -> TexInstall {
        self.tex_of(json!({ "xelatex": [script] }))
    }

    /// Fake engines, each running its own script.
    fn tex_of(&self, scripts: Value) -> TexInstall {
        let bin = self.root.join("bin");
        ok(fs::create_dir_all(&bin));
        for name in scripts.as_object().into_iter().flat_map(|s| s.keys()) {
            let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
            ok(place(env!("CARGO_BIN_EXE_fake-tex"), bin.join(name)));
        }
        ok(fs::write(
            self.root.join("fake-tex.json"),
            scripts.to_string(),
        ));
        TexInstall {
            bin_dir: bin,
            distribution: Distribution::TexLive,
            version: "test".to_owned(),
            cache_dir: None,
        }
    }

    /// The project made from the paper's source.
    async fn make(&self, tex: Option<&TexInstall>) -> ProjectMeta {
        ok(project_from_source(
            &self.library,
            &self.projects,
            tex,
            DOC_ID,
            "",
            LabelMode::Place,
            Duration::from_secs(30),
            no_sidecar,
        )
        .await)
        .project
    }

    async fn original(&self, tex: Option<&TexInstall>, id: &str) -> Result<Vec<u8>, OriginalError> {
        original_pdf(
            &self.library,
            &self.projects,
            tex,
            id,
            Duration::from_secs(30),
        )
        .await
    }

    fn calls(&self) -> usize {
        fs::read_to_string(self.root.join("fake-tex.calls"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn block_id(&self, starts: &str) -> String {
        self.doc
            .sections
            .iter()
            .flat_map(|s| &s.blocks)
            .find(|b| b.translatable_text().is_some_and(|t| t.starts_with(starts)))
            .map(|b| b.id().to_owned())
            .unwrap_or_default()
    }
}

fn vietnamese(text: &str) -> String {
    text.replace("First paragraph with", "Đoạn đầu với")
        .replace("Second paragraph.", "Đoạn hai BAD.")
        .replace("Third paragraph.", "Đoạn ba.")
        .replace("Introduction", "Giới thiệu")
}

#[tokio::test]
async fn writes_translations_into_the_papers_own_source() {
    let f = fixture(MAIN, vietnamese).await;
    let made = ok(project_from_source(
        &f.library,
        &f.projects,
        None,
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await);
    let meta = &made.project;
    assert_eq!(meta.engine, Engine::XeLatex);
    assert!(meta.untrusted);
    assert_eq!(meta.source_doc.as_deref(), Some(DOC_ID));
    assert_eq!(made.translated, 4);
    assert_eq!(made.compile, None);
    let tex = ok(f.projects.read_text(&meta.id, "main.tex"));
    assert!(tex.contains("\\section{Giới thiệu}"), "{tex}");
    assert!(tex.contains("Đoạn đầu với $x$."), "{tex}");
    assert!(tex.contains("\\ifdefined\\pdfoutput"), "{tex}");
    assert!(tex.contains("\\setmainfont{NotoSerif}"), "{tex}");
    assert!(tex.contains("\\def\\figurename{Hình}"), "{tex}");
    assert!(tex.contains("\\def\\figureautorefname{Hình}"), "{tex}");
    assert!(tex.contains("\\def\\appendixautorefname{Phụ lục}"), "{tex}");
    assert!(
        tex.contains("\\patchcmd{\\abstract}{Abstract}{\\abstractname}"),
        "{tex}"
    );
    assert!(tex.contains("{\\global\\WF@floattrue}"), "{tex}");
    // The shim comes first, before the source's own `\pdfoutput=1`; the font after the class.
    assert!(tex.starts_with("% PaperZ: pdfTeX settings"), "{tex}");
    let pdfoutput = tex.find("\\pdfoutput=1").unwrap_or(0);
    let class = tex.find("\\documentclass").unwrap_or(0);
    let font = tex.find("\\setmainfont").unwrap_or(0);
    assert!(0 < pdfoutput && pdfoutput < class && class < font);
    assert!(
        f.projects
            .dir(&meta.id)
            .join("fonts/NotoSerif-Regular.ttf")
            .is_file()
    );
    // The paper's own copy is untouched.
    let source = ok(f.library.paths().source_dir(DOC_ID));
    assert_eq!(ok(fs::read_to_string(source.join("main.tex"))), MAIN);
}

/// Fails unless the main file is the paper's own, as pdfLaTeX gets it.
fn pdflatex_of_the_paper() -> Value {
    json!({
        "fail_if_contains": { "file": "main.tex", "text": "PaperZ", "log": ERROR_LOG },
        "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF original" }
    })
}

#[tokio::test]
async fn the_paper_itself_is_compiled_beside_the_translation() {
    let f = fixture(MAIN, vietnamese).await;
    let tex = f.tex_of(json!({
        "xelatex": [{ "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF translated" } }],
        "pdflatex": [pdflatex_of_the_paper()],
    }));
    let made = f.make(Some(&tex)).await;
    assert_eq!(made.original_pdf, Some(OriginalPdf::Compiled));
    assert_eq!(
        ok(f.projects.read_original(&made.id)),
        Some(b"%PDF original".to_vec())
    );
    assert_eq!(
        ok(f.projects.read_preview(&made.id)),
        Some(b"%PDF translated".to_vec())
    );
    // The project keeps its translated files, and nothing is left of the other build.
    let main = ok(f.projects.read_text(&made.id, "main.tex"));
    assert!(main.contains("Đoạn ba."), "{main}");
    assert!(!f.projects.dir(&made.id).join(".paperz/original").exists());
    // Kept: no TeX and no compile needed to read it again.
    let calls = f.calls();
    assert_eq!(ok(f.original(None, &made.id).await), b"%PDF original");
    assert_eq!(f.calls(), calls);
}

#[tokio::test]
async fn an_original_pdflatex_cannot_compile_is_left_to_xelatex() {
    let f = fixture(MAIN, vietnamese).await;
    // XeLaTeX gets the paper with the shim, but in English and without Vietnamese names.
    let tex = f.tex_of(json!({
        "pdflatex": [{ "write": { "main.log": ERROR_LOG }, "code": 1 }],
        "xelatex": [
            { "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF translated" } },
            {
                "fail_if_contains": { "file": "main.tex", "text": "Hình", "log": ERROR_LOG },
                "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF original" }
            }
        ],
    }));
    let made = f.make(Some(&tex)).await;
    assert_eq!(ok(f.original(None, &made.id).await), b"%PDF original");
}

#[tokio::test]
async fn an_original_missing_from_the_project_is_made_when_asked_for() {
    let f = fixture(MAIN, vietnamese).await;
    let made = f.make(None).await;
    assert!(matches!(
        f.original(None, &made.id).await,
        Err(OriginalError::NoTex)
    ));
    let tex = f.tex_of(json!({ "pdflatex": [pdflatex_of_the_paper()] }));
    assert_eq!(ok(f.original(Some(&tex), &made.id).await), b"%PDF original");

    let broken = f.make(None).await;
    let tex = f.tex(json!({ "write": { "main.log": ERROR_LOG }, "code": 1 }));
    // Only XeLaTeX here: the fake pdfLaTeX above is gone.
    let _ = fs::remove_file(tex.program("pdflatex"));
    assert!(matches!(
        f.original(Some(&tex), &broken.id).await,
        Err(OriginalError::DoesNotCompile)
    ));

    ok(fs::remove_dir_all(ok(f.library.paths().source_dir(DOC_ID))));
    assert!(matches!(
        f.original(Some(&tex), &broken.id).await,
        Err(OriginalError::PaperMissing)
    ));
}

#[tokio::test]
async fn a_project_over_pdf_pages_shows_the_papers_own_file() {
    let f = fixture(MAIN, vietnamese).await;
    let mut meta = ok(f.projects.create("Pages", Engine::XeLatex));
    assert!(matches!(
        f.original(None, &meta.id).await,
        Err(OriginalError::NotFromLayout)
    ));
    meta.source_doc = Some(DOC_ID.into());
    meta.original_pdf = Some(OriginalPdf::Paper);
    ok(f.projects.save_meta(&meta));
    assert!(matches!(
        f.original(None, &meta.id).await,
        Err(OriginalError::PaperMissing)
    ));
    let source = ok(f.library.paths().source_dir(DOC_ID));
    ok(fs::write(source.join("source.pdf"), "%PDF paper"));
    assert_eq!(ok(f.original(None, &meta.id).await), b"%PDF paper");
    // The paper is deleted: the project still has the copy its pages come from.
    ok(fs::write(
        f.projects.dir(&meta.id).join("original.pdf"),
        "%PDF copy",
    ));
    ok(f.library.remove_paper(DOC_ID).await);
    assert_eq!(ok(f.original(None, &meta.id).await), b"%PDF copy");
}

#[tokio::test]
async fn a_file_whose_units_are_all_reverted_is_the_papers_own_again() {
    let main = "\\documentclass{article}\n\\begin{document}\n\
        First paragraph with $x$.\n\n\\input{part}\n\\end{document}\n";
    let part = "Second paragraph.\n";
    let f = fixture_with(main, &[("part.tex", part)], vietnamese).await;
    let tex = f.tex(json!({
        "fail_if_contains": { "file": "part.tex", "text": "BAD", "log": ERROR_LOG },
        "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF good" }
    }));
    let made = ok(project_from_source(
        &f.library,
        &f.projects,
        Some(&tex),
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await);
    assert!(!made.original_fails);
    assert_eq!(made.compile, Some(CompileStatus::Success));
    assert_eq!(made.culprits, [f.block_id("Second")]);
    let id = &made.project.id;
    assert_eq!(ok(f.projects.read_text(id, "part.tex")), part);
    let main = ok(f.projects.read_text(id, "main.tex"));
    assert!(main.contains("Đoạn đầu"), "{main}");
}

#[tokio::test]
async fn a_unit_that_breaks_the_build_is_left_in_english() {
    let f = fixture(MAIN, vietnamese).await;
    let tex = f.tex(json!({
        "fail_if_contains": { "file": "main.tex", "text": "BAD", "log": ERROR_LOG },
        "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF good" }
    }));
    let made = ok(project_from_source(
        &f.library,
        &f.projects,
        Some(&tex),
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await);
    assert_eq!(made.culprits, [f.block_id("Second")]);
    assert_eq!(made.compile, Some(CompileStatus::Success));
    assert!(!made.original_fails);
    assert_eq!(made.translated, 3);
    let main = ok(f.projects.read_text(&made.project.id, "main.tex"));
    assert!(main.contains("Second paragraph."), "{main}");
    assert!(main.contains("Đoạn ba."), "{main}");
    assert_eq!(
        ok(f.projects.read_preview(&made.project.id)),
        Some(b"%PDF good".to_vec())
    );
    assert!(f.calls() <= 8, "{} compiles", f.calls());
}

const DRAWN: &str = "\\documentclass{article}\n\\usepackage{tikz}\n\\begin{document}\n\
\\section{Introduction}\n\
Some text.\n\
\\begin{figure}\\begin{tikzpicture}\n\
\\node (a) {Encoder}; \\node (b) {Decoder};\n\
\\end{tikzpicture}\\caption{Model.}\\end{figure}\n\
\\end{document}\n";

#[tokio::test]
async fn a_drawing_label_that_breaks_the_build_is_left_in_english() {
    let f = fixture(DRAWN, |t| {
        t.replace("Encoder", "Bộ mã hoá")
            .replace("Decoder", "Bộ giải mã BAD")
            .replace("Model.", "Mô hình.")
    })
    .await;
    let tex = f.tex(json!({
        "fail_if_contains": { "file": "main.tex", "text": "BAD", "log": ERROR_LOG },
        "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF good" }
    }));
    let made = ok(project_from_source(
        &f.library,
        &f.projects,
        Some(&tex),
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await);
    let figure = f.block_id("Model.");
    assert_eq!(made.culprits, [format!("{figure}.l2")]);
    assert_eq!(made.compile, Some(CompileStatus::Success));
    let main = ok(f.projects.read_text(&made.project.id, "main.tex"));
    assert!(main.contains("\\node (a) {Bộ mã hoá};"), "{main}");
    assert!(main.contains("\\node (b) {Decoder};"), "{main}");
    assert!(main.contains("\\caption{Mô hình.}"), "{main}");
}

#[tokio::test]
async fn a_source_that_fails_without_translations_is_left_translated() {
    // Every build fails, with or without translations.
    let f2 = fixture(MAIN, |t| t.replace("Introduction", "Giới thiệu")).await;
    let tex2 = f2.tex(json!({
        "fail_if_contains": { "file": "main.tex", "text": "\\begin{document}", "log": ERROR_LOG },
        "write": { "main.log": CLEAN_LOG, "main.pdf": "%PDF" }
    }));
    let made = ok(project_from_source(
        &f2.library,
        &f2.projects,
        Some(&tex2),
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await);
    assert!(made.original_fails);
    assert_eq!(made.compile, Some(CompileStatus::Failed));
    assert!(made.culprits.is_empty());
    let main = ok(f2.projects.read_text(&made.project.id, "main.tex"));
    assert!(main.contains("\\section{Giới thiệu}"), "{main}");
}

#[tokio::test]
async fn a_source_with_lua_is_refused_and_no_project_is_made() {
    let f = fixture(
        &MAIN.replace("Third paragraph.", "\\directlua{os.exit()}"),
        vietnamese,
    )
    .await;
    let result = project_from_source(
        &f.library,
        &f.projects,
        None,
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await;
    assert!(matches!(result, Err(FromSourceError::Refused(ref found)) if found.len() == 1));
    assert!(ok(f.projects.list()).is_empty());
}

#[tokio::test]
async fn a_pdf_paper_has_no_source_to_translate() {
    let f = fixture(MAIN, vietnamese).await;
    let mut doc = f.doc.clone();
    doc.source.kind = SourceKind::PdfBasic;
    ok(f.library.save_document(&doc).await);
    let result = project_from_source(
        &f.library,
        &f.projects,
        None,
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(30),
        no_sidecar,
    )
    .await;
    assert!(matches!(result, Err(FromSourceError::NotLatex)));
}

#[tokio::test]
#[ignore = "needs TeX (XeLaTeX) with TikZ, pgfplots and forest installed on this machine"]
async fn real_tex_compiles_translated_drawings() {
    use paperz_pipeline::tex::discover::discover;

    let tex = discover().await.unwrap_or_else(|| panic!("no TeX found"));
    let main = ok(fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/latex/synthetic-drawings/main.tex"
    )));
    // Vietnamese stand-ins, with commas and specials that must not break the options.
    let f = fixture(&main, |t| format!("Bản dịch, {t} (100%)")).await;
    let made = ok(project_from_source(
        &f.library,
        &f.projects,
        Some(&tex),
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(600),
        no_sidecar,
    )
    .await);
    let written = ok(f.projects.read_text(&made.project.id, "main.tex"));
    assert_eq!(made.compile, Some(CompileStatus::Success), "{written}");
    assert!(made.culprits.is_empty(), "{:?}\n{written}", made.culprits);
    for expected in [
        "{Bản dịch, Encoder (100\\%)}",
        "xlabel={Bản dịch, Epoch (100\\%)}",
        "{Bản dịch, Light source (100\\%)}",
        "[{Bản dịch, Sentence (100\\%)}",
    ] {
        assert!(written.contains(expected), "{expected:?} in\n{written}");
    }
    assert!(ok(f.projects.read_preview(&made.project.id)).is_some());
    let original = ok(f.projects.read_original(&made.project.id)).unwrap_or_default();
    assert!(original.starts_with(b"%PDF"), "no original");
}

/// arXiv asks for `\pdfoutput=1` on a source's first line, which XeLaTeX does not know.
#[tokio::test]
#[ignore = "needs TeX (XeLaTeX) installed on this machine"]
async fn real_tex_compiles_a_source_with_pdfoutput_on_its_first_line() {
    real_tex_compiles_with_pdfoutput(MAIN).await;
}

#[tokio::test]
#[ignore = "needs TeX (XeLaTeX) installed on this machine"]
async fn real_tex_compiles_hyperref_after_pdfoutput() {
    real_tex_compiles_with_pdfoutput(MAIN_HYPERREF).await;
}

async fn real_tex_compiles_with_pdfoutput(main: &str) {
    use paperz_pipeline::tex::discover::discover;

    let tex = discover().await.unwrap_or_else(|| panic!("no TeX found"));
    assert!(main.starts_with("\\pdfoutput=1\n"));
    let f = fixture(main, |t| format!("Bản dịch: {t}")).await;
    let made = ok(project_from_source(
        &f.library,
        &f.projects,
        Some(&tex),
        DOC_ID,
        "",
        LabelMode::Place,
        Duration::from_secs(600),
        no_sidecar,
    )
    .await);
    let written = ok(f.projects.read_text(&made.project.id, "main.tex"));
    assert_eq!(made.compile, Some(CompileStatus::Success), "{written}");
    assert!(made.culprits.is_empty(), "{:?}\n{written}", made.culprits);
    assert!(ok(f.projects.read_preview(&made.project.id)).is_some());
}

#[tokio::test]
#[ignore = "needs uv (the Python sidecar) and TeX (XeLaTeX) on this machine"]
async fn real_tex_sets_the_words_of_an_included_pdf_figure() {
    real_figure("figure.pdf", "plot.pdf", 5, LabelMode::Place).await;
}

/// Set `PAPERZ_PDF_PARSER` to a parser with the `full` extra (OCR), e.g.
/// `sidecars/pdf-parser/.venv/Scripts/pdf-parser.exe` after `uv sync --extra full`.
#[tokio::test]
#[ignore = "needs a parser with OCR (PAPERZ_PDF_PARSER) and TeX (XeLaTeX) on this machine"]
async fn real_tex_sets_the_words_of_an_included_picture() {
    real_figure("figure.png", "plot.png", 1, LabelMode::Place).await;
}

#[tokio::test]
#[ignore = "needs uv (the Python sidecar) and TeX (XeLaTeX) on this machine"]
async fn real_tex_sets_a_key_after_the_caption() {
    real_figure("figure.pdf", "plot.pdf", 5, LabelMode::KeyOnly).await;
}

/// Imports a paper showing `fixture` (of `synthetic-figure`) as `figs/<name>`, translates
/// its labels (at least `least` of them) and checks the compiled project.
async fn real_figure(fixture: &str, name: &str, least: usize, mode: LabelMode) {
    use paperz_pipeline::figure_files::finish_import;
    use paperz_pipeline::tex::discover::discover;

    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let start = || {
        let command = match std::env::var_os("PAPERZ_PDF_PARSER") {
            Some(program) => tokio::process::Command::new(program),
            None => {
                let mut command = tokio::process::Command::new("uv");
                command
                    .args(["run", "--project"])
                    .arg(root.join("sidecars/pdf-parser"))
                    .arg("pdf-parser");
                command
            }
        };
        Sidecar::spawn(command)
    };
    let tex = discover().await.unwrap_or_else(|| panic!("no TeX found"));
    let dir = ok(tempfile::tempdir());
    let library = ok(Library::open(dir.path().join("library")).await);
    let source = ok(library.paths().source_dir(DOC_ID));
    ok(fs::create_dir_all(source.join("figs")));
    ok(fs::copy(
        root.join("tests/fixtures/pdf/synthetic-figure")
            .join(fixture),
        source.join("figs").join(name),
    ));
    ok(fs::write(
        source.join("main.tex"),
        format!(
            "\\documentclass{{article}}\n\\usepackage{{graphicx,hyperref}}\n\\begin{{document}}\n\
\\section{{Results}}\nThe loss falls.\n\n\\begin{{figure}}[h]\n\\centering\n\
\\includegraphics[width=0.8\\linewidth]{{figs/{name}}}\n\\caption{{Training loss.}}\n\
\\end{{figure}}\n\\end{{document}}\n"
        ),
    ));
    let meta = LatexMeta {
        doc_id: DOC_ID.into(),
        source_ref: "2401.00001".into(),
    };
    let doc = ok(parse_project(&DirSource::new(&source), "main.tex", meta)).document;
    let doc = finish_import(&library, start, &source, doc).await;
    ok(library.save_document(&doc).await);
    let words = [
        ("Training loss", "Hàm mất mát khi huấn luyện"),
        ("Our method", "Phương pháp của chúng tôi"),
        ("Baseline", "Mô hình cơ sở"),
        ("Epoch", "Số vòng"),
        ("Loss value", "Giá trị mất mát"),
    ];
    let units = doc.sections.iter().flat_map(|s| &s.blocks);
    let caption = units
        .filter(|b| b.translatable_text() == Some("Training loss."))
        .map(|b| (b.id(), "Hàm mất mát khi huấn luyện."));
    let labels: Vec<_> = doc
        .sections
        .iter()
        .flat_map(|s| &s.blocks)
        .flat_map(|b| b.labels())
        .collect();
    assert!(labels.len() >= least, "{labels:?}");
    let labels = labels.iter().filter_map(|label| {
        let (_, text) = words.iter().find(|(en, _)| *en == label.text)?;
        Some((label.id.as_str(), *text))
    });
    for (id, text) in caption.chain(labels) {
        let t = MachineTranslation {
            doc_id: DOC_ID,
            block_id: id,
            text,
            model: "mock::m",
            prompt_version: "1",
            mode: TranslationMode::Draft,
            status: TranslationStatus::Ok,
        };
        ok(library::save_machine_translation(library.store(), &t, false).await);
    }
    let projects = Projects::new(dir.path().join("projects"));
    let made = ok(project_from_source(
        &library,
        &projects,
        Some(&tex),
        DOC_ID,
        "",
        mode,
        Duration::from_secs(600),
        start,
    )
    .await);
    let written = ok(projects.read_text(&made.project.id, "main.tex"));
    assert_eq!(made.compile, Some(CompileStatus::Success), "{written}");
    let placed = written.contains("\\pzfigure{width=0.8\\linewidth}");
    assert_eq!(placed, mode == LabelMode::Place, "{written}");
    if placed {
        assert!(written.contains("{Số vòng}"), "{written}");
    } else {
        assert!(
            written.contains("huấn luyện. Chữ trong hình: "),
            "{written}"
        );
        assert!(written.contains("Epoch: Số vòng"), "{written}");
    }
    let preview = ok(projects.read_preview(&made.project.id));
    assert!(preview.is_some());
    // For a look by eye: `PAPERZ_TEST_OUT=<dir>` keeps the source and the PDF.
    if let (Ok(out), Some(pdf)) = (std::env::var("PAPERZ_TEST_OUT"), preview) {
        let out = PathBuf::from(out);
        ok(fs::create_dir_all(&out));
        ok(fs::write(out.join("main.tex"), &written));
        ok(fs::write(out.join("preview.pdf"), pdf));
    }
}
