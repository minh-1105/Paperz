use std::collections::BTreeMap;

use paperz_core::export::{self, ExportLanguage, ExportOptions};
use paperz_core::latex::{DirSource, LatexMeta, parse_project};
use paperz_core::library::{self, Library, MachineTranslation, StoredTranslation};
use paperz_core::schema::{
    Block, Document, Placeholder, PlaceholderKind, Reference, SCHEMA_VERSION, Section, Source,
    SourceKind,
};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};

fn fixture() -> Document {
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/latex/synthetic-short"
    );
    let meta = LatexMeta {
        doc_id: "sha256:test".into(),
        source_ref: "0000.00000".into(),
    };
    parse_project(&DirSource::new(root), "main.tex", meta)
        .unwrap_or_else(|e| panic!("fixture: {e}"))
        .document
}

fn translation(
    text: &str,
    status: TranslationStatus,
    origin: TranslationOrigin,
) -> StoredTranslation {
    StoredTranslation {
        text: text.into(),
        origin,
        model: None,
        prompt_version: None,
        mode: None,
        status,
    }
}

fn ok(text: &str) -> StoredTranslation {
    translation(text, TranslationStatus::Ok, TranslationOrigin::Machine)
}

fn options(language: ExportLanguage) -> ExportOptions {
    ExportOptions {
        language,
        ..ExportOptions::default()
    }
}

fn placeholder(kind: PlaceholderKind, value: &str) -> Placeholder {
    Placeholder {
        kind,
        value: value.into(),
    }
}

/// A small paper exercising every block type and placeholder kind.
fn small() -> Document {
    let placeholders = BTreeMap::from([
        ("M1".into(), placeholder(PlaceholderKind::MathInline, "x^2")),
        (
            "C1".into(),
            placeholder(PlaceholderKind::Citation, "\\citep[p.~3]{b, zz}"),
        ),
        (
            "R1".into(),
            placeholder(PlaceholderKind::Ref, "\\ref{fig:a}"),
        ),
        (
            "U1".into(),
            placeholder(PlaceholderKind::Url, "https://x.org/a_b"),
        ),
        (
            "K1".into(),
            placeholder(PlaceholderKind::CodeInline, "a\\_b`c"),
        ),
    ]);
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: "sha256:small".into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "Small *Paper*".into(),
        authors: vec!["A_B".into(), "C".into()],
        sections: vec![
            Section {
                id: "s1".into(),
                heading: String::new(),
                level: 1,
                blocks: vec![Block::Paragraph {
                    id: "s1.b1".into(),
                    text: "Notice.".into(),
                    page: None,
                }],
            },
            Section {
                id: "s2".into(),
                heading: "Intro".into(),
                level: 2,
                blocks: vec![
                    Block::Paragraph {
                        id: "s2.b1".into(),
                        text: "# 1. Use ⟦M1⟧ ⟦C1⟧ (see ⟦R1⟧, ⟦U1⟧, ⟦K1⟧) at 5*3 [x] $2.".into(),
                        page: None,
                    },
                    Block::Equation {
                        id: "s2.b2".into(),
                        latex: "a = b".into(),
                        page: None,
                    },
                    Block::Code {
                        id: "s2.b3".into(),
                        lang: Some("python".into()),
                        text: "x = '```'".into(),
                        page: None,
                    },
                    Block::Figure {
                        id: "s2.b4".into(),
                        caption: Some("Plot of ⟦M1⟧.".into()),
                        asset: Some("fig/a b.png".into()),
                        page: None,
                        labels: Vec::new(),
                    },
                    Block::Table {
                        id: "s2.b5".into(),
                        markdown: "| a | ⟦M1⟧ |\n|---|---|\n| 1 | 2 |".into(),
                        caption: Some("Numbers.".into()),
                        page: None,
                        labels: Vec::new(),
                    },
                ],
            },
        ],
        placeholders,
        references: vec![
            Reference {
                key: "a".into(),
                text: "First.".into(),
            },
            Reference {
                key: "b".into(),
                text: "Second.".into(),
            },
        ],
    }
}

#[test]
fn original_export_restores_placeholders_and_escapes_text() {
    let out = export::markdown(
        &small(),
        &BTreeMap::new(),
        &options(ExportLanguage::Original),
    );
    assert!(out.untranslated.is_empty());
    let expected = r#"# Small \*Paper\*

A\_B, C

Notice.

### Intro

\# 1. Use $x^2$ \[2, zz\] (see \[fig:a\], <https://x.org/a_b>, ``a_b`c``) at 5\*3 \[x\] \$2.

$$
a = b
$$

````python
x = '```'
````

![Figure](<fig/a b.png>)

*Figure:* Plot of $x^2$.

*Table:* Numbers.

| a | $x^2$ |
|---|---|
| 1 | 2 |

## References

1. First.
2. Second.
"#;
    assert_eq!(out.markdown, expected);
}

#[test]
fn translated_export_uses_usable_translations_only() {
    let doc = small();
    let translations = BTreeMap::from([
        ("s2.h".to_owned(), ok("Mở đầu")),
        ("s2.b1".to_owned(), ok("Dùng ⟦M1⟧ ⟦C1⟧ ⟦R1⟧ ⟦U1⟧ ⟦K1⟧.")),
        // Damaged placeholder: falls back to the original.
        ("s2.b4".to_owned(), ok("Đồ thị ⟦M9⟧.")),
        // Needs review: not exported.
        (
            "s2.b5".to_owned(),
            translation(
                "Các số.",
                TranslationStatus::NeedsReview,
                TranslationOrigin::Machine,
            ),
        ),
        // A person's edit is exported even if it was flagged.
        (
            "s1.b1".to_owned(),
            translation(
                "Thông báo.",
                TranslationStatus::NeedsReview,
                TranslationOrigin::Human,
            ),
        ),
    ]);
    let mut opts = options(ExportLanguage::Translated);
    opts.labels.figure = "Hình".into();
    opts.labels.table = "Bảng".into();
    opts.labels.references = "Tài liệu tham khảo".into();
    opts.asset_prefix = "source/".into();
    let out = export::markdown(&doc, &translations, &opts);

    let md = &out.markdown;
    assert!(md.contains("\nThông báo.\n"));
    assert!(md.contains("\n### Mở đầu\n"));
    assert!(md.contains("\nDùng $x^2$ \\[2, zz\\] \\[fig:a\\] <https://x.org/a_b> ``a_b`c``.\n"));
    assert!(md.contains("\n![Hình](<source/fig/a b.png>)\n"));
    assert!(md.contains("\n*Hình:* Plot of $x^2$.\n"));
    assert!(md.contains("\n*Bảng:* Numbers.\n"));
    assert!(md.contains("\n## Tài liệu tham khảo\n"));
    assert_eq!(out.untranslated, ["s2.b4", "s2.b5"]);
}

#[test]
fn bilingual_export_quotes_the_original() {
    let doc = small();
    let translations = BTreeMap::from([
        ("s2.h".to_owned(), ok("Mở đầu")),
        ("s2.b4".to_owned(), ok("Đồ thị của ⟦M1⟧.")),
    ]);
    let out = export::markdown(&doc, &translations, &options(ExportLanguage::Bilingual));
    let md = &out.markdown;
    assert!(md.contains("\n### Mở đầu (Intro)\n"));
    assert!(md.contains("\n*Figure:* Đồ thị của $x^2$.\n\n> *Figure:* Plot of $x^2$.\n"));
    // Untranslated paragraphs appear once, unquoted.
    assert!(md.contains("\nNotice.\n"));
    assert!(!md.contains("> Notice."));
    assert_eq!(out.untranslated, ["s1.b1", "s2.b1", "s2.b5"]);
}

#[test]
fn fixture_exports_every_section() {
    let doc = fixture();
    let out = export::markdown(&doc, &BTreeMap::new(), &options(ExportLanguage::Original));
    let md = &out.markdown;
    assert!(md.starts_with("# FastAttn: Linear-Time Attention\n\nAda Example, Alan Sample\n"));
    for section in &doc.sections {
        assert!(md.contains(&format!("## {}\n", section.heading)) || section.level > 1);
    }
    assert!(md.contains("\n### Implementation\n"));
    assert!(md.contains("complexity $\\mathcal{O}(n)$ instead of $\\mathcal{O}(n^2)$ \\[1\\]."));
    assert!(!md.contains('⟦'));
}

#[tokio::test]
async fn library_exports_stored_translations() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("open: {e}"));
    let doc = fixture();
    library
        .save_document(&doc)
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
    library::save_machine_translation(
        library.store(),
        &MachineTranslation {
            doc_id: &doc.doc_id,
            block_id: "s2.h",
            text: "Giới thiệu",
            model: "m",
            prompt_version: "1",
            mode: TranslationMode::Draft,
            status: TranslationStatus::Ok,
        },
        false,
    )
    .await
    .unwrap_or_else(|e| panic!("translate: {e}"));
    let out = library
        .export_markdown(&doc.doc_id, &ExportOptions::default())
        .await
        .unwrap_or_else(|e| panic!("export: {e}"));
    assert!(out.markdown.contains("\n## Giới thiệu\n"));
    assert!(!out.untranslated.contains(&"s2.h".to_owned()));
    assert!(out.untranslated.contains(&"s2.b1".to_owned()));
}

#[test]
fn pdf_figures_are_links_because_markdown_cannot_show_them() {
    let mut doc = small();
    for section in &mut doc.sections {
        for block in &mut section.blocks {
            if let Block::Figure { asset, .. } = block {
                *asset = Some("fig/a.pdf".into());
            }
        }
    }
    let out = export::markdown(&doc, &BTreeMap::new(), &options(ExportLanguage::Original));
    assert!(out.markdown.contains("\n[Figure (a.pdf)](fig/a.pdf)\n"));
    assert!(!out.markdown.contains("!["));
}

#[test]
fn formatting_pairs_become_html_tags() {
    let mut doc = small();
    doc.placeholders
        .insert("F1".into(), placeholder(PlaceholderKind::Format, "bold"));
    doc.placeholders
        .insert("F2".into(), placeholder(PlaceholderKind::Format, "italic"));
    let translations = BTreeMap::from([(
        "s1.b1".to_owned(),
        ok("Một ⟦F1⟧ thông báo ⟦/F1⟧ ⟦F2⟧ngắn⟦/F2⟧."),
    )]);
    let out = export::markdown(&doc, &translations, &options(ExportLanguage::Translated));
    assert!(
        out.markdown
            .contains("\nMột <b> thông báo </b> <i>ngắn</i>.\n"),
        "{}",
        out.markdown
    );
}
