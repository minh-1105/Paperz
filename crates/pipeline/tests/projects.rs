//! New LaTeX projects from the template (`paperz_pipeline::projects`).

use paperz_core::projects::{Engine, Projects};
use paperz_pipeline::projects::new_project;

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_xelatex_project_gets_fontspec_and_the_fonts() {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path());
    let meta = ok(new_project(&projects, "Luận văn", Engine::XeLatex));
    let main = ok(projects.read_text(&meta.id, "main.tex"));
    assert!(main.contains("\\usepackage{fontspec}"), "{main}");
    assert!(main.contains("\\title{Luận văn}"));
    assert!(main.contains("\\begin{document}") && main.ends_with("\\end{document}\n"));
    assert!(
        projects
            .dir(&meta.id)
            .join("fonts/NotoSerif-Regular.ttf")
            .is_file()
    );
}

#[test]
fn a_pdflatex_project_uses_latin_modern_and_no_fonts() {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path());
    let meta = ok(new_project(&projects, "Notes", Engine::PdfLatex));
    let main = ok(projects.read_text(&meta.id, "main.tex"));
    assert!(main.contains("\\usepackage{lmodern}") && !main.contains("fontspec"));
    assert!(!projects.dir(&meta.id).join("fonts").exists());
}

#[test]
fn the_title_is_escaped() {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path());
    let meta = ok(new_project(&projects, "R&D #1 50%", Engine::PdfLatex));
    let main = ok(projects.read_text(&meta.id, "main.tex"));
    assert!(main.contains("\\title{R\\&D \\#1 50\\%}"), "{main}");
}
