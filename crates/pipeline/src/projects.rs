//! New LaTeX projects: the folder from `paperz_core::projects`, a `main.tex` to start from
//! and, for engines that read TTF files, the bundled Vietnamese fonts.

use paperz_core::projects::{Engine, ProjectError, ProjectMeta, Projects};

use crate::tex::fonts::{FONTSPEC_PREAMBLE, install_fonts};

/// Creates an empty project named `name` compiled with `engine`.
pub fn new_project(
    projects: &Projects,
    name: &str,
    engine: Engine,
) -> Result<ProjectMeta, ProjectError> {
    let meta = projects.create(name, engine)?;
    let dir = projects.dir(&meta.id);
    if uses_fontspec(engine) {
        install_fonts(&dir)?;
    }
    projects.write_text(&meta.id, &meta.main_file, &template(&meta.name, engine))?;
    Ok(meta)
}

/// XeLaTeX and LuaLaTeX load the bundled TTF fonts; pdfLaTeX cannot.
fn uses_fontspec(engine: Engine) -> bool {
    matches!(engine, Engine::XeLatex | Engine::LuaLatex)
}

fn template(name: &str, engine: Engine) -> String {
    let fonts = if uses_fontspec(engine) {
        FONTSPEC_PREAMBLE.to_owned()
    } else {
        "\\usepackage[T1]{fontenc}\n\\usepackage{lmodern}\n".to_owned()
    };
    format!(
        "\\documentclass[11pt]{{article}}\n\
         {fonts}\
         \\usepackage{{amsmath}}\n\
         \\usepackage{{amssymb}}\n\
         \\usepackage{{graphicx}}\n\
         \\usepackage{{hyperref}}\n\
         \n\
         \\title{{{title}}}\n\
         \\author{{}}\n\
         \\date{{}}\n\
         \n\
         \\begin{{document}}\n\
         \\maketitle\n\
         \n\
         \\section{{}}\n\
         \n\
         \\end{{document}}\n",
        title = escape(name),
    )
}

/// `text` with LaTeX's special characters written so they print as themselves.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '#' | '$' | '%' | '&' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\textasciicircum{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            _ => out.push(c),
        }
    }
    out
}
