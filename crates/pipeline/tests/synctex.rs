//! SyncTeX output parsing, and (ignored) jumps with the real `synctex`.

use std::time::Duration;

use paperz_core::projects::{Engine, Projects};
use paperz_pipeline::projects::{compile_project, sync_to_pdf, sync_to_source};
use paperz_pipeline::tex::synctex::{PdfSpot, parse_edit, parse_view};

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn view_output_is_read() {
    let out = "This is SyncTeX command line utility, version 1.5\nSyncTeX result begin\n\
               Output:.b/main.pdf\nPage:2\nx:174.445831\ny:134.764633\nh:133.768372\n\
               v:134.874207\nW:343.711060\nH:7.023649\nbefore:\noffset:-1\nmiddle:\nafter:\n\
               SyncTeX result end\n";
    assert_eq!(
        parse_view(out),
        Some(PdfSpot {
            page: 2,
            x: 174.445831,
            y: 134.764633,
            h: 133.768372,
            v: 134.874207,
            width: 343.71106,
            height: 7.023649,
        })
    );
    assert_eq!(parse_view("SyncTeX Warning: No tag for ./main.tex\n"), None);
}

#[test]
fn edit_output_is_read() {
    let out = "SyncTeX result begin\nOutput:.b/main.pdf\nInput:C:\\p\\sec\\a.tex\nLine:12\n\
               Column:-1\nOffset:0\nContext:\nSyncTeX result end\n";
    assert_eq!(parse_edit(out), Some(("C:\\p\\sec\\a.tex".to_owned(), 12)));
    assert_eq!(parse_edit("Line:0\nInput:x"), Some(("x".to_owned(), 1)));
    assert_eq!(parse_edit("nothing"), None);
}

#[cfg(windows)]
#[test]
fn windows_paths_match_without_case() {
    use paperz_pipeline::projects::project_file;

    let dir = std::path::Path::new("C:\\Data\\projects\\p");
    assert_eq!(
        project_file("c:\\data\\Projects\\p\\sec\\a.tex", dir).as_deref(),
        Some("sec/a.tex")
    );
    assert_eq!(project_file("c:\\data\\projects\\pq\\a.tex", dir), None);
}

/// Source → PDF → source with the real TeX and `synctex`. Run with `-- --ignored`.
#[tokio::test]
#[ignore]
async fn jumps_both_ways() {
    let tex = paperz_pipeline::tex::discover::discover()
        .await
        .unwrap_or_else(|| panic!("no TeX found"));
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let id = ok(projects.create("sync", Engine::XeLatex)).id;
    ok(projects.create_dir(&id, "sec"));
    ok(projects.write_text(
        &id,
        "main.tex",
        "\\documentclass{article}\n\\begin{document}\nHello world.\n\n\\input{sec/a}\n\\end{document}\n",
    ));
    ok(projects.write_text(&id, "sec/a.tex", "Second part\nline two.\n"));
    assert_eq!(
        ok(sync_to_pdf(&projects, &tex, &id, "main.tex", 3).await),
        None,
        "nothing compiled yet"
    );
    ok(compile_project(&projects, &tex, &id, Duration::from_secs(120)).await);
    let spot = ok(sync_to_pdf(&projects, &tex, &id, "sec/a.tex", 2).await)
        .unwrap_or_else(|| panic!("no PDF place for sec/a.tex:2"));
    assert_eq!(spot.page, 1);
    let back = ok(sync_to_source(&projects, &tex, &id, spot.page, spot.x, spot.y).await)
        .unwrap_or_else(|| panic!("no source place"));
    assert_eq!(back.file, "sec/a.tex");
    assert!((1..=2).contains(&back.line), "{back:?}");
}

/// A `.tex` opened from a folder on the machine (with a space and Vietnamese in its name)
/// compiles in place with the real TeX, builds outside it, and jumps both ways. Run with
/// `-- --ignored`.
#[tokio::test]
#[ignore]
async fn an_opened_folder_compiles_and_jumps() {
    use paperz_pipeline::projects::new_tex_file;

    let tex = paperz_pipeline::tex::discover::discover()
        .await
        .unwrap_or_else(|| panic!("no TeX found"));
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let mine = dir.path().join("Luận văn của tôi");
    ok(std::fs::create_dir_all(&mine));
    let opened = ok(new_tex_file(
        &projects,
        &mine.join("bài viết.tex"),
        Engine::XeLatex,
    ));
    let id = opened.project.id;
    let main = ok(projects.read_text(&id, "bài viết.tex"));
    let main = main.replace(
        "\\section{}\n",
        "\\section{Mở đầu}\nTiếng Việt có dấu.\n\n\\input{phan2}\n",
    );
    ok(projects.write_text(&id, "bài viết.tex", &main));
    ok(projects.write_text(&id, "phan2.tex", "Phần hai\ndòng hai.\n"));
    let out = ok(compile_project(&projects, &tex, &id, Duration::from_secs(300)).await);
    assert!(out.preview, "{}", out.log);
    let mut names: Vec<String> = ok(std::fs::read_dir(&mine))
        .map(|e| ok(e).file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["bài viết.tex", "fonts", "phan2.tex"],
        "nothing built in the folder"
    );
    let spot = ok(sync_to_pdf(&projects, &tex, &id, "phan2.tex", 2).await)
        .unwrap_or_else(|| panic!("no PDF place for phan2.tex:2"));
    let back = ok(sync_to_source(&projects, &tex, &id, spot.page, spot.x, spot.y).await)
        .unwrap_or_else(|| panic!("no source place"));
    assert_eq!(back.file, "phan2.tex");
}

/// A click on a unit of a PDF overlay project lands on its text in `main.tex`, not on the
/// page it is set over. Run with `-- --ignored`.
#[tokio::test]
#[ignore]
async fn overlay_units_jump_to_their_text() {
    use paperz_core::export::overlay::{LAYOUT_TEX, OVERLAY_STY, STY_FILE};

    let tex = paperz_pipeline::tex::discover::discover()
        .await
        .unwrap_or_else(|| panic!("no TeX found"));
    let dir = ok(tempfile::tempdir());
    let projects = Projects::new(dir.path().join("projects"));
    let id = ok(projects.create("overlay", Engine::XeLatex)).id;
    let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/pdf/synthetic-two-column/main.pdf");
    ok(std::fs::copy(page, projects.dir(&id).join("original.pdf")));
    ok(projects.write_text(&id, STY_FILE, OVERLAY_STY));
    ok(projects.write_text(
        &id,
        LAYOUT_TEX,
        "\\pzpagesize{1}{595.28}{841.89}\n\
         \\pzbox{s1.b1}{page=1, x=100.00, y=600.00, w=300.00, h=40.00, size=10.00}\n",
    ));
    ok(projects.write_text(
        &id,
        "main.tex",
        "\\documentclass{article}\n\\usepackage{paperz-overlay}\n\\input{paperz-layout}\n\
         \\begin{document}\n\\begin{pztext}{s1.b1}\nA translation set over the page.\n\\end{pztext}\n\
         \\pzpages\n\\end{document}\n",
    ));
    ok(compile_project(&projects, &tex, &id, Duration::from_secs(300)).await);
    // The first line stands on the baseline at 600 bp from the bottom of the page.
    let back = ok(sync_to_source(&projects, &tex, &id, 1, 150.0, 841.89 - 603.0).await)
        .unwrap_or_else(|| panic!("no source place"));
    assert_eq!(back.file, "main.tex");
    assert!((5..=7).contains(&back.line), "{back:?}");
}
