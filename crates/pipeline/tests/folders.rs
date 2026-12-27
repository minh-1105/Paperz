//! Scanning a folder for an original and its translation (`paperz_pipeline::folders`).

use std::fs;
use std::path::Path;

use paperz_core::projects::ProjectError;
use paperz_pipeline::folders::{FolderScan, TexLanguage, scan_folder};

const ENGLISH: &str =
    "\\documentclass{article}\n\\begin{document}\nA short paper.\n\\end{document}\n";
const VIETNAMESE: &str = "\\documentclass{article}\n\\begin{document}\nChúng tôi đề xuất một phương pháp mới để dịch các bài báo khoa học từ tiếng Anh sang tiếng Việt, đồng thời giữ nguyên bố cục của tài liệu gốc.\n\\end{document}\n";

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn write(root: &Path, path: &str, content: impl AsRef<[u8]>) {
    let path = root.join(path);
    if let Some(parent) = path.parent() {
        ok(fs::create_dir_all(parent));
    }
    ok(fs::write(path, content));
}

fn paths(scan: &FolderScan) -> Vec<&str> {
    scan.candidates.iter().map(|c| c.path.as_str()).collect()
}

fn languages(scan: &FolderScan) -> Vec<Option<TexLanguage>> {
    scan.candidates.iter().map(|c| c.language).collect()
}

/// The paths chosen as original and translation.
fn pair(scan: &FolderScan) -> (Option<&str>, Option<&str>) {
    let path = |i: Option<usize>| i.map(|i| scan.candidates[i].path.as_str());
    (path(scan.original), path(scan.translation))
}

#[test]
fn en_and_vi_subfolders_pair_by_name() {
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "EN/a_en.tex", ENGLISH);
    write(dir.path(), "EN/a_en.pdf", "%PDF");
    write(dir.path(), "VI/a_vi.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(paths(&scan), ["EN/a_en.tex", "VI/a_vi.tex"]);
    assert_eq!(pair(&scan), (Some("EN/a_en.tex"), Some("VI/a_vi.tex")));
    assert!(scan.candidates[0].has_pdf && !scan.candidates[1].has_pdf);
    assert!(Path::new(&scan.folder).is_absolute());
    let name = dir.path().file_name().and_then(|n| n.to_str());
    assert_eq!(Some(scan.name.as_str()), name);
}

#[test]
fn files_side_by_side_pair_by_name() {
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "x_en.tex", ENGLISH);
    write(dir.path(), "x-vi.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(pair(&scan), (Some("x_en.tex"), Some("x-vi.tex")));
}

#[test]
fn a_folder_named_for_a_language_names_its_files() {
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "En/main.tex", VIETNAMESE);
    write(dir.path(), "vI/main.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(pair(&scan), (Some("En/main.tex"), Some("vI/main.tex")));
}

#[test]
fn without_names_the_vietnamese_text_decides() {
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "a/main.tex", ENGLISH);
    write(dir.path(), "b/main.tex", VIETNAMESE);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(pair(&scan), (Some("a/main.tex"), Some("b/main.tex")));
}

#[test]
fn only_letters_outside_comments_count_and_a_few_decide_nothing() {
    let dir = ok(tempfile::tempdir());
    let letters = |n: usize| "Đ".repeat(n);
    let body = |text: String| format!("\\documentclass{{article}}\n{text}\n");
    write(
        dir.path(),
        "commented.tex",
        body(format!("% {}", letters(30))),
    );
    write(dir.path(), "few.tex", body(letters(19)));
    write(
        dir.path(),
        "percent.tex",
        body(format!("5\\% {}", letters(20))),
    );
    // Not UTF-8: read lossily, the scan goes on.
    let mut latin1 = body("caf".to_owned()).into_bytes();
    latin1.push(0xE9);
    write(dir.path(), "latin1.tex", latin1);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(
        paths(&scan),
        ["commented.tex", "few.tex", "latin1.tex", "percent.tex"]
    );
    assert_eq!(
        languages(&scan),
        [
            Some(TexLanguage::En),
            None,
            Some(TexLanguage::En),
            Some(TexLanguage::Vi)
        ]
    );
    // Two English files: which one is the original is for the user to say.
    assert_eq!(pair(&scan), (None, None));
}

#[test]
fn one_main_file_is_not_a_pair() {
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "main.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(paths(&scan), ["main.tex"]);
    assert_eq!(pair(&scan), (None, None));
}

#[test]
fn chapters_and_drawings_are_not_candidates() {
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "main.tex", ENGLISH);
    write(
        dir.path(),
        "intro.tex",
        "\\section{Intro}\n% \\documentclass{x}\n",
    );
    write(dir.path(), "paper/figures/plot.tex", ENGLISH);
    write(dir.path(), ".hidden.tex", ENGLISH);
    write(dir.path(), ".paperz/build.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(paths(&scan), ["main.tex"]);
}

#[test]
fn at_most_twenty_candidates() {
    let dir = ok(tempfile::tempdir());
    for i in 0..24 {
        write(dir.path(), &format!("sub/p{i:02}.tex"), ENGLISH);
    }
    write(dir.path(), "z.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert_eq!(scan.candidates.len(), 20);
    // The folder's own files come first.
    assert_eq!(paths(&scan)[..2], ["z.tex", "sub/p00.tex"]);
}

#[test]
fn at_most_two_hundred_tex_files_are_read() {
    let dir = ok(tempfile::tempdir());
    for i in 0..200 {
        write(dir.path(), &format!("c{i:03}.tex"), "\\section{A}\n");
    }
    write(dir.path(), "sub/main.tex", ENGLISH);

    let scan = ok(scan_folder(dir.path()));
    assert!(scan.candidates.is_empty(), "{:?}", paths(&scan));
}

#[test]
fn a_missing_folder_is_not_found() {
    let dir = ok(tempfile::tempdir());
    let result = scan_folder(&dir.path().join("nowhere"));
    assert!(
        matches!(result, Err(ProjectError::NotFound(_))),
        "{result:?}"
    );
}
