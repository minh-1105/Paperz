//! Noto Serif bundled into LaTeX projects (`paperz_pipeline::tex::fonts`).

use std::fs;

use paperz_pipeline::tex::fonts::{FONT_DIR, FONTSPEC_PREAMBLE, install_fonts};

const STYLES: [&str; 4] = ["Regular", "Bold", "Italic", "BoldItalic"];

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn installs_four_fonts_and_license() {
    let dir = ok(tempfile::tempdir());
    let written = ok(install_fonts(dir.path()));
    assert_eq!(written.len(), 5);

    let fonts = dir.path().join(FONT_DIR);
    for style in STYLES {
        let bytes = ok(fs::read(fonts.join(format!("NotoSerif-{style}.ttf"))));
        assert!(bytes.len() > 100_000, "{style} looks truncated");
        assert_eq!(&bytes[..4], &[0, 1, 0, 0], "{style} is not a TrueType file");
    }
    let license = ok(fs::read_to_string(fonts.join("OFL.txt")));
    assert!(license.contains("SIL OPEN FONT LICENSE"));
    assert!(license.contains("Noto Project Authors"));
    for path in &written {
        assert!(path.starts_with(&fonts));
        assert!(path.exists());
    }
}

#[test]
fn keeps_other_files_in_fonts_dir() {
    let dir = ok(tempfile::tempdir());
    let fonts = dir.path().join(FONT_DIR);
    ok(fs::create_dir_all(&fonts));
    ok(fs::write(fonts.join("mine.otf"), b"mine"));

    ok(install_fonts(dir.path()));

    assert_eq!(ok(fs::read(fonts.join("mine.otf"))), b"mine");
}

#[test]
fn preamble_points_at_installed_files() {
    let dir = ok(tempfile::tempdir());
    ok(install_fonts(dir.path()));

    assert!(FONTSPEC_PREAMBLE.contains("\\usepackage{fontspec}"));
    assert!(FONTSPEC_PREAMBLE.contains(&format!("Path={FONT_DIR}/")));
    for style in STYLES {
        assert!(
            FONTSPEC_PREAMBLE.contains(&format!("*-{style}")),
            "preamble lacks {style}"
        );
        let file = dir
            .path()
            .join(FONT_DIR)
            .join(format!("NotoSerif-{style}.ttf"));
        assert!(file.exists());
    }
}
