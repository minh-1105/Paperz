use paperz_core::checks::CheckIssue;
use paperz_core::edits;
use paperz_core::labels::LabelPlacement;
use paperz_core::library::{
    self, Library, LibraryError, MachineTranslation, SaveOutcome, UsageRecord,
};
use paperz_core::schema::{
    Block, Document, FigureLabel, LabelKind, SCHEMA_VERSION, Section, Source, SourceKind,
};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};

const DOC_ID: &str = "sha256:abc";

async fn open() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path().join("data"))
        .await
        .unwrap_or_else(|e| panic!("open library: {e}"));
    (dir, library)
}

fn document() -> Document {
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "Paper".into(),
        authors: vec!["A".into(), "B".into()],
        sections: vec![Section {
            id: "s1".into(),
            heading: "Intro".into(),
            level: 1,
            blocks: vec![
                Block::Paragraph {
                    id: "s1.b1".into(),
                    text: "One ⟦M1⟧.".into(),
                    page: None,
                },
                Block::Equation {
                    id: "s1.b2".into(),
                    latex: "x".into(),
                    page: None,
                },
                Block::Paragraph {
                    id: "s1.b3".into(),
                    text: "Two.".into(),
                    page: None,
                },
            ],
        }],
        placeholders: Default::default(),
        references: vec![],
    }
}

fn machine<'a>(
    block_id: &'a str,
    text: &'a str,
    status: TranslationStatus,
) -> MachineTranslation<'a> {
    MachineTranslation {
        doc_id: DOC_ID,
        block_id,
        text,
        model: "m",
        prompt_version: "1",
        mode: TranslationMode::Draft,
        status,
    }
}

async fn count(library: &Library, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(library.store().pool())
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

#[tokio::test]
async fn documents_roundtrip_through_disk_and_rows() {
    let (_dir, library) = open().await;
    let doc = document();
    library
        .save_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    let path = library
        .paths()
        .document(DOC_ID)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(path.ends_with("papers/sha256_abc/document.json"));
    assert!(path.exists());
    assert!(!path.with_extension("json.tmp").exists());

    let loaded = library
        .load_document(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("load: {e}"));
    assert_eq!(loaded, doc);
    // The heading row comes first, then the three blocks.
    let rows: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT block_id, block_type, position, source_text FROM blocks ORDER BY position",
    )
    .fetch_all(library.store().pool())
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let rows: Vec<(&str, &str, i64, Option<&str>)> = rows
        .iter()
        .map(|(id, kind, pos, text)| (id.as_str(), kind.as_str(), *pos, text.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("s1.h", "heading", 0, Some("Intro")),
            ("s1.b1", "paragraph", 1, Some("One ⟦M1⟧.")),
            ("s1.b2", "equation", 2, None),
            ("s1.b3", "paragraph", 3, Some("Two.")),
        ]
    );
}

#[tokio::test]
async fn figure_labels_are_rows_after_their_figure() {
    let (_dir, library) = open().await;
    let mut doc = document();
    let label = |n: u32, text: &str| FigureLabel {
        id: format!("s1.b4.l{n}"),
        text: text.into(),
        kind: LabelKind::Tikz,
        bbox: None,
        size: None,
        rotation: None,
        align: None,
    };
    doc.sections[0].blocks.push(Block::Figure {
        id: "s1.b4".into(),
        caption: Some("A diagram.".into()),
        asset: None,
        page: None,
        labels: vec![label(1, "Encoder"), label(2, "Decoder")],
    });
    library
        .save_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    let loaded = library
        .load_document(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("load: {e}"));
    assert_eq!(loaded, doc);
    let rows: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT block_id, block_type, position, source_text FROM blocks
         WHERE position >= 4 ORDER BY position",
    )
    .fetch_all(library.store().pool())
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let rows: Vec<(&str, &str, i64, Option<&str>)> = rows
        .iter()
        .map(|(id, kind, pos, text)| (id.as_str(), kind.as_str(), *pos, text.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("s1.b4", "figure", 4, Some("A diagram.")),
            ("s1.b4.l1", "figure_label", 5, Some("Encoder")),
            ("s1.b4.l2", "figure_label", 6, Some("Decoder")),
        ]
    );
}

/// `document()` with a figure `s1.b4` holding the drawing label "Encoder".
fn with_label() -> Document {
    let mut doc = document();
    doc.sections[0].blocks.push(Block::Figure {
        id: "s1.b4".into(),
        caption: Some("A diagram.".into()),
        asset: None,
        page: None,
        labels: vec![FigureLabel {
            id: "s1.b4.l1".into(),
            text: "Encoder".into(),
            kind: LabelKind::Tikz,
            bbox: None,
            size: None,
            rotation: None,
            align: None,
        }],
    });
    doc
}

async fn label_view(library: &Library) -> library::LabelView {
    let view = library.section_view(DOC_ID, "s1").await;
    let mut view = view.unwrap_or_else(|e| panic!("{e}"));
    view.blocks[3].labels.remove(0)
}

#[tokio::test]
async fn a_label_can_be_kept_and_translated_again() {
    let (_dir, library) = open_with(&with_label()).await;
    let store = library.store();
    let keep = |kept| async move {
        edits::set_label_kept(store, DOC_ID, "s1.b4.l1", kept)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    };
    assert_eq!(label_view(&library).await.placement, None);

    // Kept before it was ever translated: translating again leaves it untranslated.
    keep(true).await;
    let view = label_view(&library).await;
    assert_eq!(view.placement, Some(LabelPlacement::Kept));
    assert!(view.checks.is_empty(), "{:?}", view.checks);
    keep(false).await;
    assert_eq!(label_view(&library).await.translation, None);

    translate(&library, "s1.b4.l1", "Bộ mã hoá").await;
    keep(true).await;
    keep(true).await;
    keep(false).await;
    let view = label_view(&library).await;
    assert_eq!(view.placement, Some(LabelPlacement::Figure));
    let translation = view.translation.unwrap_or_else(|| panic!("no translation"));
    assert_eq!(translation.text, "Bộ mã hoá");
    assert_eq!(translation.origin, TranslationOrigin::Machine);

    // Only figure labels can be kept.
    for id in ["s1.b1", "s1.b4", "s1.h"] {
        let refused = edits::set_label_kept(store, DOC_ID, id, true).await;
        assert!(
            matches!(refused, Err(LibraryError::NotTranslatable { .. })),
            "{refused:?}"
        );
    }
}

#[tokio::test]
async fn untitled_sections_have_no_heading_row() {
    let (_dir, library) = open().await;
    let mut doc = document();
    doc.sections[0].heading = "  ".into();
    library
        .save_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        count(
            &library,
            "SELECT COUNT(*) FROM blocks WHERE block_type = 'heading'"
        )
        .await,
        0
    );
    let overview = library
        .paper_overview(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(overview.sections[0].translatable_blocks, 2);
}

#[tokio::test]
async fn unsafe_or_unknown_doc_ids_are_errors() {
    let (_dir, library) = open().await;
    assert!(matches!(
        library.load_document("../../etc").await,
        Err(LibraryError::InvalidDocId(_))
    ));
    assert!(matches!(
        library.load_document("sha256:missing").await,
        Err(LibraryError::PaperNotFound(_))
    ));
    let mut doc = document();
    doc.doc_id = "..\\x".into();
    assert!(matches!(
        library.save_document(&doc).await,
        Err(LibraryError::InvalidDocId(_))
    ));
    assert_eq!(count(&library, "SELECT COUNT(*) FROM papers").await, 0);
}

#[tokio::test]
async fn machine_translations_keep_history_and_respect_human_edits() {
    let (_dir, library) = open().await;
    library
        .save_document(&document())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let store = library.store();
    let save = |t: MachineTranslation<'static>, confirmed| async move {
        library::save_machine_translation(store, &t, confirmed)
            .await
            .unwrap_or_else(|e| panic!("save: {e}"))
    };

    assert_eq!(
        save(machine("s1.b1", "Một ⟦M1⟧.", TranslationStatus::Ok), false).await,
        SaveOutcome::Saved
    );
    // Same text again: no new revision.
    save(machine("s1.b1", "Một ⟦M1⟧.", TranslationStatus::Ok), false).await;
    assert_eq!(count(&library, "SELECT COUNT(*) FROM revisions").await, 1);

    // The user edits the translation.
    sqlx::query(
        "UPDATE translations SET text = 'Của tôi ⟦M1⟧.', origin = 'human' WHERE block_id = 's1.b1'",
    )
    .execute(store.pool())
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        save(machine("s1.b1", "Khác ⟦M1⟧.", TranslationStatus::Ok), false).await,
        SaveOutcome::KeptHuman
    );
    let kept = library::get_translation(store, DOC_ID, "s1.b1")
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("row"));
    assert_eq!(kept.origin, TranslationOrigin::Human);
    assert_eq!(kept.text, "Của tôi ⟦M1⟧.");

    assert_eq!(
        save(machine("s1.b1", "Khác ⟦M1⟧.", TranslationStatus::Ok), true).await,
        SaveOutcome::Saved
    );
    assert_eq!(count(&library, "SELECT COUNT(*) FROM revisions").await, 2);
}

#[tokio::test]
async fn listing_overview_and_section_view_show_progress() {
    let (_dir, library) = open().await;
    library
        .save_document(&document())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let store = library.store();
    library::save_machine_translation(
        store,
        &machine("s1.b1", "Một ⟦M1⟧.", TranslationStatus::Ok),
        false,
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    library::save_machine_translation(
        store,
        &machine("s1.b3", "Hai", TranslationStatus::NeedsReview),
        false,
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    library::record_usage(
        store,
        &UsageRecord {
            provider: "mock",
            model: "m",
            input_tokens: 3,
            output_tokens: 4,
            cost_usd: None,
            doc_id: Some(DOC_ID),
        },
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let papers = library::list_papers(store)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(papers.len(), 1);
    let paper = &papers[0];
    assert_eq!(paper.authors, ["A", "B"]);
    assert_eq!(paper.source_kind, "arxiv_latex");
    assert_eq!(
        (
            paper.translatable_blocks,
            paper.translated_blocks,
            paper.needs_review
        ),
        (3, 2, 1)
    );

    let overview = library
        .paper_overview(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(overview.sections.len(), 1);
    let s = &overview.sections[0];
    assert_eq!(
        (s.translatable_blocks, s.translated_blocks, s.needs_review),
        (3, 2, 1)
    );
    assert_eq!(s.heading_translation, None);

    library::save_machine_translation(
        store,
        &machine("s1.h", "Mở đầu", TranslationStatus::Ok),
        false,
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let overview = library
        .paper_overview(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let s = &overview.sections[0];
    assert_eq!((s.translatable_blocks, s.translated_blocks), (3, 3));
    assert_eq!(s.heading_translation.as_deref(), Some("Mở đầu"));

    let view = library
        .section_view(DOC_ID, "s1")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let translated: Vec<Option<&str>> = view
        .blocks
        .iter()
        .map(|b| b.translation.as_ref().map(|t| t.text.as_str()))
        .collect();
    assert_eq!(translated, [Some("Một ⟦M1⟧."), None, Some("Hai")]);
    assert_eq!(
        view.heading_translation.as_ref().map(|t| t.text.as_str()),
        Some("Mở đầu")
    );
    assert!(matches!(
        library.section_view(DOC_ID, "s9").await,
        Err(LibraryError::SectionNotFound { .. })
    ));
}

// ---------- views, files and search ----------

use paperz_core::export::ExportLanguage;
use paperz_core::schema::{Placeholder, PlaceholderKind};
use paperz_core::search;

fn math(value: &str) -> Placeholder {
    Placeholder {
        kind: PlaceholderKind::MathInline,
        value: value.into(),
    }
}

async fn open_with(doc: &Document) -> (tempfile::TempDir, Library) {
    let (dir, library) = open().await;
    library
        .save_document(doc)
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    (dir, library)
}

async fn translate(library: &Library, block_id: &str, text: &str) {
    library::save_machine_translation(
        library.store(),
        &machine(block_id, text, TranslationStatus::Ok),
        false,
    )
    .await
    .unwrap_or_else(|e| panic!("translate: {e}"));
}

#[tokio::test]
async fn a_section_view_has_only_the_placeholders_it_uses() {
    let mut doc = document();
    doc.placeholders.insert("M1".into(), math("x"));
    doc.placeholders.insert("M2".into(), math("y"));
    doc.placeholders.insert("M10".into(), math("z"));
    doc.sections[0].heading = "Intro ⟦M2⟧".into();
    let (_dir, library) = open_with(&doc).await;
    let view = library
        .section_view(DOC_ID, "s1")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let ids: Vec<&str> = view.placeholders.keys().map(String::as_str).collect();
    assert_eq!(ids, ["M1", "M2"]);
}

#[tokio::test]
async fn a_section_view_says_how_placeholders_read() {
    let mut doc = document();
    let placeholder = |kind, value: &str| Placeholder {
        kind,
        value: value.into(),
    };
    doc.references = vec![
        paperz_core::schema::Reference {
            key: "first".into(),
            text: "First.".into(),
        },
        paperz_core::schema::Reference {
            key: "second".into(),
            text: "Second.".into(),
        },
    ];
    doc.placeholders.insert("M1".into(), math("x^2"));
    let cite = placeholder(PlaceholderKind::Citation, r"\cite{second, first,gone}");
    doc.placeholders.insert("C1".into(), cite);
    let reference = placeholder(PlaceholderKind::Ref, r"\ref{sec:intro}");
    doc.placeholders.insert("R1".into(), reference);
    let code = placeholder(PlaceholderKind::CodeInline, r"fast\_attn");
    doc.placeholders.insert("K1".into(), code);
    doc.sections[0].blocks[2] = Block::Paragraph {
        id: "s1.b3".into(),
        text: "See ⟦C1⟧, ⟦R1⟧ and ⟦K1⟧.".into(),
        page: None,
    };
    let (_dir, library) = open_with(&doc).await;
    let view = library
        .section_view(DOC_ID, "s1")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let text: Vec<(&str, &str)> = view
        .placeholder_text
        .iter()
        .map(|(id, text)| (id.as_str(), text.as_str()))
        .collect();
    // Inline math has no plain form; an unknown key stays as written.
    assert_eq!(
        text,
        [
            ("C1", "[2, 1, gone]"),
            ("K1", "fast_attn"),
            ("R1", "[sec:intro]")
        ]
    );
}

#[tokio::test]
async fn exported_files_never_replace_a_different_file() {
    let (_dir, library) = open_with(&document()).await;
    let export = |language| library.export_markdown_file(DOC_ID, language);
    let first = export(ExportLanguage::Original)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(first.path.ends_with("papers/sha256_abc/paper.original.md"));
    let text = std::fs::read_to_string(&first.path).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.starts_with("# Paper\n"));

    // The same content again: the same file.
    let again = export(ExportLanguage::Original)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(again.path, first.path);

    // The user edited the file: it stays, the export gets a new name.
    std::fs::write(&first.path, "my edits").unwrap_or_else(|e| panic!("{e}"));
    let second = export(ExportLanguage::Original)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(second.path.ends_with("paper.original-2.md"));
    assert_eq!(
        std::fs::read_to_string(&first.path).ok().as_deref(),
        Some("my edits")
    );

    let translated = export(ExportLanguage::Translated)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(translated.path.ends_with("paper.translated.md"));
    assert_eq!(translated.untranslated, ["s1.h", "s1.b1", "s1.b3"]);
}

#[tokio::test]
async fn assets_are_located_with_their_media_type() {
    let (_dir, library) = open_with(&document()).await;
    let dir = library
        .paths()
        .assets_dir(DOC_ID)
        .unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(dir.join("fig")).unwrap_or_else(|e| panic!("{e}"));
    for name in ["a.pdf", "b.PNG", "c.eps"] {
        std::fs::write(dir.join("fig").join(name), b"x").unwrap_or_else(|e| panic!("{e}"));
    }
    for (asset, media_type) in [
        ("fig/a.pdf", "application/pdf"),
        ("fig/b.PNG", "image/png"),
        ("fig/c.eps", "application/postscript"),
    ] {
        let file = library
            .asset(DOC_ID, asset)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(file.media_type, media_type);
        assert!(file.path.is_file());
    }
    for asset in ["gone.png", "../document.json", "/etc/passwd", "fig"] {
        assert!(
            matches!(
                library.asset(DOC_ID, asset),
                Err(LibraryError::AssetNotFound { .. })
            ),
            "{asset}"
        );
    }
}

#[tokio::test]
async fn source_pdf_is_found_only_for_a_paper_read_from_a_pdf() {
    let (_dir, library) = open_with(&document()).await;
    let none = library.source_pdf(DOC_ID).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(none, None);

    let dir = library
        .paths()
        .source_dir(DOC_ID)
        .unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("source.pdf"), b"%PDF").unwrap_or_else(|e| panic!("{e}"));
    let found = library.source_pdf(DOC_ID).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found, Some(dir.join("source.pdf")));

    assert!(library.source_pdf("../escape").is_err());
}

#[tokio::test]
async fn search_matches_source_and_translation_ignoring_case() {
    let (_dir, library) = open_with(&document()).await;
    translate(&library, "s1.b1", "Độ chính xác ⟦M1⟧ rất cao.").await;
    let find = async |query: &str| {
        let found = search::search(library.store(), query, 10)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        found
            .hits
            .into_iter()
            .map(|h| (h.block_id, h.section_id))
            .collect::<Vec<_>>()
    };
    let hit = |block: &str| vec![(Some(block.to_owned()), Some("s1".to_owned()))];
    assert_eq!(find("độ CHÍNH").await, hit("s1.b1"));
    assert_eq!(find("two").await, hit("s1.b3"));
    assert_eq!(find("intro").await, hit("s1.h"));
    // Every word must occur; a title match has no block.
    assert_eq!(find("two intro").await, []);
    assert_eq!(find("paper").await, [(None, None)]);
    assert_eq!(find("  ").await, []);
    // LIKE wildcards are plain characters.
    assert_eq!(find("%").await, []);
}

#[tokio::test]
async fn search_hits_name_their_section() {
    let (_dir, library) = open_with(&document()).await;
    let heading = async |query: &str| {
        let found = search::search(library.store(), query, 10)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        found
            .hits
            .into_iter()
            .map(|h| h.section_heading)
            .collect::<Vec<_>>()
    };
    assert_eq!(heading("two").await, [Some("Intro".to_owned())]);
    assert_eq!(heading("paper").await, [None]);
}

#[tokio::test]
async fn search_limits_hits_and_shortens_text() {
    let mut doc = document();
    let long = format!("{} needle {}", "ă".repeat(400), "b".repeat(400));
    for (i, block) in doc.sections[0].blocks.iter_mut().enumerate() {
        if let Block::Paragraph { text, .. } = block {
            *text = format!("{i} {long}");
        }
    }
    let (_dir, library) = open_with(&doc).await;
    let found = search::search(library.store(), "needle", 1)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found.total, 2);
    assert_eq!(found.hits.len(), 1);
    let snippet = &found.hits[0].snippet;
    assert!(snippet.contains("needle"), "{snippet}");
    assert!(snippet.chars().count() <= 242);
    assert!(snippet.starts_with('…') && snippet.ends_with('…'));
}

#[tokio::test]
async fn a_section_view_carries_the_checks() {
    let mut doc = document();
    doc.sections[0].blocks[2] = Block::Paragraph {
        id: "s1.b3".into(),
        text: "Accuracy rose to 75.4 on the test set.".into(),
        page: None,
    };
    let (_dir, library) = open_with(&doc).await;
    for (block, text) in [
        ("s1.h", "Giới thiệu."),
        ("s1.b1", "Một ⟦M1⟧."),
        ("s1.b3", "Độ chính xác tăng lên 75,8 trên tập kiểm tra."),
    ] {
        library::save_machine_translation(
            library.store(),
            &machine(block, text, TranslationStatus::Ok),
            false,
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    }
    let view = library
        .section_view(DOC_ID, "s1")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(view.heading_checks, [CheckIssue::HeadingPeriod]);
    assert_eq!(view.blocks[0].checks, []);
    assert_eq!(view.blocks[1].checks, [], "an equation has no translation");
    assert_eq!(
        view.blocks[2].checks,
        [CheckIssue::Numbers {
            missing: vec!["75.4".into()],
            added: vec!["75.8".into()],
        }]
    );
}

/// Callers such as the MCP server's tools need `Send` futures. A lazy iterator with
/// nested closures held across an `.await` loses it (higher-ranked lifetimes), and the
/// error would otherwise only show up when building `mcp-server`.
#[allow(dead_code)]
fn library_futures_are_send(library: &Library, doc: &Document) {
    fn assert_send<T: Send>(_: T) {}
    assert_send(library.save_document(doc));
    assert_send(library.load_document(DOC_ID));
    assert_send(library.section_view(DOC_ID, "s1"));
    assert_send(edits::set_label_kept(library.store(), DOC_ID, "l", true));
}

#[tokio::test]
async fn remove_paper_deletes_its_rows_and_files_only() {
    let (_dir, library) = open().await;
    let mut other = document();
    other.doc_id = "sha256:other".into();
    for doc in [&document(), &other] {
        library
            .save_document(doc)
            .await
            .unwrap_or_else(|e| panic!("save: {e}"));
        library::save_machine_translation(
            library.store(),
            &MachineTranslation {
                doc_id: &doc.doc_id,
                ..machine("s1.b1", "Một ⟦M1⟧.", TranslationStatus::Ok)
            },
            false,
        )
        .await
        .unwrap_or_else(|e| panic!("translate: {e}"));
    }

    library
        .remove_paper(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("remove: {e}"));

    let left = library::list_papers(library.store())
        .await
        .unwrap_or_else(|e| panic!("list: {e}"));
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].doc_id, other.doc_id);
    assert_eq!(left[0].translated_blocks, 1);
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM translations")
        .fetch_one(library.store().pool())
        .await
        .unwrap_or_else(|e| panic!("count: {e}"));
    assert_eq!(rows, 1);
    let entries = std::fs::read_dir(library.paths().papers())
        .unwrap_or_else(|e| panic!("read dir: {e}"))
        .count();
    assert_eq!(entries, 1);
    assert!(!library.paths().root().join("removing-paper").exists());
    assert!(matches!(
        library.remove_paper(DOC_ID).await,
        Err(LibraryError::PaperNotFound(_))
    ));
    // It can be added again.
    library
        .save_document(&document())
        .await
        .unwrap_or_else(|e| panic!("save again: {e}"));
}

#[tokio::test]
async fn rename_paper_keeps_its_translations() {
    let (_dir, library) = open().await;
    library
        .save_document(&document())
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    let t = machine("s1.b1", "Một ⟦M1⟧.", TranslationStatus::Ok);
    library::save_machine_translation(library.store(), &t, false)
        .await
        .unwrap_or_else(|e| panic!("translate: {e}"));
    for title in [" Tên khác ", " "] {
        library
            .rename_paper(DOC_ID, title)
            .await
            .unwrap_or_else(|e| panic!("rename: {e}"));
    }
    let papers = library::list_papers(library.store())
        .await
        .unwrap_or_else(|e| panic!("list: {e}"));
    assert_eq!(papers[0].title, "Tên khác");
    assert_eq!(papers[0].translated_blocks, 1);
    let overview = library
        .paper_overview(DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("overview: {e}"));
    assert_eq!(overview.title, "Tên khác");
}
