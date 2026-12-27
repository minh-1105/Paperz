//! LaTeX project folders and their files (`paperz_core::projects`).

use paperz_core::export::ExportLanguage;
use paperz_core::projects::{
    DiskOriginal, Engine, EntryKind, MAX_TEXT_BYTES, OriginalPdf, ProjectError, Projects,
};

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn setup() -> (tempfile::TempDir, Projects, String) {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let meta = ok(projects.create("Paper", Engine::PdfLatex));
    (dir, projects, meta.id)
}

#[test]
fn create_lists_and_reads_meta() {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    assert!(ok(projects.list()).is_empty());
    let first = ok(projects.create("Luận văn chương 2", Engine::XeLatex));
    let second = ok(projects.create("Luận văn chương 2", Engine::PdfLatex));
    assert_eq!(first.id, "luan-van-chuong-2");
    assert_eq!(second.id, "luan-van-chuong-2-2");
    assert_eq!(first.name, "Luận văn chương 2");
    assert_eq!(first.main_file, "main.tex");
    assert_eq!(first.engine, Engine::XeLatex);
    assert!(
        projects
            .dir(&first.id)
            .join(".paperz/project.json")
            .is_file()
    );
    let ids: Vec<String> = ok(projects.list()).into_iter().map(|m| m.id).collect();
    assert_eq!(ids, ["luan-van-chuong-2-2", "luan-van-chuong-2"]);
    assert_eq!(ok(projects.meta(&first.id)), first);
    let odd = ok(projects.create("  ###  ", Engine::PdfLatex));
    assert_eq!(odd.id, "project");
    assert!(matches!(
        projects.meta("../x"),
        Err(ProjectError::InvalidId(_))
    ));
}

#[test]
fn tree_skips_paperz_and_sorts() {
    let (_dir, projects, id) = setup();
    ok(projects.create_dir(&id, "sections"));
    ok(projects.create_file(&id, "sections/b.tex"));
    ok(projects.create_file(&id, "sections/a.tex"));
    ok(projects.create_file(&id, "main.tex"));
    ok(projects.create_file(&id, "refs.bib"));
    let tree = ok(projects.tree(&id));
    let paths: Vec<(&str, EntryKind)> = tree.iter().map(|e| (e.path.as_str(), e.kind)).collect();
    assert_eq!(
        paths,
        [
            ("sections", EntryKind::Dir),
            ("sections/a.tex", EntryKind::File),
            ("sections/b.tex", EntryKind::File),
            ("main.tex", EntryKind::File),
            ("refs.bib", EntryKind::File),
        ]
    );
}

#[test]
fn paths_outside_are_refused() {
    let (_dir, projects, id) = setup();
    let bad = [
        "",
        "../x",
        "a/../../x",
        "/x",
        "\\x",
        "C:/x",
        "C:x",
        ".paperz/project.json",
        ".PaperZ",
        "a/./b",
        "a//b",
        "con?.tex",
        "trailing.",
    ];
    for path in bad {
        let invalid = |r: Result<_, ProjectError>| matches!(r, Err(ProjectError::InvalidPath(_)));
        assert!(
            invalid(projects.read_text(&id, path).map(|_| ())),
            "read {path:?}"
        );
        assert!(
            invalid(projects.write_text(&id, path, "x")),
            "write {path:?}"
        );
        assert!(invalid(projects.create_file(&id, path)), "create {path:?}");
        assert!(invalid(projects.create_dir(&id, path)), "mkdir {path:?}");
        assert!(invalid(projects.delete(&id, path)), "delete {path:?}");
        assert!(
            invalid(projects.rename(&id, path, "ok.tex")),
            "rename from {path:?}"
        );
    }
    ok(projects.create_file(&id, "ok.tex"));
    assert!(matches!(
        projects.rename(&id, "ok.tex", "../out.tex"),
        Err(ProjectError::InvalidPath(_))
    ));
}

#[cfg(unix)]
#[test]
fn a_link_leaving_the_project_is_refused() {
    let (dir, projects, id) = setup();
    let outside = dir.path().join("outside");
    ok(std::fs::create_dir(&outside));
    ok(std::fs::write(outside.join("secret.tex"), "secret"));
    ok(std::os::unix::fs::symlink(
        &outside,
        projects.dir(&id).join("link"),
    ));
    assert!(matches!(
        projects.read_text(&id, "link/secret.tex"),
        Err(ProjectError::InvalidPath(_))
    ));
    assert!(matches!(
        projects.write_text(&id, "link/new.tex", "x"),
        Err(ProjectError::InvalidPath(_))
    ));
}

#[test]
fn rename_and_create_never_overwrite() {
    let (_dir, projects, id) = setup();
    ok(projects.write_text(&id, "a.tex", "A"));
    ok(projects.write_text(&id, "b.tex", "B"));
    assert!(matches!(
        projects.create_file(&id, "a.tex"),
        Err(ProjectError::Exists(_))
    ));
    assert!(matches!(
        projects.create_dir(&id, "a.tex"),
        Err(ProjectError::Exists(_))
    ));
    assert!(matches!(
        projects.rename(&id, "a.tex", "b.tex"),
        Err(ProjectError::Exists(_))
    ));
    assert_eq!(ok(projects.read_text(&id, "b.tex")), "B");
    ok(projects.create_dir(&id, "sub"));
    ok(projects.rename(&id, "a.tex", "sub/c.tex"));
    assert_eq!(ok(projects.read_text(&id, "sub/c.tex")), "A");
    assert!(matches!(
        projects.read_text(&id, "a.tex"),
        Err(ProjectError::NotFound(_))
    ));
    assert!(matches!(
        projects.rename(&id, "nope.tex", "x.tex"),
        Err(ProjectError::NotFound(_))
    ));
}

#[test]
fn write_text_round_trips_utf8() {
    let (_dir, projects, id) = setup();
    let text = "\\section{Giới thiệu}\nCông thức $\\alpha$.\n";
    ok(projects.write_text(&id, "main.tex", text));
    assert_eq!(ok(projects.read_text(&id, "main.tex")), text);
    // Saving again replaces the file.
    ok(projects.write_text(&id, "main.tex", "v2"));
    assert_eq!(ok(projects.read_text(&id, "main.tex")), "v2");
    // No temporary file is left behind.
    let leftovers = ok(std::fs::read_dir(projects.dir(&id).join(".paperz")))
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .count();
    assert_eq!(leftovers, 0);
    // Writing needs the folder to exist.
    assert!(matches!(
        projects.write_text(&id, "missing/x.tex", "x"),
        Err(ProjectError::NotFound(_))
    ));
    // A byte-order mark is not shown in the editor.
    ok(std::fs::write(
        projects.dir(&id).join("bom.tex"),
        "\u{feff}abc",
    ));
    assert_eq!(ok(projects.read_text(&id, "bom.tex")), "abc");
}

#[test]
fn read_text_refuses_binary_and_large() {
    let (_dir, projects, id) = setup();
    let root = projects.dir(&id);
    ok(std::fs::write(
        root.join("fig.png"),
        [0x89, b'P', b'N', b'G', 0, 1, 2],
    ));
    assert!(matches!(
        projects.read_text(&id, "fig.png"),
        Err(ProjectError::NotText(_))
    ));
    ok(std::fs::write(root.join("latin1.tex"), [b'a', 0xe9, b'b']));
    assert!(matches!(
        projects.read_text(&id, "latin1.tex"),
        Err(ProjectError::NotText(_))
    ));
    let big = vec![b'a'; usize::try_from(MAX_TEXT_BYTES).unwrap_or(usize::MAX) + 1];
    ok(std::fs::write(root.join("big.tex"), big));
    assert!(matches!(
        projects.read_text(&id, "big.tex"),
        Err(ProjectError::TooLarge(_))
    ));
    ok(projects.create_dir(&id, "dir"));
    assert!(matches!(
        projects.read_text(&id, "dir"),
        Err(ProjectError::NotText(_))
    ));
}

#[test]
fn import_file_keeps_name_and_numbers_clashes() {
    let (dir, projects, id) = setup();
    let source = dir.path().join("plot.pdf");
    ok(std::fs::write(&source, b"%PDF-1.5"));
    ok(projects.create_dir(&id, "figures"));
    let first = ok(projects.import_file(&id, &source, "figures"));
    let second = ok(projects.import_file(&id, &source, "figures"));
    let root = ok(projects.import_file(&id, &source, ""));
    assert_eq!(first.path, "figures/plot.pdf");
    assert_eq!(second.path, "figures/plot (2).pdf");
    assert_eq!(root.path, "plot.pdf");
    assert_eq!(first.size, 8);
    assert!(matches!(
        projects.import_file(&id, &source, "../x"),
        Err(ProjectError::InvalidPath(_))
    ));
}

#[test]
fn delete_removes_folders() {
    let (_dir, projects, id) = setup();
    ok(projects.create_dir(&id, "sections"));
    ok(projects.write_text(&id, "sections/a.tex", "A"));
    ok(projects.delete(&id, "sections"));
    assert!(ok(projects.tree(&id)).is_empty());
    assert!(matches!(
        projects.delete(&id, "sections"),
        Err(ProjectError::NotFound(_))
    ));
}

#[test]
fn set_engine_is_saved() {
    let (_dir, projects, id) = setup();
    let meta = ok(projects.set_engine(&id, Engine::LuaLatex));
    assert_eq!(meta.engine, Engine::LuaLatex);
    assert_eq!(ok(projects.meta(&id)).engine, Engine::LuaLatex);
}

#[test]
fn bytes_of_a_file() {
    let (_dir, projects, id) = setup();
    ok(std::fs::write(
        projects.dir(&id).join("fig.png"),
        [0u8, 1, 2, 255],
    ));
    assert_eq!(
        ok(projects.read_bytes(&id, "fig.png")),
        vec![0u8, 1, 2, 255]
    );
    assert!(matches!(
        projects.read_bytes(&id, "missing.png"),
        Err(ProjectError::NotFound(_))
    ));
}

#[test]
fn bytes_refuse_paths_outside() {
    let (_dir, projects, id) = setup();
    for path in ["../x.png", ".paperz/project.json", "C:/x.png"] {
        assert!(
            matches!(
                projects.read_bytes(&id, path),
                Err(ProjectError::InvalidPath(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn preview_round_trip() {
    let (dir, projects, id) = setup();
    assert_eq!(ok(projects.read_preview(&id)), None);
    let dest = dir.path().join("out.pdf");
    assert!(matches!(
        projects.export_preview(&id, &dest),
        Err(ProjectError::NotFound(_))
    ));
    let built = dir.path().join("built.pdf");
    ok(std::fs::write(&built, b"%PDF-1.5 x"));
    ok(projects.save_preview(&id, &built));
    assert_eq!(ok(projects.read_preview(&id)), Some(b"%PDF-1.5 x".to_vec()));
    ok(projects.export_preview(&id, &dest));
    assert_eq!(ok(std::fs::read(&dest)), b"%PDF-1.5 x");
    // The preview is the app's file: it is not in the tree.
    assert!(
        ok(projects.tree(&id))
            .iter()
            .all(|e| !e.path.contains("preview"))
    );
}

#[test]
fn original_round_trip() {
    let (dir, projects, id) = setup();
    assert_eq!(ok(projects.read_original(&id)), None);
    let pdf = dir.path().join("main.pdf");
    ok(std::fs::write(&pdf, b"%PDF original"));
    ok(projects.save_original(&id, &pdf));
    assert_eq!(
        ok(projects.read_original(&id)),
        Some(b"%PDF original".to_vec())
    );
    assert_eq!(ok(projects.read_preview(&id)), None);
}

#[test]
fn older_projects_get_the_place_of_their_original() {
    let (_dir, projects, id) = setup();
    assert_eq!(ok(projects.meta(&id)).original_pdf, None);
    let mut meta = ok(projects.meta(&id));
    meta.source_doc = Some("sha256:x".into());
    // Generated from a paper, not in its layout.
    meta.source_language = Some(ExportLanguage::Translated);
    ok(projects.save_meta(&meta));
    assert_eq!(ok(projects.meta(&id)).original_pdf, None);
    meta.source_language = None;
    meta.untrusted = true;
    ok(projects.save_meta(&meta));
    assert_eq!(
        ok(projects.meta(&id)).original_pdf,
        Some(OriginalPdf::Compiled)
    );
    ok(std::fs::write(
        projects.dir(&id).join("original.pdf"),
        b"%PDF",
    ));
    assert_eq!(
        ok(projects.meta(&id)).original_pdf,
        Some(OriginalPdf::Paper)
    );
}

#[test]
fn a_new_name_keeps_the_folder() {
    let (_dir, projects, id) = setup();
    ok(projects.set_name(&id, "  Tên mới "));
    ok(projects.set_name(&id, "  "));
    let meta = ok(projects.meta(&id));
    assert_eq!(meta.name, "Tên mới");
    assert_eq!(meta.id, id);
}

#[test]
fn remove_deletes_the_project() {
    let (_dir, projects, id) = setup();
    ok(projects.remove(&id));
    assert!(!projects.dir(&id).exists());
    assert!(ok(projects.list()).is_empty());
    assert!(matches!(
        projects.remove(&id),
        Err(ProjectError::NotFound(_))
    ));
    assert!(matches!(
        projects.remove("../x"),
        Err(ProjectError::InvalidId(_))
    ));
}

/// A project holding sources, build leftovers and a preview, as a compile leaves it.
fn zip_setup(name: &str) -> (tempfile::TempDir, Projects, String) {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let id = ok(projects.create(name, Engine::XeLatex)).id;
    let root = projects.dir(&id);
    for (path, text) in [
        ("main.tex", "\\documentclass{article}"),
        ("refs.bib", "@article{a,}"),
        ("paper.bbl", "\\begin{thebibliography}"),
        ("fig/a.png", "png"),
        ("fonts/OFL.txt", "SIL Open Font License"),
        ("main.aux", "aux"),
        ("main.log", "log"),
        ("main.synctex.gz", "gz"),
        ("sub/x.toc", "toc"),
    ] {
        let file = root.join(path);
        ok(std::fs::create_dir_all(file.parent().unwrap_or(&root)));
        ok(std::fs::write(file, text));
    }
    let built = dir.path().join("built.pdf");
    ok(std::fs::write(&built, b"%PDF-1.7 translated"));
    ok(projects.save_preview(&id, &built));
    (dir, projects, id)
}

fn zip_names(path: &std::path::Path) -> Vec<String> {
    let mut archive = ok(zip::ZipArchive::new(ok(std::fs::File::open(path))));
    let mut names: Vec<String> = (0..archive.len())
        .map(|i| ok(archive.by_index(i)).name().to_owned())
        .collect();
    names.sort();
    names
}

fn zip_read(path: &std::path::Path, name: &str) -> Vec<u8> {
    use std::io::Read;
    let mut archive = ok(zip::ZipArchive::new(ok(std::fs::File::open(path))));
    let mut entry = ok(archive.by_name(name));
    let mut bytes = Vec::new();
    ok(entry.read_to_end(&mut bytes));
    bytes
}

#[test]
fn export_zip_lists_sources_and_pdf() {
    let (dir, projects, id) = zip_setup("Paper");
    let dest = dir.path().join("out.zip");
    ok(projects.export_zip(&id, &dest));
    assert_eq!(
        zip_names(&dest),
        [
            "Paper/Paper.pdf",
            "Paper/fig/a.png",
            "Paper/fonts/OFL.txt",
            "Paper/main.tex",
            "Paper/paper.bbl",
            "Paper/refs.bib",
        ]
    );
    assert_eq!(zip_read(&dest, "Paper/Paper.pdf"), b"%PDF-1.7 translated");
    assert_eq!(zip_read(&dest, "Paper/refs.bib"), b"@article{a,}");
}

#[test]
fn export_zip_leaves_out_build_files_and_app_dir() {
    let (dir, projects, id) = zip_setup("Paper");
    let dest = dir.path().join("out.zip");
    ok(projects.export_zip(&id, &dest));
    for name in zip_names(&dest) {
        for end in [".aux", ".log", ".synctex.gz", ".toc"] {
            assert!(!name.ends_with(end), "{name}");
        }
        assert!(!name.contains(".paperz"), "{name}");
    }
}

#[test]
fn export_zip_without_preview_has_sources() {
    let (dir, projects, id) = setup();
    ok(std::fs::write(projects.dir(&id).join("main.tex"), "x"));
    let dest = dir.path().join("out.zip");
    ok(projects.export_zip(&id, &dest));
    let names = zip_names(&dest);
    assert!(names.contains(&"Paper/main.tex".to_owned()), "{names:?}");
    assert!(names.iter().all(|n| !n.ends_with(".pdf")), "{names:?}");
}

#[test]
fn export_zip_names_folder_safely() {
    for (name, folder) in [
        ("a: b?*/\"c", "a_ b____c"),
        ("   ", "project"),
        ("Bài báo. ", "Bài báo"),
    ] {
        let (dir, projects, id) = zip_setup(name);
        let dest = dir.path().join("out.zip");
        ok(projects.export_zip(&id, &dest));
        let names = zip_names(&dest);
        assert!(
            names.contains(&format!("{folder}/main.tex")),
            "{name:?}: {names:?}"
        );
        assert!(
            names.contains(&format!("{folder}/{folder}.pdf")),
            "{name:?}: {names:?}"
        );
    }
}

#[test]
fn export_zip_unknown_project_fails() {
    let (dir, projects, _) = setup();
    let dest = dir.path().join("out.zip");
    assert!(matches!(
        projects.export_zip("missing", &dest),
        Err(ProjectError::NotFound(_) | ProjectError::InvalidId(_) | ProjectError::Io(_))
    ));
    assert!(!dest.exists());
}

#[test]
fn export_zip_replaces_existing_dest() {
    let (dir, projects, id) = zip_setup("Paper");
    let dest = dir.path().join("out.zip");
    ok(std::fs::write(&dest, b"old"));
    ok(projects.export_zip(&id, &dest));
    ok(projects.export_zip(&id, &dest));
    assert!(zip_names(&dest).contains(&"Paper/main.tex".to_owned()));
    assert!(!dir.path().join("out.zip.part").exists());
}

#[test]
fn export_zip_numbers_the_pdf_around_a_source_of_its_name() {
    let (dir, projects, id) = zip_setup("Paper");
    ok(std::fs::write(
        projects.dir(&id).join("Paper.pdf"),
        b"a figure",
    ));
    let dest = dir.path().join("out.zip");
    ok(projects.export_zip(&id, &dest));
    assert_eq!(zip_read(&dest, "Paper/Paper.pdf"), b"a figure");
    assert_eq!(
        zip_read(&dest, "Paper/Paper (2).pdf"),
        b"%PDF-1.7 translated"
    );
}

#[test]
fn export_zip_keeps_the_folder_name_short() {
    let long = "Attention Is All You Need: a very long paper title that goes on and on and on";
    let (dir, projects, id) = zip_setup(long);
    let dest = dir.path().join("out.zip");
    ok(projects.export_zip(&id, &dest));
    let names = zip_names(&dest);
    let folder = names[0].split('/').next().unwrap_or_default().to_owned();
    assert!(folder.chars().count() <= 60, "{folder:?}");
    assert!(
        !folder.ends_with(' ') && !folder.ends_with('.'),
        "{folder:?}"
    );
    assert!(
        names.contains(&format!("{folder}/{folder}.pdf")),
        "{names:?}"
    );
}

/// A folder on the machine with a `main.tex`, and a library beside it.
fn folder_setup() -> (tempfile::TempDir, Projects, std::path::PathBuf) {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let mine = dir.path().join("Luận văn");
    ok(std::fs::create_dir_all(mine.join("chapters")));
    ok(std::fs::write(
        mine.join("main.tex"),
        "\\documentclass{article}\n",
    ));
    ok(std::fs::write(mine.join("chapters/one.tex"), "One\n"));
    (dir, projects, mine)
}

#[test]
fn an_opened_folder_is_read_and_written_in_place() {
    let (_dir, projects, mine) = folder_setup();
    let meta = ok(projects.open_folder(&mine, "main.tex", Engine::XeLatex, None));
    assert_eq!(meta.name, "Luận văn");
    assert_eq!(meta.main_file, "main.tex");
    assert!(meta.folder.is_some());
    assert_eq!(
        ok(std::fs::canonicalize(ok(projects.files_dir(&meta.id)))),
        ok(std::fs::canonicalize(&mine))
    );
    let paths: Vec<String> = ok(projects.tree(&meta.id))
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert_eq!(paths, ["chapters", "chapters/one.tex", "main.tex"]);
    assert_eq!(
        ok(projects.read_text(&meta.id, "chapters/one.tex")),
        "One\n"
    );
    ok(projects.write_text(&meta.id, "main.tex", "\\documentclass{book}\n"));
    assert_eq!(
        ok(std::fs::read_to_string(mine.join("main.tex"))),
        "\\documentclass{book}\n"
    );
    ok(projects.create_file(&meta.id, "chapters/two.tex"));
    assert!(mine.join("chapters/two.tex").is_file());
    // Nothing of the app's lands in the user's folder, temporary files included.
    let names: Vec<String> = ok(std::fs::read_dir(&mine))
        .map(|e| ok(e).file_name().to_string_lossy().into_owned())
        .collect();
    let mut names = names;
    names.sort();
    assert_eq!(names, ["chapters", "main.tex"]);
    assert!(
        projects
            .dir(&meta.id)
            .join(".paperz/project.json")
            .is_file()
    );
}

#[test]
fn paths_outside_an_opened_folder_are_refused() {
    let (dir, projects, mine) = folder_setup();
    ok(std::fs::write(dir.path().join("secret.txt"), "x"));
    let meta = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None));
    for path in [
        "../secret.txt",
        "C:/secret.txt",
        "/etc/passwd",
        ".paperz/project.json",
    ] {
        assert!(
            matches!(
                projects.read_text(&meta.id, path),
                Err(ProjectError::InvalidPath(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn opening_a_folder_again_gives_its_project() {
    let (_dir, projects, mine) = folder_setup();
    ok(std::fs::write(
        mine.join("other.tex"),
        "\\documentclass{article}\n",
    ));
    let first = ok(projects.open_folder(&mine, "main.tex", Engine::XeLatex, None));
    let again = ok(projects.open_folder(&mine, "other.tex", Engine::PdfLatex, None));
    assert_eq!(again.id, first.id);
    assert_eq!(again.main_file, "other.tex");
    assert_eq!(
        again.engine,
        Engine::XeLatex,
        "an open project keeps its engine"
    );
    assert_eq!(ok(projects.list()).len(), 1);
}

#[test]
fn a_missing_main_file_opens_nothing() {
    let (_dir, projects, mine) = folder_setup();
    assert!(matches!(
        projects.open_folder(&mine, "nope.tex", Engine::PdfLatex, None),
        Err(ProjectError::NotFound(_))
    ));
    assert!(ok(projects.list()).is_empty());
    assert!(matches!(
        projects.open_folder(&mine.join("gone"), "main.tex", Engine::PdfLatex, None),
        Err(ProjectError::NotFound(_))
    ));
}

#[test]
fn a_folder_of_the_library_is_not_opened() {
    let (_dir, projects, _mine) = folder_setup();
    let meta = ok(projects.create("Paper", Engine::PdfLatex));
    ok(projects.write_text(&meta.id, "main.tex", "\\documentclass{article}\n"));
    assert!(matches!(
        projects.open_folder(&projects.dir(&meta.id), "main.tex", Engine::PdfLatex, None),
        Err(ProjectError::InvalidPath(_))
    ));
}

#[test]
fn removing_an_opened_folder_keeps_its_files() {
    let (_dir, projects, mine) = folder_setup();
    let meta = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None));
    ok(projects.remove(&meta.id));
    assert!(ok(projects.list()).is_empty());
    assert!(mine.join("main.tex").is_file());
    assert!(mine.join("chapters/one.tex").is_file());
}

#[test]
fn an_opened_folder_keeps_its_preview_in_the_library() {
    let (dir, projects, mine) = folder_setup();
    let meta = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None));
    let pdf = dir.path().join("out.pdf");
    ok(std::fs::write(&pdf, "%PDF"));
    ok(projects.save_preview(&meta.id, &pdf));
    assert_eq!(ok(projects.read_preview(&meta.id)), Some(b"%PDF".to_vec()));
    assert!(!mine.join(".paperz").exists());
    let zip = dir.path().join("out.zip");
    ok(projects.export_zip(&meta.id, &zip));
    let names = zip_names(&zip);
    assert!(names.iter().any(|n| n.ends_with("/main.tex")), "{names:?}");
    assert!(
        names.iter().any(|n| n.ends_with("/chapters/one.tex")),
        "{names:?}"
    );
    assert!(names.iter().any(|n| n.ends_with(".pdf")), "{names:?}");
}

#[test]
fn a_moved_folder_is_reported_missing() {
    let (_dir, projects, mine) = folder_setup();
    let meta = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None));
    ok(std::fs::rename(&mine, mine.with_file_name("moved")));
    assert!(matches!(
        projects.tree(&meta.id),
        Err(ProjectError::NotFound(_))
    ));
    assert_eq!(ok(projects.list()).len(), 1, "still listed, to be removed");
}

#[test]
fn the_tree_skips_version_control_and_caches() {
    let (_dir, projects, mine) = folder_setup();
    ok(std::fs::create_dir_all(mine.join(".git/objects")));
    ok(std::fs::create_dir_all(
        mine.join("chapters/node_modules/x"),
    ));
    let meta = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None));
    let paths: Vec<String> = ok(projects.tree(&meta.id))
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert_eq!(paths, ["chapters", "chapters/one.tex", "main.tex"]);
}

#[test]
fn open_folder_takes_the_given_name() {
    let (_dir, projects, mine) = folder_setup();
    let meta =
        ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, Some("LLM_Foundations")));
    assert_eq!(meta.name, "LLM_Foundations");
    assert_eq!(meta.id, "llm-foundations");
    let again = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, Some("Other")));
    assert_eq!(again.id, meta.id);
    assert_eq!(again.name, "LLM_Foundations");
}

#[test]
fn a_disk_original_is_kept_in_project_json() {
    let (dir, projects, mine) = folder_setup();
    let id = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None)).id;
    let original = DiskOriginal {
        tex: dir.path().join("en/main.tex").display().to_string(),
        pdf: Some(dir.path().join("en/main.pdf").display().to_string()),
    };
    let set = ok(projects.set_disk_original(&id, Some(original.clone()), true));
    assert_eq!(ok(projects.meta(&id)), set);
    assert_eq!(set.original_pdf, Some(OriginalPdf::Disk));
    assert_eq!(set.disk_original, Some(original));
    assert!(set.use_existing_pdf);
    let cleared = ok(projects.set_disk_original(&id, None, false));
    assert_eq!(ok(projects.meta(&id)), cleared);
    assert_eq!(cleared.original_pdf, None);
    assert_eq!(cleared.disk_original, None);
    assert!(!cleared.use_existing_pdf);
}

#[test]
fn old_project_json_reads_without_the_new_fields() {
    let (_dir, projects, id) = setup();
    ok(std::fs::write(
        projects.dir(&id).join(".paperz/project.json"),
        r#"{"id":"paper","name":"Paper","created_at":"2026-01-01T00:00:00.000Z",
            "main_file":"main.tex","engine":"pdf_latex"}"#,
    ));
    let meta = ok(projects.meta(&id));
    assert_eq!(meta.disk_original, None);
    assert!(!meta.use_existing_pdf);
}

/// A pair project over `paper/` with `x_vi.tex`, and its original `x_en.tex`/`x_en.pdf`
/// beside it.
fn pair_setup() -> (tempfile::TempDir, Projects, std::path::PathBuf, String) {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let paper = dir.path().join("paper");
    ok(std::fs::create_dir(&paper));
    for (name, text) in [("x_vi.tex", "vi"), ("x_en.tex", "en"), ("x_en.pdf", "%PDF")] {
        ok(std::fs::write(paper.join(name), text));
    }
    let id = ok(projects.open_folder(&paper, "x_vi.tex", Engine::PdfLatex, None)).id;
    let original = DiskOriginal {
        tex: paper.join("x_en.tex").display().to_string(),
        pdf: Some(paper.join("x_en.pdf").display().to_string()),
    };
    ok(projects.set_disk_original(&id, Some(original), false));
    (dir, projects, paper, id)
}

/// A pair project over `paper/main.tex`, its original being `paper/en/main.tex`.
fn nested_pair_setup() -> (tempfile::TempDir, Projects, std::path::PathBuf, String) {
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let paper = dir.path().join("paper");
    ok(std::fs::create_dir_all(paper.join("en")));
    ok(std::fs::write(paper.join("main.tex"), "vi"));
    ok(std::fs::write(paper.join("en/main.tex"), "en"));
    let id = ok(projects.open_folder(&paper, "main.tex", Engine::PdfLatex, None)).id;
    let original = DiskOriginal {
        tex: paper.join("en/main.tex").display().to_string(),
        pdf: None,
    };
    ok(projects.set_disk_original(&id, Some(original), false));
    (dir, projects, paper, id)
}

fn read_only<T: std::fmt::Debug>(result: Result<T, ProjectError>) {
    assert!(
        matches!(result, Err(ProjectError::ReadOnly(_))),
        "{result:?}"
    );
}

fn text_of(path: std::path::PathBuf) -> String {
    ok(std::fs::read_to_string(path))
}

fn marked(projects: &Projects, id: &str) -> Vec<(String, bool)> {
    ok(projects.tree(id))
        .into_iter()
        .map(|e| (e.path, e.read_only))
        .collect()
}

#[test]
fn the_original_files_cannot_be_written() {
    let (_dir, projects, paper, id) = pair_setup();
    read_only(projects.write_text(&id, "x_en.tex", "changed"));
    read_only(projects.rename(&id, "x_en.tex", "y.tex"));
    read_only(projects.rename(&id, "x_vi.tex", "x_en.tex"));
    read_only(projects.delete(&id, "x_en.pdf"));
    read_only(projects.create_file(&id, "x_en.pdf"));
    assert_eq!(text_of(paper.join("x_en.tex")), "en");
    assert_eq!(text_of(paper.join("x_en.pdf")), "%PDF");
    assert_eq!(text_of(paper.join("x_vi.tex")), "vi");
    assert!(!paper.join("y.tex").exists());
    ok(projects.write_text(&id, "x_vi.tex", "new"));
    assert_eq!(text_of(paper.join("x_vi.tex")), "new");
}

#[test]
fn a_deleted_original_is_not_recreated() {
    let (dir, projects, paper, id) = pair_setup();
    ok(std::fs::remove_file(paper.join("x_en.pdf")));
    read_only(projects.create_file(&id, "x_en.pdf"));
    read_only(projects.create_dir(&id, "x_en.pdf"));
    read_only(projects.rename(&id, "x_vi.tex", "x_en.pdf"));
    let source = dir.path().join("x_en.pdf");
    ok(std::fs::write(&source, "other"));
    read_only(projects.import_file(&id, &source, ""));
    assert!(!paper.join("x_en.pdf").exists());
}

#[test]
fn the_original_pdf_name_is_protected_before_there_is_one() {
    let (dir, projects, paper, id) = pair_setup();
    ok(std::fs::remove_file(paper.join("x_en.pdf")));
    let original = DiskOriginal {
        tex: paper.join("x_en.tex").display().to_string(),
        pdf: None,
    };
    ok(projects.set_disk_original(&id, Some(original), false));
    read_only(projects.create_file(&id, "x_en.pdf"));
    read_only(projects.create_dir(&id, "x_en.pdf"));
    read_only(projects.rename(&id, "x_vi.tex", "x_en.pdf"));
    let source = dir.path().join("x_en.pdf");
    ok(std::fs::write(&source, "other"));
    read_only(projects.import_file(&id, &source, ""));
    assert!(!paper.join("x_en.pdf").exists());
    ok(std::fs::write(paper.join("x_en.pdf"), "%PDF later"));
    read_only(projects.delete(&id, "x_en.pdf"));
    assert!(marked(&projects, &id).contains(&("x_en.pdf".to_owned(), true)));
}

#[test]
fn the_original_never_becomes_the_main_file() {
    let (_dir, projects, paper, id) = pair_setup();
    let meta = ok(projects.open_folder(&paper, "x_en.tex", Engine::PdfLatex, None));
    assert_eq!(meta.id, id);
    assert_eq!(meta.main_file, "x_vi.tex");
    assert_eq!(ok(projects.meta(&id)).main_file, "x_vi.tex");
    let (_dir, projects, paper, id) = nested_pair_setup();
    let meta = ok(projects.open_folder(&paper, "en/main.tex", Engine::PdfLatex, None));
    assert_eq!(meta.main_file, "main.tex");
    assert_eq!(ok(projects.meta(&id)).main_file, "main.tex");
}

#[test]
fn an_import_numbers_around_the_original() {
    let (dir, projects, paper, id) = pair_setup();
    let source = dir.path().join("x_en.tex");
    ok(std::fs::write(&source, "other"));
    assert_eq!(
        ok(projects.import_file(&id, &source, "")).path,
        "x_en (2).tex"
    );
    assert_eq!(text_of(paper.join("x_en.tex")), "en");
}

#[cfg(windows)]
#[test]
fn another_letter_case_is_still_the_original() {
    let (_dir, projects, paper, id) = pair_setup();
    read_only(projects.write_text(&id, "X_EN.TEX", "changed"));
    read_only(projects.delete(&id, "X_en.pdf"));
    ok(std::fs::remove_file(paper.join("x_en.pdf")));
    read_only(projects.create_file(&id, "X_EN.PDF"));
}

#[test]
fn the_original_folder_inside_the_project_is_read_only() {
    let (dir, projects, paper, id) = nested_pair_setup();
    let source = dir.path().join("figure.png");
    ok(std::fs::write(&source, "png"));
    read_only(projects.create_file(&id, "en/new.tex"));
    read_only(projects.create_dir(&id, "en/sub"));
    read_only(projects.delete(&id, "en"));
    read_only(projects.rename(&id, "en", "english"));
    read_only(projects.rename(&id, "main.tex", "en/moved.tex"));
    read_only(projects.import_file(&id, &source, "en"));
    assert_eq!(text_of(paper.join("en/main.tex")), "en");
    let inside: Vec<_> = ok(std::fs::read_dir(paper.join("en"))).collect();
    assert_eq!(inside.len(), 1);
    ok(projects.write_text(&id, "main.tex", "new"));
    assert_eq!(text_of(paper.join("main.tex")), "new");
}

#[test]
fn a_folder_holding_the_original_is_not_moved_or_deleted() {
    let (_dir, projects, paper, id) = nested_pair_setup();
    ok(std::fs::create_dir_all(paper.join("source/en")));
    ok(std::fs::write(paper.join("source/en/main.tex"), "en"));
    let original = DiskOriginal {
        tex: paper.join("source/en/main.tex").display().to_string(),
        pdf: None,
    };
    ok(projects.set_disk_original(&id, Some(original), false));
    read_only(projects.delete(&id, "source"));
    read_only(projects.rename(&id, "source", "old"));
    assert_eq!(text_of(paper.join("source/en/main.tex")), "en");
    ok(projects.create_file(&id, "source/notes.tex"));
}

#[test]
fn tree_marks_the_original_read_only() {
    let entry = |path: &str, read_only| (path.to_owned(), read_only);
    let (_dir, projects, _paper, id) = pair_setup();
    assert_eq!(
        marked(&projects, &id),
        [
            entry("x_en.pdf", true),
            entry("x_en.tex", true),
            entry("x_vi.tex", false),
        ]
    );
    let (_dir, projects, _paper, id) = nested_pair_setup();
    assert_eq!(
        marked(&projects, &id),
        [
            entry("en", true),
            entry("en/main.tex", true),
            entry("main.tex", false),
        ]
    );
}

#[test]
fn without_an_original_nothing_is_read_only() {
    let (dir, projects, mine) = folder_setup();
    let id = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None)).id;
    let source = dir.path().join("figure.png");
    ok(std::fs::write(&source, "png"));
    assert!(marked(&projects, &id).iter().all(|(_, ro)| !ro));
    ok(projects.write_text(&id, "main.tex", "new"));
    ok(projects.create_file(&id, "chapters/two.tex"));
    ok(projects.create_dir(&id, "figures"));
    ok(projects.import_file(&id, &source, "figures"));
    ok(projects.rename(&id, "chapters", "parts"));
    ok(projects.delete(&id, "parts"));
}

/// A folder project over `mine/` and a compiled preview for it holding `%PDF built`.
fn built_setup() -> (tempfile::TempDir, Projects, std::path::PathBuf, String) {
    let (dir, projects, mine) = folder_setup();
    let id = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None)).id;
    let pdf = dir.path().join("out.pdf");
    ok(std::fs::write(&pdf, "%PDF built"));
    ok(projects.save_preview(&id, &pdf));
    (dir, projects, mine, id)
}

/// The names in `folder`, sorted.
fn names_in(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = ok(std::fs::read_dir(folder))
        .map(|e| ok(e).file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn the_folder_pdf_shows_until_the_first_compile() {
    let (_dir, projects, mine) = folder_setup();
    let id = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None)).id;
    ok(projects.set_disk_original(&id, None, true));
    assert_eq!(ok(projects.existing_pdf(&id)), None, "there is none yet");
    ok(std::fs::write(mine.join("main.pdf"), "%PDF own"));
    assert_eq!(ok(projects.existing_pdf(&id)), Some(b"%PDF own".to_vec()));
    ok(projects.set_disk_original(&id, None, false));
    assert_eq!(ok(projects.existing_pdf(&id)), None);
}

#[test]
fn a_library_project_has_no_folder_pdf() {
    let (_dir, projects, id) = setup();
    ok(std::fs::write(projects.dir(&id).join("main.pdf"), "%PDF"));
    ok(projects.set_disk_original(&id, None, true));
    assert_eq!(ok(projects.existing_pdf(&id)), None);
}

#[test]
fn saving_writes_the_preview_over_the_folder_pdf() {
    let (_dir, projects, mine, id) = built_setup();
    ok(std::fs::write(mine.join("main.pdf"), "%PDF old"));
    let before = names_in(&mine);
    assert_eq!(ok(projects.save_pdf_to_folder(&id)), "main.pdf");
    assert_eq!(text_of(mine.join("main.pdf")), "%PDF built");
    assert_eq!(names_in(&mine), before);
}

#[test]
fn the_saved_pdf_goes_beside_a_nested_main_file() {
    let (_dir, projects, mine, id) = built_setup();
    ok(projects.open_folder(&mine, "chapters/one.tex", Engine::PdfLatex, None));
    assert_eq!(ok(projects.save_pdf_to_folder(&id)), "chapters/one.pdf");
    assert_eq!(text_of(mine.join("chapters/one.pdf")), "%PDF built");
    assert_eq!(names_in(&mine.join("chapters")), ["one.pdf", "one.tex"]);
}

#[test]
fn saving_without_a_preview_is_refused() {
    let (_dir, projects, mine) = folder_setup();
    let id = ok(projects.open_folder(&mine, "main.tex", Engine::PdfLatex, None)).id;
    let before = names_in(&mine);
    assert!(matches!(
        projects.save_pdf_to_folder(&id),
        Err(ProjectError::NotFound(_))
    ));
    assert_eq!(names_in(&mine), before);
}

#[test]
fn saving_a_library_project_is_refused() {
    let (_dir, projects, id) = setup();
    assert!(matches!(
        projects.save_pdf_to_folder(&id),
        Err(ProjectError::InvalidPath(_))
    ));
}

#[test]
fn saving_over_the_original_pdf_is_refused() {
    let (_dir, projects, mine, id) = built_setup();
    ok(std::fs::write(mine.join("main.pdf"), "%PDF en"));
    let original = DiskOriginal {
        tex: mine.join("chapters/one.tex").display().to_string(),
        pdf: Some(mine.join("main.pdf").display().to_string()),
    };
    ok(projects.set_disk_original(&id, Some(original), false));
    read_only(projects.save_pdf_to_folder(&id));
    assert_eq!(text_of(mine.join("main.pdf")), "%PDF en");
}

/// Another program holding the PDF open must not cost the user that PDF.
#[cfg(windows)]
#[test]
fn a_locked_folder_pdf_is_left_as_it_was() {
    use std::os::windows::fs::OpenOptionsExt;

    let (_dir, projects, mine, id) = built_setup();
    ok(std::fs::write(mine.join("main.pdf"), "%PDF old"));
    let before = names_in(&mine);
    let lock = ok(std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(mine.join("main.pdf")));
    assert!(matches!(
        projects.save_pdf_to_folder(&id),
        Err(ProjectError::Io(_))
    ));
    drop(lock);
    assert_eq!(text_of(mine.join("main.pdf")), "%PDF old");
    assert_eq!(names_in(&mine), before);
}

#[test]
fn exporting_over_the_original_is_refused() {
    let (dir, projects, paper, id) = pair_setup();
    let built = dir.path().join("out.pdf");
    ok(std::fs::write(&built, "%PDF built"));
    ok(projects.save_preview(&id, &built));
    for name in ["x_en.tex", "x_en.pdf"] {
        read_only(projects.export_preview(&id, &paper.join(name)));
        read_only(projects.export_zip(&id, &paper.join(name)));
    }
    assert_eq!(text_of(paper.join("x_en.tex")), "en");
    assert_eq!(text_of(paper.join("x_en.pdf")), "%PDF");
    ok(std::fs::remove_file(paper.join("x_en.pdf")));
    read_only(projects.export_preview(&id, &paper.join("x_en.pdf")));
    assert_eq!(names_in(&paper), ["x_en.tex", "x_vi.tex"]);
    ok(projects.export_preview(&id, &paper.join("copy.pdf")));

    let (dir, projects, paper, id) = nested_pair_setup();
    ok(projects.save_preview(&id, &{
        let built = dir.path().join("out.pdf");
        ok(std::fs::write(&built, "%PDF built"));
        built
    }));
    read_only(projects.export_preview(&id, &paper.join("en/new.pdf")));
    read_only(projects.export_zip(&id, &paper.join("en/new.zip")));
    assert_eq!(names_in(&paper.join("en")), ["main.tex"]);
}

#[test]
fn the_original_tex_of_a_pair_is_read_as_text() {
    let (_dir, projects, paper, id) = pair_setup();
    ok(std::fs::write(
        paper.join("x_en.tex"),
        "\u{feff}\\section{A}",
    ));
    assert_eq!(ok(projects.read_original_tex(&id)), "\\section{A}");

    ok(std::fs::write(
        paper.join("x_en.tex"),
        vec![b'a'; MAX_TEXT_BYTES as usize + 1],
    ));
    assert!(matches!(
        projects.read_original_tex(&id),
        Err(ProjectError::TooLarge(_))
    ));

    ok(std::fs::remove_file(paper.join("x_en.tex")));
    assert!(matches!(
        projects.read_original_tex(&id),
        Err(ProjectError::NotFound(_))
    ));
}

#[test]
fn a_project_without_a_disk_original_has_no_original_tex() {
    let (_dir, projects, id) = setup();
    assert!(matches!(
        projects.read_original_tex(&id),
        Err(ProjectError::InvalidPath(_))
    ));
}
