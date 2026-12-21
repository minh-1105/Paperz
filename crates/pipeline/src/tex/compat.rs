//! Changes to a paper's own source files so that XeLaTeX of today compiles what pdfLaTeX of
//! the paper's time did. Only the project's copy is changed.

use std::borrow::Cow;
use std::path::Path;
use std::{fs, io};

/// How the ACL style files of 2018 and 2019 end a patch of a kernel command that has since
/// changed: with an error. The patch works around an old hyperref problem, and the paper is
/// fine without it.
const PATCH_ERROR: &str = "{\\errmessage{\\noexpand patch failed}}";

/// `\transparent` for the `transparent` package, which defines nothing under XeTeX. For the
/// preamble, after the paper's packages; does nothing without the package.
pub const TRANSPARENT: &str = "\\makeatletter\n\
\\@ifpackageloaded{transparent}{\\ifdefined\\transparent\\else\n\
\\RequirePackage{atbegshi}%\n\
\\AtBeginDocument{\\special{pdf:obj @pzgs << /pzgs1 << /ca 1 /CA 1 >> >>}}%\n\
\\AtBeginShipout{\\AtBeginShipoutUpperLeft{\\special{pdf:put @resources << /ExtGState @pzgs >>}}}%\n\
\\def\\pz@opacity{1}%\n\
\\def\\pz@setopacity{\\special{pdf:code /pzgs\\pz@opacity\\space gs}}%\n\
\\newcommand\\transparent[1]{\\edef\\pz@opacity{#1}%\n\
\\special{pdf:put @pzgs << /pzgs\\pz@opacity\\space << /ca \\pz@opacity\\space /CA \\pz@opacity\\space >> >>}%\n\
\\pz@setopacity\\aftergroup\\pz@setopacity}%\n\
\\newcommand\\texttransparent[2]{\\leavevmode\\begingroup\\transparent{#1}#2\\endgroup}%\n\
\\fi}{}\n\
\\makeatother\n";

/// The text of a source file for XeLaTeX.
pub fn for_xelatex(text: &str) -> Cow<'_, str> {
    let text = if text.contains(PATCH_ERROR) {
        Cow::Owned(text.replace(PATCH_ERROR, "{}"))
    } else {
        Cow::Borrowed(text)
    };
    match pixels(&text) {
        Some(changed) => Cow::Owned(changed),
        None => text,
    }
}

/// `text` with the lengths in `px` of `\includegraphics` options (`width=360px`) in `bp`:
/// XeTeX has no `px`, and pdfTeX's is 1 bp unless a paper sets it. `None` if there are none.
fn pixels(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut done = 0;
    let mut commands: Vec<(usize, &str)> = text
        .match_indices("\\includegraphics")
        .chain(text.match_indices("\\pzfigure"))
        .collect();
    commands.sort_unstable();
    for (at, command) in commands {
        // `\pzfigure{options}` stands for an `\includegraphics[options]`.
        let start = at + command.len();
        let rest = text[start..].trim_start_matches('*').trim_start();
        let close = match rest.chars().next() {
            Some('[') => ']',
            Some('{') if command == "\\pzfigure" => '}',
            _ => continue,
        };
        let from = text.len() - rest.len();
        let Some(len) = rest.find(close) else {
            continue;
        };
        let options = &text[from..from + len];
        let changed = options_in_bp(options);
        if changed != options {
            out.push_str(&text[done..from]);
            out.push_str(&changed);
            done = from + len;
        }
    }
    (done > 0).then(|| {
        out.push_str(&text[done..]);
        out
    })
}

/// Every `<number>px` as `<number>bp`.
fn options_in_bp(options: &str) -> String {
    let mut out = String::with_capacity(options.len());
    let mut rest = options;
    while let Some(at) = rest.find("px") {
        let (before, after) = (&rest[..at], &rest[at + 2..]);
        let number = before.trim_end().ends_with(|c: char| c.is_ascii_digit());
        let whole = !after.starts_with(|c: char| c.is_ascii_alphanumeric());
        out.push_str(before);
        out.push_str(if number && whole { "bp" } else { "px" });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Applies [`for_xelatex`] to every TeX file under `dir`. A file that is not UTF-8 stays as
/// it is.
pub fn adapt_dir(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            adapt_dir(&path)?;
        } else if kind.is_file() && is_tex(&path) {
            adapt_file(&path)?;
        }
    }
    Ok(())
}

fn is_tex(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        ["tex", "sty", "cls"]
            .iter()
            .any(|t| e.eq_ignore_ascii_case(t))
    })
}

/// Applies [`for_xelatex`] to one file.
pub fn adapt_file(path: &Path) -> io::Result<()> {
    if let Ok(text) = String::from_utf8(fs::read(path)?)
        && let Cow::Owned(changed) = for_xelatex(&text)
    {
        fs::write(path, changed)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::for_xelatex;

    #[test]
    fn pixels_of_graphics_become_big_points() {
        let text = "\\includegraphics[width=360px, height = 1.5 px]{px/3px.pdf} 40px\n\
                    \\pzfigure{width=20px}{a.pdf}{1}";
        assert_eq!(
            for_xelatex(text),
            "\\includegraphics[width=360bp, height = 1.5 bp]{px/3px.pdf} 40px\n\
             \\pzfigure{width=20bp}{a.pdf}{1}"
        );
    }

    #[test]
    fn graphics_after_a_figure_with_labels_are_changed_too() {
        let text = "\\pzfigure{width=20px}{a.pdf}{1}\\includegraphics[width=3px]{b}";
        assert_eq!(
            for_xelatex(text),
            "\\pzfigure{width=20bp}{a.pdf}{1}\\includegraphics[width=3bp]{b}"
        );
    }

    #[test]
    fn other_text_is_left_alone() {
        for text in [
            "\\includegraphics{a}[width=3px]",
            "\\includegraphics[width=0.5\\textwidth]{a}",
            "<img width=360px>",
            "\\includegraphics",
        ] {
            assert_eq!(for_xelatex(text), text);
        }
    }

    #[test]
    fn a_failed_patch_of_an_old_style_is_no_error() {
        let text = "\\patchcmd\\@combinedblfloats{\\box\\@outputbox}{\\unvbox\\@outputbox}{}\
                    {\\errmessage{\\noexpand patch failed}}";
        assert!(for_xelatex(text).ends_with("{}{}"));
    }
}
