//! A LaTeX project made from a paper (`paperz_pipeline::projects::project_from_paper`).

use std::fs;
use std::time::Duration;

use paperz_core::export::ExportLanguage;
use paperz_core::library::{self, Library, MachineTranslation};
use paperz_core::projects::{Engine, Projects};
use paperz_core::schema::{Block, Document, SCHEMA_VERSION, Section, Source, SourceKind};
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_pipeline::projects::{FromPaperError, compile_project, project_from_paper};
use paperz_pipeline::tex::compile::CompileStatus;

const DOC_ID: &str = "sha256:paper";

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn document(figure: &str) -> Document {
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "Attention & Speed".into(),
        authors: vec!["Ann".into()],
        sections: vec![Section {
            id: "s1".into(),
            heading: "Introduction".into(),
            level: 1,
            blocks: vec![
                Block::Paragraph {
                    id: "s1.b1".into(),
                    text: "We study attention.".into(),
                    page: None,
                },
                Block::Paragraph {
                    id: "s1.b2".into(),
                    text: "It is fast.".into(),
                    page: None,
                },
                Block::Figure {
                    id: "s1.b3".into(),
                    caption: Some("A plot.".into()),
                    asset: Some(figure.into()),
                    page: None,
                    labels: Vec::new(),
                },
            ],
        }],
        placeholders: Default::default(),
        references: vec![],
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    library: Library,
    projects: Projects,
}

/// A library holding the paper, one translated paragraph and its figure `fig/plot.png`
/// (a real 1×1 PNG, so a real compile can include it).
async fn fixture(figure: &str) -> Fixture {
    let dir = ok(tempfile::tempdir());
    let library = ok(Library::open(dir.path().join("library")).await);
    ok(library.save_document(&document(figure)).await);
    let assets = ok(library.paths().assets_dir(DOC_ID));
    ok(fs::create_dir_all(assets.join("fig")));
    ok(fs::write(assets.join("fig/plot.png"), PNG));
    for (block, text) in [
        ("s1.h", "Giới thiệu"),
        ("s1.b1", "Chúng tôi nghiên cứu attention."),
    ] {
        let t = MachineTranslation {
            doc_id: DOC_ID,
            block_id: block,
            text,
            model: "mock::m",
            prompt_version: "1",
            mode: TranslationMode::Draft,
            status: TranslationStatus::Ok,
        };
        ok(library::save_machine_translation(library.store(), &t, false).await);
    }
    let projects = Projects::new(dir.path().join("projects"));
    Fixture {
        _dir: dir,
        library,
        projects,
    }
}

/// A 1×1 grey PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x3a, 0x7e, 0x9b,
    0x55, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0x0f, 0x00, 0x01,
    0x01, 0x01, 0x00, 0xb1, 0x38, 0xf6, 0x14, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

#[tokio::test]
async fn vietnamese_project_has_text_figures_and_fonts() {
    let f = fixture("fig/plot.png").await;
    let made = ok(project_from_paper(
        &f.library,
        &f.projects,
        DOC_ID,
        "Bản dịch",
        ExportLanguage::Translated,
    )
    .await);
    let meta = made.project;
    assert_eq!(meta.engine, Engine::XeLatex);
    assert_eq!(meta.source_doc.as_deref(), Some(DOC_ID));
    assert_eq!(meta.source_language, Some(ExportLanguage::Translated));
    assert_eq!(ok(f.projects.meta(&meta.id)), meta);
    assert_eq!(made.untranslated, 2, "s1.b2 and the caption");
    let tex = ok(f.projects.read_text(&meta.id, "main.tex"));
    assert!(tex.contains("\\section{Giới thiệu}"));
    assert!(tex.contains("Chúng tôi nghiên cứu attention."));
    assert!(tex.contains("\\title{Attention \\& Speed}"));
    assert!(tex.contains("{figures/plot.png}"));
    let dir = f.projects.dir(&meta.id);
    assert_eq!(ok(fs::read(dir.join("figures/plot.png"))), PNG);
    assert!(dir.join("fonts/NotoSerif-Regular.ttf").is_file());
}

#[tokio::test]
async fn english_project_uses_pdflatex_without_fonts() {
    let f = fixture("fig/plot.png").await;
    let made = ok(project_from_paper(
        &f.library,
        &f.projects,
        DOC_ID,
        "",
        ExportLanguage::Original,
    )
    .await);
    assert_eq!(made.project.engine, Engine::PdfLatex);
    assert_eq!(
        made.project.name, "Attention & Speed",
        "an empty name takes the title"
    );
    assert_eq!(made.untranslated, 0);
    let dir = f.projects.dir(&made.project.id);
    assert!(!dir.join("fonts").exists());
    let tex = ok(f.projects.read_text(&made.project.id, "main.tex"));
    assert!(tex.contains("\\section{Introduction}"));
    assert!(!tex.contains("Giới thiệu"));
}

#[tokio::test]
async fn a_missing_figure_is_a_note_not_a_failure() {
    let f = fixture("fig/gone.png").await;
    let made = ok(project_from_paper(
        &f.library,
        &f.projects,
        DOC_ID,
        "x",
        ExportLanguage::Translated,
    )
    .await);
    let tex = ok(f.projects.read_text(&made.project.id, "main.tex"));
    assert!(tex.contains("\\fbox{\\small gone.png}"));
    assert!(!f.projects.dir(&made.project.id).join("figures").exists());
}

#[tokio::test]
async fn an_unknown_paper_leaves_no_project() {
    let f = fixture("fig/plot.png").await;
    let err = project_from_paper(
        &f.library,
        &f.projects,
        "sha256:nope",
        "x",
        ExportLanguage::Translated,
    )
    .await;
    assert!(matches!(err, Err(FromPaperError::Library(_))));
    assert!(ok(f.projects.list()).is_empty());
}

/// A generated project compiles with the real TeX, in each language. Run with `-- --ignored`.
#[tokio::test]
#[ignore]
async fn generated_projects_compile() {
    let tex = paperz_pipeline::tex::discover::discover()
        .await
        .unwrap_or_else(|| panic!("no TeX found"));
    let f = fixture("fig/plot.png").await;
    for language in [
        ExportLanguage::Translated,
        ExportLanguage::Bilingual,
        ExportLanguage::Original,
    ] {
        let made = ok(project_from_paper(&f.library, &f.projects, DOC_ID, "p", language).await);
        let out = ok(compile_project(
            &f.projects,
            &tex,
            &made.project.id,
            Duration::from_secs(300),
        )
        .await);
        assert_eq!(
            out.status,
            CompileStatus::Success,
            "{language:?}: {}",
            out.log
        );
    }
}

/// The `synthetic-short` fixture (align, a table, code, a bibliography, accented names) made
/// into a project, Vietnamese markers and all, compiles with the real TeX in each engine.
#[tokio::test]
#[ignore]
async fn the_synthetic_paper_compiles() {
    use paperz_core::export::latex::{LatexNames, LatexOptions, latex};
    use paperz_core::latex::{DirSource, LatexMeta, parse_project};
    use paperz_pipeline::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};

    let tex = paperz_pipeline::tex::discover::discover()
        .await
        .unwrap_or_else(|| panic!("no TeX found"));
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/latex/synthetic-short"
    );
    let meta = LatexMeta {
        doc_id: "sha256:synthetic".into(),
        source_ref: "0000.00000".into(),
    };
    let doc = ok(parse_project(&DirSource::new(root), "main.tex", meta)).document;
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    for (engine, fonts, language) in [
        (
            Engine::XeLatex,
            FONTSPEC_PREAMBLE,
            ExportLanguage::Bilingual,
        ),
        (
            Engine::PdfLatex,
            "\\usepackage[T1]{fontenc}\n\\usepackage{lmodern}\n",
            ExportLanguage::Original,
        ),
    ] {
        let options = LatexOptions {
            language,
            font_preamble: fonts.to_owned(),
            names: (language != ExportLanguage::Original).then(LatexNames::vietnamese),
        };
        let out = latex(&doc, &Default::default(), &options, |_| false);
        let project = ok(projects.create("synthetic", engine));
        if engine == Engine::XeLatex {
            ok(install_fonts(&projects.dir(&project.id)));
        }
        ok(projects.write_text(&project.id, "main.tex", &out.main_tex));
        let result =
            ok(compile_project(&projects, &tex, &project.id, Duration::from_secs(300)).await);
        assert_eq!(
            result.status,
            CompileStatus::Success,
            "{engine:?}: {}",
            result.log
        );
    }
}
