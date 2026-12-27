//! Scanning a folder for an original and its translation, and opening what was chosen
//! (`paperz_pipeline::folders`).

use std::fs;
use std::path::Path;
use std::time::Duration;

use paperz_core::library::Library;
use paperz_core::projects::{Engine, OriginalPdf, ProjectError, Projects};
use paperz_pipeline::folders::{
    FolderChoice, FolderScan, TexLanguage, open_folder_project, scan_folder,
};
use paperz_pipeline::original::{OriginalError, original_pdf, rebuild_original, sync_original};
use paperz_pipeline::tex::{Distribution, TexInstall};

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

/// A library's projects, and a chosen folder with `EN/` and `VI/` in it.
fn pair_setup() -> (tempfile::TempDir, Projects, tempfile::TempDir) {
    let library = ok(tempfile::tempdir());
    let projects = Projects::new(library.path());
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "EN/a_en.tex", ENGLISH);
    write(dir.path(), "EN/a_en.pdf", "%PDF");
    write(dir.path(), "EN/b_en.tex", ENGLISH);
    write(dir.path(), "VI/a_vi.tex", VIETNAMESE);
    (library, projects, dir)
}

fn choice(translation: &str, original: Option<&str>) -> FolderChoice {
    FolderChoice {
        translation: translation.to_owned(),
        original: original.map(str::to_owned),
        use_existing_pdf: false,
    }
}

fn folder_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Every file and folder under `root`, with each file's content.
fn snapshot(root: &Path) -> Vec<(std::path::PathBuf, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    for entry in ok(fs::read_dir(root)) {
        let path = ok(entry).path();
        if path.is_dir() {
            found.extend(snapshot(&path));
            found.push((path, None));
        } else {
            let content = ok(fs::read(&path));
            found.push((path, Some(content)));
        }
    }
    found.sort();
    found
}

#[test]
fn a_pair_opens_as_the_translation_folder_with_the_original() {
    let (_library, projects, dir) = pair_setup();
    let before = snapshot(dir.path());
    let chosen = FolderChoice {
        use_existing_pdf: true,
        ..choice("VI/a_vi.tex", Some("EN/a_en.tex"))
    };

    let opened = ok(open_folder_project(&projects, dir.path(), &chosen));
    let project = opened.project;
    let folder = project.folder.clone().unwrap_or_default();
    assert!(Path::new(&folder).ends_with("VI"), "{folder}");
    assert_eq!(project.main_file, "a_vi.tex");
    assert_eq!(opened.file, "a_vi.tex");
    assert_eq!(project.name, folder_name(dir.path()));
    assert_eq!(project.original_pdf, Some(OriginalPdf::Disk));
    assert!(project.use_existing_pdf);

    let original = project.disk_original.clone();
    let tex = original.as_ref().map(|o| o.tex.clone()).unwrap_or_default();
    let pdf = original.and_then(|o| o.pdf).unwrap_or_default();
    for (path, end) in [(&tex, "EN/a_en.tex"), (&pdf, "EN/a_en.pdf")] {
        assert!(Path::new(path).is_absolute(), "{path}");
        assert!(Path::new(path).ends_with(end), "{path}");
        // The same form as the project's folder.
        assert!(!path.starts_with(r"\\?\"), "{path}");
    }
    assert_eq!(ok(projects.meta(&project.id)), project);
    assert_eq!(snapshot(dir.path()), before);
}

#[test]
fn a_single_file_opens_as_today() {
    let library = ok(tempfile::tempdir());
    let projects = Projects::new(library.path());
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "main.tex", "% !TEX program = lualatex\n");
    let chosen = FolderChoice {
        use_existing_pdf: true,
        ..choice("main.tex", None)
    };

    let opened = ok(open_folder_project(&projects, dir.path(), &chosen));
    assert_eq!(opened.file, "main.tex");
    assert_eq!(opened.project.name, folder_name(dir.path()));
    assert_eq!(opened.project.engine, Engine::LuaLatex);
    assert_eq!(opened.project.disk_original, None);
    assert_eq!(opened.project.original_pdf, None);
    assert!(opened.project.use_existing_pdf);
}

#[test]
fn opening_again_keeps_the_project_and_updates_the_original() {
    let (_library, projects, dir) = pair_setup();
    let first = ok(open_folder_project(
        &projects,
        dir.path(),
        &choice("VI/a_vi.tex", Some("EN/a_en.tex")),
    ))
    .project;

    let again = ok(open_folder_project(
        &projects,
        dir.path(),
        &choice("VI/a_vi.tex", Some("EN/b_en.tex")),
    ))
    .project;
    assert_eq!(again.id, first.id);
    assert_eq!(again.name, first.name);
    let original = again.disk_original.clone();
    let tex = original.as_ref().map(|o| o.tex.clone()).unwrap_or_default();
    assert!(Path::new(&tex).ends_with("EN/b_en.tex"), "{tex}");
    assert_eq!(original.and_then(|o| o.pdf), None);
    assert_eq!(ok(projects.list()).len(), 1);
}

#[test]
fn opening_the_translation_alone_keeps_the_pair() {
    let (_library, projects, dir) = pair_setup();
    let first = ok(open_folder_project(
        &projects,
        dir.path(),
        &FolderChoice {
            use_existing_pdf: true,
            ..choice("VI/a_vi.tex", Some("EN/a_en.tex"))
        },
    ))
    .project;

    let again = ok(open_folder_project(
        &projects,
        &dir.path().join("VI"),
        &choice("a_vi.tex", None),
    ))
    .project;
    assert_eq!(again.id, first.id);
    assert_eq!(again.disk_original, first.disk_original);
    assert_eq!(again.original_pdf, Some(OriginalPdf::Disk));
    assert!(again.use_existing_pdf);
    assert_eq!(ok(projects.meta(&first.id)), first);
}

#[test]
fn swapped_sides_in_one_folder_open_the_other_way_round() {
    let library = ok(tempfile::tempdir());
    let projects = Projects::new(library.path());
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "x_en.tex", ENGLISH);
    write(dir.path(), "x_vi.tex", VIETNAMESE);
    let first = ok(open_folder_project(
        &projects,
        dir.path(),
        &choice("x_vi.tex", Some("x_en.tex")),
    ))
    .project;

    let swapped = ok(open_folder_project(
        &projects,
        dir.path(),
        &choice("x_en.tex", Some("x_vi.tex")),
    ))
    .project;
    assert_eq!(swapped.id, first.id);
    assert_eq!(swapped.main_file, "x_en.tex");
    let tex = swapped.disk_original.map(|o| o.tex).unwrap_or_default();
    assert!(Path::new(&tex).ends_with("x_vi.tex"), "{tex}");
}

#[test]
fn the_same_file_on_both_sides_is_refused() {
    let (_library, projects, dir) = pair_setup();
    let mut originals = vec!["VI/a_vi.tex"];
    if cfg!(windows) {
        originals.push("vi/A_VI.tex");
    }
    for original in originals {
        let chosen = choice("VI/a_vi.tex", Some(original));
        let result = open_folder_project(&projects, dir.path(), &chosen);
        assert!(
            matches!(result, Err(ProjectError::InvalidPath(_))),
            "{original}: {result:?}"
        );
    }
    assert!(ok(projects.list()).is_empty());
}

#[test]
fn only_tex_files_inside_the_folder_open() {
    let (_library, projects, dir) = pair_setup();
    let chosen_folder = dir.path().join("VI");
    let absolute = chosen_folder.join("a_vi.tex").display().to_string();
    let invalid = ["../EN/a_en.tex", "../VI/a_vi.tex", absolute.as_str(), ""];
    for path in invalid.iter().chain(&["../EN/a_en.pdf"]) {
        for chosen in [choice(path, None), choice("a_vi.tex", Some(path))] {
            let result = open_folder_project(&projects, &chosen_folder, &chosen);
            assert!(
                matches!(result, Err(ProjectError::InvalidPath(_))),
                "{path}: {result:?}"
            );
        }
    }
    for chosen in [
        choice("EN/a_en.pdf", None),
        choice("VI/a_vi.tex", Some("EN/a_en.pdf")),
    ] {
        let result = open_folder_project(&projects, dir.path(), &chosen);
        assert!(
            matches!(result, Err(ProjectError::InvalidPath(_))),
            "{result:?}"
        );
    }
    for chosen in [
        choice("VI/no.tex", None),
        choice("VI/a_vi.tex", Some("EN/no.tex")),
    ] {
        let result = open_folder_project(&projects, dir.path(), &chosen);
        assert!(
            matches!(result, Err(ProjectError::NotFound(_))),
            "{result:?}"
        );
    }
    assert!(ok(projects.list()).is_empty());
}

/// [`pair_setup`] opened as a pair of `EN/a_en.tex` and `VI/a_vi.tex`, with a library.
async fn opened_pair(
    use_existing_pdf: bool,
) -> (
    tempfile::TempDir,
    Library,
    Projects,
    tempfile::TempDir,
    String,
) {
    let (home, projects, dir) = pair_setup();
    let library = ok(Library::open(home.path().join("library")).await);
    let chosen = FolderChoice {
        use_existing_pdf,
        ..choice("VI/a_vi.tex", Some("EN/a_en.tex"))
    };
    let id = ok(open_folder_project(&projects, dir.path(), &chosen))
        .project
        .id;
    (home, library, projects, dir, id)
}

async fn original(
    library: &Library,
    projects: &Projects,
    tex: Option<&TexInstall>,
    id: &str,
) -> Result<Vec<u8>, OriginalError> {
    original_pdf(library, projects, tex, id, Duration::from_secs(300)).await
}

/// A TeX installation with no programs in it.
fn no_programs(bin: &Path) -> TexInstall {
    TexInstall {
        bin_dir: bin.to_path_buf(),
        distribution: Distribution::TexLive,
        version: "test".to_owned(),
        cache_dir: None,
    }
}

#[tokio::test]
async fn an_existing_original_pdf_is_used_as_it_is() {
    let (home, library, projects, dir, id) = opened_pair(true).await;
    let before = snapshot(dir.path());
    let pdf = ok(original(&library, &projects, None, &id).await);
    assert_eq!(pdf, b"%PDF");
    assert_eq!(snapshot(dir.path()), before);

    // Jumps use the SyncTeX data beside that PDF, when there is some.
    let tex = no_programs(home.path());
    let spot = ok(sync_original(&projects, &tex, &id, 3).await);
    assert_eq!(spot, None);
    write(dir.path(), "EN/a_en.synctex.gz", "data");
    let spot = sync_original(&projects, &tex, &id, 3).await;
    assert!(matches!(spot, Err(OriginalError::Sync(_))), "{spot:?}");
}

#[tokio::test]
async fn disk_original_missing_is_an_error_not_a_panic() {
    let (home, library, projects, dir, id) = opened_pair(true).await;
    ok(fs::remove_file(dir.path().join("EN/a_en.tex")));
    let tex = no_programs(home.path());
    for result in [
        original(&library, &projects, None, &id).await,
        rebuild_original(&projects, None, &id, Duration::from_secs(5)).await,
        sync_original(&projects, &tex, &id, 1)
            .await
            .map(|_| Vec::new()),
    ] {
        assert!(
            matches!(&result, Err(OriginalError::OriginalMissing(path)) if path.ends_with("a_en.tex")),
            "{result:?}"
        );
    }
}

#[tokio::test]
async fn without_tex_a_build_is_no_tex() {
    let (_home, library, projects, dir, id) = opened_pair(false).await;
    let before = snapshot(dir.path());
    let result = original(&library, &projects, None, &id).await;
    assert!(matches!(result, Err(OriginalError::NoTex)), "{result:?}");
    let result = rebuild_original(&projects, None, &id, Duration::from_secs(5)).await;
    assert!(matches!(result, Err(OriginalError::NoTex)), "{result:?}");
    assert_eq!(snapshot(dir.path()), before);
}

#[tokio::test]
async fn the_translation_beside_the_original_is_not_copied() {
    let home = ok(tempfile::tempdir());
    let library = ok(Library::open(home.path().join("library")).await);
    let projects = Projects::new(home.path().join("projects"));
    let dir = ok(tempfile::tempdir());
    write(dir.path(), "x_en.tex", ENGLISH);
    write(dir.path(), "x_vi.tex", VIETNAMESE);
    let chosen = choice("x_vi.tex", Some("x_en.tex"));
    let id = ok(open_folder_project(&projects, dir.path(), &chosen))
        .project
        .id;

    // No program to compile with: the copy is made, then the build stops.
    let tex = no_programs(home.path());
    let result = original(&library, &projects, Some(&tex), &id).await;
    assert!(
        matches!(result, Err(OriginalError::Compile(_))),
        "{result:?}"
    );
    let copy = projects.dir(&id).join(".paperz/disk-original/src");
    assert!(copy.join("x_en.tex").is_file());
    assert!(!copy.join("x_vi.tex").exists());
}

#[tokio::test]
#[ignore = "needs TeX (pdfLaTeX and synctex) installed on this machine"]
async fn the_original_is_built_outside_its_folder() {
    use paperz_pipeline::tex::discover::discover;

    let tex = discover().await.unwrap_or_else(|| panic!("no TeX found"));
    let home = ok(tempfile::tempdir());
    let library = ok(Library::open(home.path().join("library")).await);
    let projects = Projects::new(home.path().join("projects"));
    let dir = ok(tempfile::tempdir());
    let main = "\\documentclass{article}\n\\begin{document}\n\\input{parts/body}\n\
                A short paper.\n\\end{document}\n";
    write(dir.path(), "a_en.tex", main);
    write(dir.path(), "parts/body.tex", "Its first part.\n");
    write(dir.path(), ".hidden/secret.tex", "x");
    // The translation's folder is inside the original's.
    write(dir.path(), "vi/a_vi.tex", VIETNAMESE);
    let chosen = choice("vi/a_vi.tex", Some("a_en.tex"));
    let id = ok(open_folder_project(&projects, dir.path(), &chosen))
        .project
        .id;
    let before = snapshot(dir.path());

    let pdf = ok(original(&library, &projects, Some(&tex), &id).await);
    assert!(pdf.starts_with(b"%PDF"));
    assert_eq!(snapshot(dir.path()), before);
    let work = projects.dir(&id).join(".paperz/disk-original");
    assert_eq!(ok(fs::read(work.join("a_en.pdf"))), pdf);
    assert!(work.join("a_en.synctex.gz").is_file());
    assert!(work.join("src/parts/body.tex").is_file());
    assert!(!work.join("src/vi").exists());
    assert!(!work.join("src/.hidden").exists());
    let stamp = ok(fs::read_to_string(work.join("stamp.json")));

    // Line 4 is the text of the main file.
    let spot = ok(sync_original(&projects, &tex, &id, 4).await);
    assert_eq!(spot.map(|s| s.page), Some(1));

    // Nothing changed: the same build is shown, and needs no TeX.
    let marker = work.join("src/marker");
    ok(fs::write(&marker, ""));
    assert_eq!(ok(original(&library, &projects, None, &id).await), pdf);
    assert!(marker.is_file());
    assert_eq!(snapshot(dir.path()), before);

    let longer = main.replace("A short paper.", "A somewhat longer paper.");
    write(dir.path(), "a_en.tex", longer);
    let before = snapshot(dir.path());
    ok(original(&library, &projects, Some(&tex), &id).await);
    assert!(!marker.exists(), "not rebuilt");
    assert_ne!(ok(fs::read_to_string(work.join("stamp.json"))), stamp);

    ok(fs::write(&marker, ""));
    let rebuilt = ok(rebuild_original(&projects, Some(&tex), &id, Duration::from_secs(300)).await);
    assert!(rebuilt.starts_with(b"%PDF"));
    assert!(!marker.exists(), "not rebuilt");
    assert_eq!(snapshot(dir.path()), before);
}
