//! Included PDF (or, with OCR, PNG and JPEG) figures with their words translated: `\includegraphics[…]{plot.pdf}` becomes
//! a `picture` of a copy of the file without the translated words ([`stripped_path`], made
//! by the PDF parser from [`FigureStrip`]), the same size as the original, with each
//! translation set where its original was ([`crate::export::overlay::label_tex`]). The
//! picture counts in the figure file's points scaled to the size it is shown at, so a
//! label's font scales with the figure.
//!
//! Only plain scaling is supported: a figure turned, trimmed, clipped to a viewport, taken
//! from another page, or stretched (width and height without `keepaspectratio`) keeps its
//! original words.

use crate::export::overlay::{LabelPlace, cover_tex, label_tex};
use crate::layout::{FigureFile, Region};

/// The project folder of the stripped copies.
pub const FIGURE_DIR: &str = "pz-figures";

/// Defines `\pzfigure` and `\pzflabel` (as `\pzlabel` of the PDF overlay, in the picture's
/// `\unitlength`). Inserted before `\begin{document}` when a figure is rewritten.
pub(super) const FIGURE_PREAMBLE: &str = "% PaperZ: words of included figures, set over a copy without them.\n\
\\RequirePackage{graphicx}\n\
\\RequirePackage{xcolor}\n\
\\newsavebox\\pzfbox\n\
\\newsavebox\\pzflbox\n\
\\newdimen\\pzfsize\n\
\\newif\\ifpzfshrink\n\
% \\pzflabel{width}{font size}{smallest size}{text}, lengths in \\unitlength.\n\
\\newcommand\\pzflabel[4]{%\n\
  \\pzfsize=#2\\unitlength\\relax\n\
  \\loop\n\
    \\sbox\\pzflbox{\\fontsize{\\the\\pzfsize}{\\the\\dimexpr 1.18\\pzfsize\\relax}\\selectfont #4}%\n\
    \\pzfshrinkfalse\n\
    \\ifdim\\wd\\pzflbox>#1\\unitlength \\ifdim\\pzfsize>#3\\unitlength \\pzfshrinktrue\\fi\\fi\n\
  \\ifpzfshrink \\pzfsize=0.94\\pzfsize \\repeat\n\
  \\usebox\\pzflbox}\n\
% \\pzflabels{width}{font size}{smallest size}{height}{alignment}{text}: a label on several lines.\n\
\\newcommand\\pzflabels[6]{%\n\
  \\pzfsize=#2\\unitlength\\relax\n\
  \\loop\n\
    \\sbox\\pzflbox{\\parbox[c]{#1\\unitlength}{\\fontsize{\\the\\pzfsize}{\\the\\dimexpr 1.18\\pzfsize\\relax}\\selectfont\n\
      #5\\parindent=0pt\\parskip=0pt #6\\par}}%\n\
    \\pzfshrinkfalse\n\
    \\ifdim\\dimexpr\\ht\\pzflbox+\\dp\\pzflbox\\relax>#4\\unitlength \\ifdim\\pzfsize>#3\\unitlength \\pzfshrinktrue\\fi\\fi\n\
  \\ifpzfshrink \\pzfsize=0.94\\pzfsize \\repeat\n\
  \\usebox\\pzflbox}\n\
% \\pzfigure{options}{file}{width x 100}{width}{height}{labels}: the figure as\n\
% \\includegraphics shows it, with the labels on top, in the file's points scaled alike.\n\
\\newcommand\\pzfigure[6]{\\begingroup\n\
  \\sbox\\pzfbox{\\includegraphics[#1]{#2}}%\n\
  \\setlength\\unitlength{\\dimexpr\\wd\\pzfbox*100/#3\\relax}%\n\
  \\begin{picture}(#4,#5)\\put(0,0){\\usebox\\pzfbox}#6\\end{picture}\\endgroup}\n";

/// What the PDF parser must take off a figure file for the rewritten source.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureStrip {
    /// The figure file, relative to the source's root.
    pub asset: String,
    /// The copy to write, relative to the project's root ([`stripped_path`]).
    pub stripped: String,
    /// The boxes of the translated labels, on page 1.
    pub regions: Vec<Region>,
}

/// Where the copy of `asset` without its translated words goes: one flat file name in
/// [`FIGURE_DIR`], so no `\graphicspath` can find another file first. A picture's copy
/// (its words painted over) is a PNG; any other file's is a PDF.
pub fn stripped_path(asset: &str) -> String {
    let (stem, extension) = match asset.rsplit_once('.') {
        Some((stem, ext)) if !ext.contains('/') => (stem, ext.to_ascii_lowercase()),
        _ => (asset, String::new()),
    };
    let extension = match extension.as_str() {
        "png" | "jpg" | "jpeg" => "png",
        "pdf" => "pdf",
        _ => return stripped_name(asset, "pdf"),
    };
    stripped_name(stem, extension)
}

fn stripped_name(stem: &str, extension: &str) -> String {
    let name: String = stem
        .chars()
        .map(|c| match c {
            '/' => '-',
            c if c.is_ascii_alphanumeric() || c == '-' || c == '_' => c,
            _ => '_',
        })
        .collect();
    format!("{FIGURE_DIR}/{name}.{extension}")
}

/// Whether `\includegraphics` with these options shows the file's page 1 scaled the same
/// both ways, so labels can be placed on it.
pub(super) fn plain_scaling(options: &str) -> bool {
    if options.contains('#') {
        return false;
    }
    let mut width = false;
    let mut height = false;
    let mut keep_ratio = false;
    for part in options.split(',') {
        let key = part.split('=').next().unwrap_or("").trim();
        match key {
            "angle" | "origin" | "trim" | "viewport" | "bb" | "bbllx" | "bblly" | "bburx"
            | "bbury" | "natwidth" | "natheight" | "page" | "decodearray" => return false,
            "width" => width = true,
            "height" | "totalheight" => height = true,
            "keepaspectratio" => {
                keep_ratio = !part.contains("=false");
            }
            _ => {}
        }
    }
    !(width && height) || keep_ratio
}

/// The figure as a `\pzfigure`, `labels` being each placed label's region, how it is set
/// and its translation as LaTeX.
pub(super) fn figure_tex(
    options: &str,
    file: &FigureFile,
    labels: &[(&Region, LabelPlace, String)],
) -> String {
    let stripped = stripped_path(&file.asset);
    let mut puts = String::from("%\n");
    // Covers first, so no label's cover hides another's translation.
    for (region, place, _) in labels {
        if place.cover {
            puts.push_str(&cover_tex(region, file.height, "\\unitlength"));
        }
    }
    for (region, place, latex) in labels {
        puts.push_str(&label_tex(region, file.height, place, latex, "\\pzflabel"));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // A page is far narrower than 2^31 hundredths of a point, and never negative.
    let width100 = (file.width * 100.0).round().max(1.0) as u64;
    format!(
        "\\pzfigure{{{}}}{{{stripped}}}{{{width100}}}{{{:.2}}}{{{:.2}}}{{{puts}}}",
        options.trim(),
        file.width,
        file.height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripped_copies_have_flat_safe_names() {
        assert_eq!(stripped_path("figs/loss.pdf"), "pz-figures/figs-loss.pdf");
        assert_eq!(stripped_path("a b/v1.2.PDF"), "pz-figures/a_b-v1_2.pdf");
        assert_eq!(stripped_path("figs/scan.JPG"), "pz-figures/figs-scan.png");
        assert_eq!(stripped_path("plot.png"), "pz-figures/plot.png");
    }

    #[test]
    fn only_plain_scaling_is_supported() {
        assert!(plain_scaling(""));
        assert!(plain_scaling("width=\\linewidth"));
        assert!(plain_scaling("width=3cm, height=2cm, keepaspectratio"));
        assert!(plain_scaling("scale=0.5"));
        assert!(!plain_scaling("width=3cm,height=2cm"));
        assert!(!plain_scaling("angle=90,width=3cm"));
        assert!(!plain_scaling("trim=1 2 3 4, clip"));
        assert!(!plain_scaling("page=2"));
        assert!(!plain_scaling("width=#1"));
    }
}
