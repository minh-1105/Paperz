//! Where each translatable unit of a PDF paper sits on its pages, as the PDF parser
//! reports it (`overlay.py` in the sidecar). It is kept beside the Document as
//! `papers/<dir>/layout.json` and used to write a translation into the same boxes
//! (`export::overlay`).
//!
//! Coordinates are in points (1/72 inch) with the origin at the top left of the visible
//! page.
//!
//! A paper imported from LaTeX has one too, for the labels of its included PDF figures
//! ([`FigureFile`]): their regions are on page 1 of the figure's own file.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Consecutive lines of a unit in one column of one page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    /// Counted from 1.
    pub page: u32,
    pub x0: f64,
    pub top: f64,
    pub x1: f64,
    pub bottom: f64,
    /// The font size of most of the text.
    pub size: f64,
    /// How far the first line starts right of `x0`, e.g. after a bullet that stays.
    #[serde(default)]
    pub indent: f64,
    pub lines: u32,
    #[serde(default)]
    pub bold: bool,
    /// `RRGGBB` of most of the text, if it is not black (white on a dark bar).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl Region {
    pub fn width(&self) -> f64 {
        (self.x1 - self.x0).max(0.0)
    }

    pub fn height(&self) -> f64 {
        (self.bottom - self.top).max(0.0)
    }
}

/// The regions of one unit: a block ID, a section's heading ID (`s3.h`) or a figure
/// label's ID (`s3.b4.l1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitLayout {
    pub id: String,
    pub regions: Vec<Region>,
    /// A caption's own label (`Figure 2:`), which is not part of its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Only for a figure label: how it is drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Drawn>,
}

/// How a figure label is drawn, for writing its translation in its place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drawn {
    /// Counter-clockwise degrees: 0, 90, 180 or 270.
    #[serde(default)]
    pub rotation: u32,
    #[serde(default)]
    pub align: DrawnAlign,
    /// Free room (points) before the label along its line: no ink, no other label.
    #[serde(default)]
    pub before: f64,
    /// Free room (points) after it.
    #[serde(default)]
    pub after: f64,
    /// The text stays under the translation, which must cover it. Only in layouts of parser
    /// versions before 9, whose `strip_text` left the text of included figures alone.
    #[serde(default)]
    pub in_form: bool,
    /// The label is text in a line with others (a table's cell, a line of an algorithm), so
    /// its translation must stand on the same baseline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_line: bool,
}

/// A line of the paper's table of contents. It is not in the Document: the translation of
/// what it lists is set there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentsEntry {
    pub region: Region,
    /// What it lists, as printed; or the title of the table (`Contents`).
    pub text: String,
    /// The unit it lists: a section's heading ID, or a figure or table (by its caption).
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub number: Option<String>,
    /// How far the text starts right of the number (points).
    #[serde(default)]
    pub start: f64,
    /// The page number it ends with.
    #[serde(default)]
    pub page: Option<String>,
    /// Whether dots lead to the page number.
    #[serde(default)]
    pub dots: bool,
    /// The title of the table itself.
    #[serde(default)]
    pub title: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawnAlign {
    Left,
    #[default]
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PageSize {
    pub width: f64,
    pub height: f64,
}

/// A figure kept in a PDF file of its own (`\includegraphics{plot.pdf}` in a LaTeX paper).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureFile {
    /// The figure block whose labels were read from the file.
    pub block: String,
    /// The file, relative to the source's root, as in the block's `asset`.
    pub asset: String,
    /// The size of the file's first page, in points.
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub pages: Vec<PageSize>,
    #[serde(default)]
    pub units: Vec<UnitLayout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub figures: Vec<FigureFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contents: Vec<ContentsEntry>,
}

impl Layout {
    pub fn unit(&self, id: &str) -> Option<&UnitLayout> {
        self.units.iter().find(|u| u.id == id)
    }

    /// The figure file read for block `id`.
    pub fn figure(&self, id: &str) -> Option<&FigureFile> {
        self.figures.iter().find(|f| f.block == id)
    }

    /// Reads `path`; `None` if there is no such file.
    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    /// Writes `path`, then renames, so readers never see half a file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_sidecar_writes_and_round_trips() {
        let json = r#"{"pages": [{"width": 612.0, "height": 792.0}],
            "units": [{"id": "s1.h", "regions": [{"page": 1, "x0": 72.5, "top": 251.0,
              "x1": 301.0, "bottom": 266.0, "size": 14.3, "indent": 0.0, "lines": 1, "bold": true}],
              "label": null},
              {"id": "s3.b3", "label": "Figure 1:", "regions": [{"page": 1, "x0": 310.9,
              "top": 351.5, "x1": 538.9, "bottom": 373.9, "size": 10.0, "lines": 2}]}]}"#;
        let layout: Layout = serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            layout.unit("s3.b3").and_then(|u| u.label.as_deref()),
            Some("Figure 1:")
        );
        assert!(layout.unit("s1.h").is_some_and(|u| u.regions[0].bold));
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("p").join("layout.json");
        assert_eq!(Layout::load(&path).ok(), Some(None));
        layout.save(&path).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Layout::load(&path).ok().flatten(), Some(layout));
    }
}
