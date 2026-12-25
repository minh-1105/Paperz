//! Noto Serif, bundled so a Vietnamese project compiles with XeLaTeX on any machine.
//!
//! The four static TTFs and their licence (SIL OFL 1.1) are embedded in the binary and
//! written into `<project>/fonts/`; the project then loads them by path through
//! [`FONTSPEC_PREAMBLE`], so the font does not have to be installed on the system.
//! Source: `notofonts/notofonts.github.io`, `fonts/NotoSerif/hinted/ttf/`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of a project the fonts are written to.
pub const FONT_DIR: &str = "fonts";

/// Preamble lines that load the bundled fonts from [`FONT_DIR`] (needs XeLaTeX or LuaLaTeX).
pub const FONTSPEC_PREAMBLE: &str = "\\usepackage{fontspec}\n\
\\setmainfont{NotoSerif}[Path=fonts/, Extension=.ttf, UprightFont=*-Regular, BoldFont=*-Bold, ItalicFont=*-Italic, BoldItalicFont=*-BoldItalic]\n";

const FILES: [(&str, &[u8]); 5] = [
    (
        "NotoSerif-Regular.ttf",
        include_bytes!("../../assets/fonts/NotoSerif-Regular.ttf"),
    ),
    (
        "NotoSerif-Bold.ttf",
        include_bytes!("../../assets/fonts/NotoSerif-Bold.ttf"),
    ),
    (
        "NotoSerif-Italic.ttf",
        include_bytes!("../../assets/fonts/NotoSerif-Italic.ttf"),
    ),
    (
        "NotoSerif-BoldItalic.ttf",
        include_bytes!("../../assets/fonts/NotoSerif-BoldItalic.ttf"),
    ),
    ("OFL.txt", include_bytes!("../../assets/fonts/OFL.txt")),
];

/// Writes the four Noto Serif TTFs and `OFL.txt` into `<project_dir>/fonts/`, creating the
/// folder. Only files with these exact names are replaced; anything else there is kept.
/// Returns the paths written.
pub fn install_fonts(project_dir: &Path) -> Result<Vec<PathBuf>, io::Error> {
    let dir = project_dir.join(FONT_DIR);
    fs::create_dir_all(&dir)?;
    FILES
        .iter()
        .map(|(name, bytes)| {
            let path = dir.join(name);
            fs::write(&path, bytes)?;
            Ok(path)
        })
        .collect()
}

/// Like [`install_fonts`], but for a folder of the user's: only the files not there yet are
/// written, so nothing of theirs is replaced. Returns the paths written.
pub fn install_missing_fonts(dir: &Path) -> Result<Vec<PathBuf>, io::Error> {
    let fonts = dir.join(FONT_DIR);
    fs::create_dir_all(&fonts)?;
    let mut written = Vec::new();
    for (name, bytes) in FILES {
        let path = fonts.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                io::Write::write_all(&mut file, bytes)?;
                written.push(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(written)
}
