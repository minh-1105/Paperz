//! Re-importing a paper whose parse changed: block IDs are positions and
//! placeholder numbers run over the whole paper, so both can shift. Translations
//! must follow their text, never stay on an ID that now holds another text.

use std::collections::BTreeMap;

use paperz_core::library::{self, Library, MachineTranslation, StoredTranslation};
use paperz_core::placeholder::PlaceholderAllocator;
use paperz_core::schema::{
    Block, Document, PlaceholderKind, SCHEMA_VERSION, Section, Source, SourceKind,
};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};

const DOC_ID: &str = "sha256:abc";

/// One untitled section of paragraphs; `$x$` in a text becomes a math placeholder.
fn document(paragraphs: &[&str]) -> Document {
    let mut alloc = PlaceholderAllocator::new();
    let blocks = paragraphs
        .iter()
        .enumerate()
        .map(|(i, raw)| Block::Paragraph {
            id: format!("s1.b{}", i + 1),
            text: raw
                .split('$')
                .enumerate()
                .map(|(k, part)| match k % 2 {
                    0 => part.to_owned(),
                    _ => alloc.insert(PlaceholderKind::MathInline, part),
                })
                .collect(),
            page: None,
        })
        .collect();
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00001".into(),
        },
        title: "Paper".into(),
        authors: vec![],
        sections: vec![Section {
            id: "s1".into(),
            heading: String::new(),
            level: 1,
            blocks,
        }],
        placeholders: alloc.into_placeholders(),
        references: vec![],
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    library: Library,
}

impl Fixture {
    async fn new(paragraphs: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let library = Library::open(dir.path())
            .await
            .unwrap_or_else(|e| panic!("open: {e}"));
        let f = Self { _dir: dir, library };
        assert_eq!(f.import(paragraphs).await, (0, 0));
        f
    }

    /// Imports and returns how many translations were (moved, outdated).
    async fn import(&self, paragraphs: &[&str]) -> (usize, usize) {
        let carried = self
            .library
            .save_document(&document(paragraphs))
            .await
            .unwrap_or_else(|e| panic!("import: {e}"));
        (carried.moved, carried.outdated)
    }

    async fn translate(&self, block_id: &str, text: &str) {
        library::save_machine_translation(
            self.library.store(),
            &MachineTranslation {
                doc_id: DOC_ID,
                block_id,
                text,
                model: "m",
                prompt_version: "1",
                mode: TranslationMode::Draft,
                status: TranslationStatus::Ok,
            },
            false,
        )
        .await
        .unwrap_or_else(|e| panic!("translate: {e}"));
    }

    async fn make_human(&self, block_id: &str) {
        for table in ["translations", "revisions"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE {table} SET origin = 'human' WHERE block_id = ?"
            )))
            .bind(block_id)
            .execute(self.library.store().pool())
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        }
    }

    async fn translations(&self) -> BTreeMap<String, StoredTranslation> {
        library::translations_for_doc(self.library.store(), DOC_ID)
            .await
            .unwrap_or_else(|e| panic!("{e}"))
    }

    async fn texts(&self) -> Vec<(String, String)> {
        self.translations()
            .await
            .into_iter()
            .map(|(id, t)| (id, t.text))
            .collect()
    }

    async fn rows(&self, sql: &'static str) -> Vec<(String, String)> {
        sqlx::query_as(sql)
            .fetch_all(self.library.store().pool())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"))
    }
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

#[tokio::test]
async fn translations_follow_their_text_to_new_ids() {
    let f = Fixture::new(&["One.", "Two.", "Three."]).await;
    f.translate("s1.b1", "Một cũ.").await;
    f.translate("s1.b1", "Một.").await;
    f.translate("s1.b2", "Hai.").await;
    f.make_human("s1.b2").await;

    // A new first paragraph shifts every ID.
    assert_eq!(f.import(&["New.", "One.", "Two.", "Three."]).await, (2, 0));
    assert_eq!(
        f.texts().await,
        pairs(&[("s1.b2", "Một."), ("s1.b3", "Hai.")])
    );
    let human = f.translations().await.remove("s1.b3");
    assert_eq!(human.map(|t| t.origin), Some(TranslationOrigin::Human));
    // The history moves along, in order.
    assert_eq!(
        f.rows("SELECT block_id, text FROM revisions ORDER BY id")
            .await,
        pairs(&[("s1.b2", "Một cũ."), ("s1.b2", "Một."), ("s1.b3", "Hai.")])
    );
}

#[tokio::test]
async fn placeholders_are_renumbered_to_the_new_table() {
    let f = Fixture::new(&["See $a$.", "Take $a$ and $b$."]).await;
    f.translate("s1.b2", "Lấy ⟦M2⟧ và ⟦M1⟧.").await;

    // `$b$` now occurs first: M1 and M2 swap, the block keeps its ID and content.
    let swapped = ["See $b$.", "Take $a$ and $b$."];
    assert_eq!(f.import(&swapped).await, (0, 0));
    assert_eq!(f.texts().await, pairs(&[("s1.b2", "Lấy ⟦M1⟧ và ⟦M2⟧.")]));
    assert_eq!(
        f.rows("SELECT block_id, text FROM revisions").await,
        pairs(&[("s1.b2", "Lấy ⟦M1⟧ và ⟦M2⟧.")])
    );
}

#[tokio::test]
async fn the_same_tokens_for_other_content_are_another_text() {
    let f = Fixture::new(&["Let $a$."]).await;
    f.translate("s1.b1", "Cho ⟦M1⟧.").await;
    // Both sources read "Let ⟦M1⟧.", but M1 is something else now.
    assert_eq!(f.import(&["Let $b$."]).await, (0, 1));
    assert_eq!(f.texts().await, []);
}

#[tokio::test]
async fn outdated_translations_are_set_aside_not_lost() {
    let f = Fixture::new(&["Old $a$.", "Same.", "Gone."]).await;
    f.translate("s1.b1", "Cũ ⟦M1⟧.").await;
    f.make_human("s1.b1").await;
    f.translate("s1.b2", "Giống.").await;
    f.translate("s1.b3", "Mất.").await;

    // The first text was changed, the last removed.
    assert_eq!(f.import(&["Changed $c$.", "Same."]).await, (0, 2));
    assert_eq!(f.texts().await, pairs(&[("s1.b2", "Giống.")]));
    // The paper has no leftover rows that search or counts would see.
    let blocks = f.rows("SELECT block_id, source_text FROM blocks").await;
    assert_eq!(
        blocks,
        pairs(&[("s1.b1", "Changed ⟦M1⟧."), ("s1.b2", "Same.")])
    );

    let outdated = library::outdated_translations(f.library.store(), DOC_ID)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(outdated.len(), 2);
    let first = &outdated[0];
    assert_eq!(first.block_id, "s1.b1");
    assert_eq!(first.source_text, "Old ⟦M1⟧.");
    assert_eq!(first.translation.text, "Cũ ⟦M1⟧.");
    assert_eq!(first.translation.origin, TranslationOrigin::Human);
    // Its tokens can still be restored, and its history is there.
    assert_eq!(first.placeholders["M1"].value, "a");
    assert_eq!(first.revisions.len(), 1);
    assert_eq!(outdated[1].translation.text, "Mất.");
}

#[tokio::test]
async fn repeated_texts_keep_their_own_translations() {
    let f = Fixture::new(&["Encoder.", "x", "Encoder."]).await;
    f.translate("s1.b1", "Bộ mã hóa A.").await;
    f.translate("s1.b3", "Bộ mã hóa B.").await;
    assert_eq!(
        f.import(&["New.", "Encoder.", "x", "Encoder."]).await,
        (2, 0)
    );
    assert_eq!(
        f.texts().await,
        pairs(&[("s1.b2", "Bộ mã hóa A."), ("s1.b4", "Bộ mã hóa B.")])
    );
}

#[tokio::test]
async fn an_unchanged_reimport_changes_nothing_even_without_the_old_document() {
    let paragraphs = ["Let $a$.", "Two."];
    let f = Fixture::new(&paragraphs).await;
    f.translate("s1.b1", "Cho ⟦M1⟧.").await;
    let before = f.translations().await;
    assert_eq!(f.import(&paragraphs).await, (0, 0));
    let path = f
        .library
        .paths()
        .document(DOC_ID)
        .unwrap_or_else(|e| panic!("{e}"));
    std::fs::remove_file(path).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(f.import(&paragraphs).await, (0, 0));
    assert_eq!(f.translations().await, before);
}
