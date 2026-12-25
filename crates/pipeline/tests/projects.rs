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

mod on_disk {
    use std::fs;
    use std::path::Path;

    use paperz_core::projects::{Engine, ProjectError, Projects};
    use paperz_pipeline::projects::{new_tex_file, open_tex_file};

    use super::ok;

    fn library(dir: &Path) -> Projects {
        Projects::new(dir.join("projects"))
    }

    #[test]
    fn a_root_file_is_its_own_main() {
        let dir = ok(tempfile::tempdir());
        let mine = dir.path().join("notes");
        ok(fs::create_dir_all(&mine));
        ok(fs::write(
            mine.join("main.tex"),
            "\\documentclass{article}\n",
        ));
        ok(fs::write(
            mine.join("draft.tex"),
            "% !TEX program = lualatex\n\\documentclass{article}\n",
        ));
        let projects = library(dir.path());
        let opened = ok(open_tex_file(&projects, &mine.join("draft.tex")));
        assert_eq!(opened.file, "draft.tex");
        assert_eq!(opened.project.main_file, "draft.tex");
        assert_eq!(opened.project.engine, Engine::LuaLatex);
    }

    #[test]
    fn a_chapter_compiles_with_the_folders_main_file() {
        let dir = ok(tempfile::tempdir());
        let mine = dir.path().join("thesis");
        ok(fs::create_dir_all(&mine));
        ok(fs::write(
            mine.join("thesis.tex"),
            "\\documentclass{book}\n\\usepackage{fontspec}\n\\input{intro}\n",
        ));
        ok(fs::write(
            mine.join("intro.tex"),
            "% \\documentclass{x}\n\\chapter{Intro}\n",
        ));
        let projects = library(dir.path());
        let opened = ok(open_tex_file(&projects, &mine.join("intro.tex")));
        assert_eq!(opened.file, "intro.tex");
        assert_eq!(opened.project.main_file, "thesis.tex");
        assert_eq!(opened.project.engine, Engine::XeLatex);
    }

    #[test]
    fn a_plain_file_uses_pdflatex() {
        let dir = ok(tempfile::tempdir());
        let file = dir.path().join("a.tex");
        ok(fs::write(
            &file,
            "\\documentclass{article}\n% \\usepackage{fontspec}\n",
        ));
        let projects = library(dir.path());
        let opened = ok(open_tex_file(&projects, &file));
        assert_eq!(opened.project.engine, Engine::PdfLatex);
    }

    #[test]
    fn a_new_file_starts_from_the_template_with_its_fonts() {
        let dir = ok(tempfile::tempdir());
        let mine = dir.path().join("mine");
        ok(fs::create_dir_all(mine.join("fonts")));
        ok(fs::write(
            mine.join("fonts/NotoSerif-Regular.ttf"),
            "my own",
        ));
        let projects = library(dir.path());
        let opened = ok(new_tex_file(
            &projects,
            &mine.join("Bài viết.tex"),
            Engine::XeLatex,
        ));
        assert_eq!(opened.file, "Bài viết.tex");
        assert_eq!(opened.project.main_file, "Bài viết.tex");
        let text = ok(fs::read_to_string(mine.join("Bài viết.tex")));
        assert!(
            text.contains("\\title{Bài viết}") && text.contains("fontspec"),
            "{text}"
        );
        assert!(mine.join("fonts/NotoSerif-Bold.ttf").is_file());
        assert_eq!(
            ok(fs::read_to_string(mine.join("fonts/NotoSerif-Regular.ttf"))),
            "my own",
            "a font of the user's is kept"
        );
        assert!(!mine.join(".paperz").exists());
    }

    #[test]
    fn a_new_file_never_replaces_one() {
        let dir = ok(tempfile::tempdir());
        let file = dir.path().join("a.tex");
        ok(fs::write(&file, "mine"));
        let projects = library(dir.path());
        assert!(matches!(
            new_tex_file(&projects, &file, Engine::PdfLatex),
            Err(ProjectError::Exists(_))
        ));
        assert_eq!(ok(fs::read_to_string(&file)), "mine");
        assert!(matches!(
            new_tex_file(&projects, &dir.path().join("a.txt"), Engine::PdfLatex),
            Err(ProjectError::InvalidPath(_))
        ));
    }
}
