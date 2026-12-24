//! A paper's translations through an XLIFF file (`paperz_pipeline::xliff`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use paperz_core::edits::{HumanTranslation, save_human_translation};
use paperz_core::library::{self, Library, MachineTranslation};
use paperz_core::schema::{
    Block, Document, Placeholder, PlaceholderKind, SCHEMA_VERSION, Section, Source, SourceKind,
};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};
use paperz_pipeline::xliff::{ImportProblem, ImportXliffError, export_xliff, import_xliff};

const DOC_ID: &str = "sha256:paper";

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn paragraph(id: &str, text: &str) -> Block {
    Block::Paragraph {
        id: id.into(),
        text: text.into(),
        page: None,
    }
}

fn document() -> Document {
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "Attention".into(),
        authors: vec![],
        sections: vec![Section {
            id: "s1".into(),
            heading: "Introduction".into(),
            level: 1,
            blocks: vec![
                paragraph("s1.b1", "We study ⟦M1⟧."),
                paragraph("s1.b2", "It is fast."),
                paragraph("s1.b3", "It is small."),
                Block::Equation {
                    id: "s1.b4".into(),
                    latex: "x".into(),
                    page: None,
                },
            ],
        }],
        placeholders: BTreeMap::from([(
            "M1".to_owned(),
            Placeholder {
                kind: PlaceholderKind::MathInline,
                value: "x^2".into(),
            },
        )]),
        references: vec![],
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    library: Library,
}

impl Fixture {
    async fn new() -> Self {
        let dir = ok(tempfile::tempdir());
        let library = ok(Library::open(dir.path().join("library")).await);
        ok(library.save_document(&document()).await);
        for (block, text) in [
            ("s1.h", "Giới thiệu"),
            ("s1.b1", "Chúng tôi nghiên cứu ⟦M1⟧."),
        ] {
            let t = MachineTranslation {
                doc_id: DOC_ID,
                block_id: block,
                text,
                model: "mock::m",
                prompt_version: "1",
                mode: TranslationMode::Careful,
                status: TranslationStatus::Ok,
            };
            ok(library::save_machine_translation(library.store(), &t, false).await);
        }
        Fixture { dir, library }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("paper.xlf")
    }

    async fn export(&self) -> String {
        ok(export_xliff(&self.library, DOC_ID, &self.path()).await);
        ok(fs::read_to_string(self.path()))
    }

    /// The exported file with each `from` replaced by its `to`, written back.
    fn edit(&self, xml: &str, changes: &[(&str, &str)]) {
        let mut xml = xml.to_owned();
        for (from, to) in changes {
            assert!(xml.contains(from), "{from} in {xml}");
            xml = xml.replacen(from, to, 1);
        }
        ok(fs::write(self.path(), xml));
    }

    async fn text(&self, block: &str) -> Option<(String, TranslationOrigin)> {
        ok(library::get_translation(self.library.store(), DOC_ID, block).await)
            .map(|t| (t.text, t.origin))
    }
}

#[tokio::test]
async fn targets_changed_in_the_file_are_saved_as_your_translation() {
    let f = Fixture::new().await;
    let xml = f.export().await;
    assert!(!xml.contains("s1.b4"), "no equation: {xml}");
    f.edit(
        &xml,
        &[
            (
                "<target>Chúng tôi nghiên cứu <ph id=\"M1\"",
                "<target>Ta nghiên cứu <ph id=\"M1\"",
            ),
            (
                "<source>It is fast.</source>",
                "<source>It is fast.</source>\n          <target>Nó nhanh.</target>",
            ),
        ],
    );
    let none = BTreeSet::new();
    let read = ok(import_xliff(&f.library, DOC_ID, &f.path(), &none).await);
    assert_eq!(read.saved, ["s1.b1", "s1.b2"]);
    assert_eq!(read.unchanged, 1, "the heading");
    assert!(
        read.conflicts.is_empty() && read.rejected.is_empty(),
        "{read:?}"
    );
    assert_eq!(
        f.text("s1.b1").await,
        Some(("Ta nghiên cứu ⟦M1⟧.".into(), TranslationOrigin::Human))
    );
    assert_eq!(
        f.text("s1.b2").await,
        Some(("Nó nhanh.".into(), TranslationOrigin::Human))
    );
    // Read again, the same file changes nothing.
    let again = ok(import_xliff(&f.library, DOC_ID, &f.path(), &none).await);
    assert!(again.saved.is_empty(), "{again:?}");
    assert_eq!(again.unchanged, 3);
}

#[tokio::test]
async fn a_translation_you_changed_since_is_not_overwritten_unless_asked() {
    let f = Fixture::new().await;
    ok(save_human_translation(
        f.library.store(),
        &HumanTranslation {
            doc_id: DOC_ID,
            block_id: "s1.b2",
            text: "Nhanh.",
            replaces: None,
            from_set_aside: None,
        },
    )
    .await);
    let xml = f.export().await;
    // Changed in PaperZ after the export…
    ok(save_human_translation(
        f.library.store(),
        &HumanTranslation {
            doc_id: DOC_ID,
            block_id: "s1.b2",
            text: "Rất nhanh.",
            replaces: Some("Nhanh."),
            from_set_aside: None,
        },
    )
    .await);
    // …and in the file.
    f.edit(
        &xml,
        &[("<target>Nhanh.</target>", "<target>Nó nhanh.</target>")],
    );
    let none = BTreeSet::new();
    let read = ok(import_xliff(&f.library, DOC_ID, &f.path(), &none).await);
    assert!(read.saved.is_empty(), "{read:?}");
    assert_eq!(read.conflicts.len(), 1);
    assert_eq!(read.conflicts[0].current, "Rất nhanh.");
    assert_eq!(read.conflicts[0].edited, "Nó nhanh.");
    assert_eq!(
        f.text("s1.b2").await,
        Some(("Rất nhanh.".into(), TranslationOrigin::Human))
    );
    let asked = BTreeSet::from(["s1.b2".to_owned()]);
    let read = ok(import_xliff(&f.library, DOC_ID, &f.path(), &asked).await);
    assert_eq!(read.saved, ["s1.b2"]);
    assert_eq!(
        f.text("s1.b2").await,
        Some(("Nó nhanh.".into(), TranslationOrigin::Human))
    );
}

#[tokio::test]
async fn targets_that_break_the_paper_are_reported() {
    let f = Fixture::new().await;
    let xml = f.export().await;
    f.edit(
        &xml,
        &[
            // The formula taken out.
            (
                "<target>Chúng tôi nghiên cứu <ph id=\"M1\" dataRef=\"dM1\" type=\"other\" canCopy=\"no\" canDelete=\"no\"/>.</target>",
                "<target>Chúng tôi nghiên cứu.</target>",
            ),
            // A code the paper does not have.
            (
                "<source>It is fast.</source>",
                "<source>It is fast.</source><target>Nhanh <ph id=\"Z1\"/>.</target>",
            ),
            // An empty target, and a unit the paper does not have.
            (
                "<source>It is small.</source>",
                "<source>It is small.</source><target> </target></segment></unit>\
                 <unit id=\"s9.b1\"><segment><source>x</source><target>y</target>",
            ),
        ],
    );
    let none = BTreeSet::new();
    let read = ok(import_xliff(&f.library, DOC_ID, &f.path(), &none).await);
    assert!(read.saved.is_empty(), "{read:?}");
    let problems: Vec<(&str, &ImportProblem)> = read
        .rejected
        .iter()
        .map(|r| (r.id.as_str(), &r.problem))
        .collect();
    assert!(
        matches!(problems[0], ("s1.b1", ImportProblem::Placeholders { .. })),
        "{problems:?}"
    );
    assert!(
        matches!(problems[1], ("s1.b2", ImportProblem::Unreadable { .. })),
        "{problems:?}"
    );
    assert!(
        matches!(problems[2], ("s1.b3", ImportProblem::Empty)),
        "{problems:?}"
    );
    assert!(
        matches!(problems[3], ("s9.b1", ImportProblem::NotInPaper)),
        "{problems:?}"
    );
    assert_eq!(
        f.text("s1.b1").await,
        Some((
            "Chúng tôi nghiên cứu ⟦M1⟧.".into(),
            TranslationOrigin::Machine
        ))
    );
}

#[tokio::test]
async fn a_file_for_another_paper_is_refused() {
    let f = Fixture::new().await;
    let xml = f.export().await;
    f.edit(
        &xml,
        &[("original=\"sha256:paper\"", "original=\"sha256:other\"")],
    );
    let none = BTreeSet::new();
    let err = import_xliff(&f.library, DOC_ID, &f.path(), &none).await;
    assert!(matches!(err, Err(ImportXliffError::OtherPaper)), "{err:?}");
    ok(fs::write(f.path(), "<html/>"));
    let err = import_xliff(&f.library, DOC_ID, &f.path(), &none).await;
    assert!(matches!(err, Err(ImportXliffError::Xliff(_))), "{err:?}");
}
