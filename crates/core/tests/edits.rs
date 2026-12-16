//! Translations a person writes: saved as `origin = human` after a placeholder check, and
//! translations a re-import set aside, listed, dropped or reused on another block.

use paperz_core::edits::{self, AgentSave, AgentTranslation, HumanSave, HumanTranslation};
use paperz_core::library::{self, Library, LibraryError, MachineTranslation};
use paperz_core::placeholder::{PlaceholderAllocator, PlaceholderIssue};
use paperz_core::schema::{
    Block, Document, PlaceholderKind, Reference, SCHEMA_VERSION, Section, Source, SourceKind,
};
use paperz_core::translation::{TranslationMode, TranslationOrigin, TranslationStatus};

const DOC_ID: &str = "sha256:edits";

/// One section `s1`: the paragraphs, then an equation. In a paragraph `$x$` becomes inline
/// math and `{key}` a citation of `key`.
fn document(paragraphs: &[&str]) -> Document {
    let mut alloc = PlaceholderAllocator::new();
    let mut blocks: Vec<Block> = paragraphs
        .iter()
        .enumerate()
        .map(|(i, raw)| Block::Paragraph {
            id: format!("s1.b{}", i + 1),
            text: tokenize(raw, &mut alloc),
            page: None,
        })
        .collect();
    blocks.push(Block::Equation {
        id: format!("s1.b{}", paragraphs.len() + 1),
        latex: "E = mc^2".into(),
        page: None,
    });
    Document {
        schema_version: SCHEMA_VERSION,
        doc_id: DOC_ID.into(),
        source: Source {
            kind: SourceKind::ArxivLatex,
            reference: "2401.00002".into(),
        },
        title: "Paper".into(),
        authors: vec![],
        sections: vec![Section {
            id: "s1".into(),
            heading: "Intro".into(),
            level: 1,
            blocks,
        }],
        placeholders: alloc.into_placeholders(),
        references: vec![Reference {
            key: "vaswani".into(),
            text: "Attention is all you need.".into(),
        }],
    }
}

fn tokenize(raw: &str, alloc: &mut PlaceholderAllocator) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find(['$', '{']) {
        out.push_str(&rest[..i]);
        let (close, kind) = if rest[i..].starts_with('$') {
            ('$', PlaceholderKind::MathInline)
        } else {
            ('}', PlaceholderKind::Citation)
        };
        let body = &rest[i + 1..];
        let end = body
            .find(close)
            .unwrap_or_else(|| panic!("unclosed {close} in {raw:?}"));
        let value = match kind {
            PlaceholderKind::Citation => format!("\\cite{{{}}}", &body[..end]),
            _ => body[..end].to_owned(),
        };
        out.push_str(&alloc.insert(kind, &value));
        rest = &body[end + 1..];
    }
    out.push_str(rest);
    out
}

struct Fixture {
    _dir: tempfile::TempDir,
    library: Library,
}

impl Fixture {
    /// A library holding `document(paragraphs)`.
    async fn new(paragraphs: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let library = Library::open(dir.path())
            .await
            .unwrap_or_else(|e| panic!("open: {e}"));
        let f = Self { _dir: dir, library };
        f.import(paragraphs).await;
        f
    }

    async fn import(&self, paragraphs: &[&str]) {
        self.library
            .save_document(&document(paragraphs))
            .await
            .unwrap_or_else(|e| panic!("import: {e}"));
    }

    async fn save(
        &self,
        block_id: &str,
        text: &str,
        replaces: Option<&str>,
        from_set_aside: Option<i64>,
    ) -> Result<HumanSave, LibraryError> {
        edits::save_human_translation(
            self.library.store(),
            &HumanTranslation {
                doc_id: DOC_ID,
                block_id,
                text,
                replaces,
                from_set_aside,
            },
        )
        .await
    }

    async fn saved(&self, block_id: &str, text: &str, replaces: Option<&str>) -> HumanSave {
        self.save(block_id, text, replaces, None)
            .await
            .unwrap_or_else(|e| panic!("save: {e}"))
    }

    async fn machine(&self, block_id: &str, text: &str) {
        library::save_machine_translation(
            self.library.store(),
            &MachineTranslation {
                doc_id: DOC_ID,
                block_id,
                text,
                model: "mock::m",
                prompt_version: "1",
                mode: TranslationMode::Draft,
                status: TranslationStatus::Ok,
            },
            false,
        )
        .await
        .unwrap_or_else(|e| panic!("machine: {e}"));
    }

    async fn current(&self, block_id: &str) -> Option<(String, TranslationOrigin)> {
        library::get_translation(self.library.store(), DOC_ID, block_id)
            .await
            .unwrap_or_else(|e| panic!("get: {e}"))
            .map(|t| (t.text, t.origin))
    }

    async fn revisions(&self, block_id: &str) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT text, origin FROM revisions WHERE doc_id = ? AND block_id = ? ORDER BY id",
        )
        .bind(DOC_ID)
        .bind(block_id)
        .fetch_all(self.library.store().pool())
        .await
        .unwrap_or_else(|e| panic!("revisions: {e}"))
    }

    async fn set_aside(&self) -> Vec<edits::SetAside> {
        self.library
            .set_aside(DOC_ID)
            .await
            .unwrap_or_else(|e| panic!("set_aside: {e}"))
    }
}

const SOURCE: &str = "Energy $E$ and {vaswani}.";
const GOOD: &str = "Năng lượng ⟦M1⟧ và ⟦C1⟧.";

#[tokio::test]
async fn saves_human_translation_with_revision() {
    let f = Fixture::new(&[SOURCE]).await;
    assert_eq!(f.saved("s1.b1", GOOD, None).await, HumanSave::Saved);
    let stored = library::get_translation(f.library.store(), DOC_ID, "s1.b1")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"))
        .unwrap_or_else(|| panic!("no translation"));
    assert_eq!(stored.text, GOOD);
    assert_eq!(stored.origin, TranslationOrigin::Human);
    assert_eq!(stored.status, TranslationStatus::Ok);
    assert_eq!(stored.mode, None);
    assert_eq!(stored.model, None);
    assert_eq!(
        f.revisions("s1.b1").await,
        vec![(GOOD.into(), "human".into())]
    );

    // Saving the same text again adds no revision.
    assert_eq!(f.saved("s1.b1", GOOD, Some(GOOD)).await, HumanSave::Saved);
    assert_eq!(f.revisions("s1.b1").await.len(), 1);
}

#[tokio::test]
async fn saves_a_heading_translation() {
    let f = Fixture::new(&[SOURCE]).await;
    assert_eq!(f.saved("s1.h", "Mở đầu", None).await, HumanSave::Saved);
    assert_eq!(
        f.current("s1.h").await,
        Some(("Mở đầu".into(), TranslationOrigin::Human))
    );
}

#[tokio::test]
async fn rejects_dropped_duplicated_translated_and_altered_placeholders() {
    let f = Fixture::new(&[SOURCE]).await;
    let cases = [
        ("Năng lượng và ⟦C1⟧.", "missing"),
        ("Năng lượng ⟦M1⟧ ⟦M1⟧ và ⟦C1⟧.", "duplicated"),
        ("Năng lượng ⟦M1⟧ và ⟦Mười⟧ ⟦C1⟧.", "malformed"),
        ("Năng lượng [[M1]] và ⟦C1⟧.", "altered"),
    ];
    for (text, kind) in cases {
        match f.saved("s1.b1", text, None).await {
            HumanSave::Rejected { issues } => {
                let kinds: Vec<String> = issues
                    .iter()
                    .map(|i| {
                        serde_json::to_value(i).unwrap_or_default()["kind"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned()
                    })
                    .collect();
                assert!(kinds.contains(&kind.to_owned()), "{text:?}: {kinds:?}");
            }
            other => panic!("{text:?}: expected rejected, got {other:?}"),
        }
    }
    assert_eq!(f.current("s1.b1").await, None);
    assert!(f.revisions("s1.b1").await.is_empty());
}

#[tokio::test]
async fn empty_text_is_refused() {
    let f = Fixture::new(&["Plain."]).await;
    assert_eq!(f.saved("s1.b1", "  \n ", None).await, HumanSave::Empty);
    assert_eq!(f.current("s1.b1").await, None);
}

#[tokio::test]
async fn kept_human_when_current_differs() {
    let f = Fixture::new(&["Plain."]).await;
    assert_eq!(f.saved("s1.b1", "A", None).await, HumanSave::Saved);
    let kept = HumanSave::KeptHuman {
        current: "A".into(),
    };
    assert_eq!(f.saved("s1.b1", "C", None).await, kept);
    assert_eq!(f.saved("s1.b1", "C", Some("B")).await, kept);
    assert_eq!(
        f.current("s1.b1").await,
        Some(("A".into(), TranslationOrigin::Human))
    );
    assert_eq!(f.saved("s1.b1", "C", Some("A")).await, HumanSave::Saved);
    assert_eq!(
        f.current("s1.b1").await,
        Some(("C".into(), TranslationOrigin::Human))
    );
}

#[tokio::test]
async fn human_save_replaces_machine_written_meanwhile() {
    let f = Fixture::new(&["Plain."]).await;
    f.machine("s1.b1", "Máy dịch.").await;
    assert_eq!(f.saved("s1.b1", "Người sửa.", None).await, HumanSave::Saved);
    assert_eq!(
        f.current("s1.b1").await,
        Some(("Người sửa.".into(), TranslationOrigin::Human))
    );
}

#[tokio::test]
async fn equation_is_not_translatable() {
    let f = Fixture::new(&["Plain."]).await;
    let err = f.save("s1.b2", "x", None, None).await;
    assert!(
        matches!(err, Err(LibraryError::NotTranslatable { .. })),
        "{err:?}"
    );
}

#[tokio::test]
async fn unknown_block_is_an_error() {
    let f = Fixture::new(&["Plain."]).await;
    let err = f.save("s9.b9", "x", None, None).await;
    assert!(
        matches!(err, Err(LibraryError::BlockNotFound { .. })),
        "{err:?}"
    );
}

#[tokio::test]
async fn set_aside_lists_and_drops() {
    let f = Fixture::new(&[SOURCE]).await;
    f.saved("s1.b1", GOOD, None).await;
    f.import(&["Energy $E$ and {vaswani} changed."]).await;

    let list = f.set_aside().await;
    assert_eq!(list.len(), 1);
    let entry = &list[0];
    assert_eq!(entry.block_id, "s1.b1");
    assert_eq!(entry.section_id.as_deref(), Some("s1"));
    assert_eq!(entry.source_text, "Energy ⟦M1⟧ and ⟦C1⟧.");
    assert_eq!(entry.translation.text, GOOD);
    assert_eq!(entry.translation.origin, TranslationOrigin::Human);
    assert_eq!(
        entry.placeholder_text.get("C1").map(String::as_str),
        Some("[1]")
    );
    assert!(entry.placeholders.contains_key("M1"));

    edits::drop_set_aside(f.library.store(), DOC_ID, entry.id)
        .await
        .unwrap_or_else(|e| panic!("drop: {e}"));
    assert!(f.set_aside().await.is_empty());
    // Dropping again is not an error.
    edits::drop_set_aside(f.library.store(), DOC_ID, entry.id)
        .await
        .unwrap_or_else(|e| panic!("drop again: {e}"));
}

#[tokio::test]
async fn set_aside_of_a_gone_block_has_no_section() {
    let f = Fixture::new(&["One.", "Two."]).await;
    f.saved("s1.b2", "Hai.", None).await;
    // s1.b2 is now the equation; the paragraph is gone.
    f.import(&["One."]).await;
    let list = f.set_aside().await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].block_id, "s1.b2");
    // The ID now holds the equation, which has no translation to receive it.
    assert_eq!(list[0].section_id, None);
}

#[tokio::test]
async fn reuse_draft_renumbers_and_drops_unknown() {
    let f = Fixture::new(&[SOURCE]).await;
    f.saved("s1.b1", "Năng lượng ⟦M1⟧ và ⟦C1⟧ ở đây.", None)
        .await;
    // `x` takes M1, so `E` becomes M2; no citation is left in the paper.
    f.import(&["Intro $x$.", "Energy $E$ changed."]).await;
    let list = f.set_aside().await;
    assert_eq!(list.len(), 1);

    let draft = f
        .library
        .reuse_draft(DOC_ID, list[0].id, "s1.b2")
        .await
        .unwrap_or_else(|e| panic!("draft: {e}"));
    assert_eq!(draft, "Năng lượng ⟦M2⟧ và ở đây.");

    // On a block without that math, the math goes too.
    let draft = f
        .library
        .reuse_draft(DOC_ID, list[0].id, "s1.b1")
        .await
        .unwrap_or_else(|e| panic!("draft: {e}"));
    assert_eq!(draft, "Năng lượng và ở đây.");
}

#[tokio::test]
async fn saving_from_set_aside_removes_it() {
    let f = Fixture::new(&[SOURCE]).await;
    f.saved("s1.b1", GOOD, None).await;
    f.import(&["Energy $E$ and {vaswani} changed."]).await;
    let id = f.set_aside().await[0].id;
    assert_eq!(
        f.save("s1.b1", GOOD, None, Some(id))
            .await
            .unwrap_or_else(|e| panic!("save: {e}")),
        HumanSave::Saved
    );
    assert!(f.set_aside().await.is_empty());
    assert_eq!(
        f.current("s1.b1").await,
        Some((GOOD.into(), TranslationOrigin::Human))
    );
}

#[tokio::test]
async fn a_refused_save_keeps_the_set_aside_entry() {
    let f = Fixture::new(&[SOURCE]).await;
    f.saved("s1.b1", GOOD, None).await;
    f.import(&["Energy $E$ and {vaswani} changed."]).await;
    let id = f.set_aside().await[0].id;
    let result = f.save("s1.b1", "no tokens", None, Some(id)).await;
    assert!(
        matches!(result, Ok(HumanSave::Rejected { .. })),
        "{result:?}"
    );
    assert_eq!(f.set_aside().await.len(), 1);
}

#[tokio::test]
async fn reuse_of_missing_set_aside_writes_nothing() {
    let f = Fixture::new(&[SOURCE]).await;
    let result = f.save("s1.b1", GOOD, None, Some(42)).await;
    assert!(
        matches!(result, Err(LibraryError::SetAsideNotFound { id: 42, .. })),
        "{result:?}"
    );
    assert_eq!(f.current("s1.b1").await, None);
    let draft = f.library.reuse_draft(DOC_ID, 42, "s1.b1").await;
    assert!(
        matches!(draft, Err(LibraryError::SetAsideNotFound { .. })),
        "{draft:?}"
    );
}

#[test]
fn issues_have_a_json_schema() {
    let schema = schemars::schema_for!(PlaceholderIssue);
    let text = serde_json::to_string(&schema).unwrap_or_default();
    assert!(
        text.contains("missing") && text.contains("malformed"),
        "{text}"
    );
}

// ---------------------------------------------------------------------------
// Agent translations
// ---------------------------------------------------------------------------

impl Fixture {
    async fn agent(&self, block_id: &str, text: &str, replace_machine: bool) -> AgentSave {
        self.agent_result(block_id, text, replace_machine)
            .await
            .unwrap_or_else(|e| panic!("agent: {e}"))
    }

    async fn agent_result(
        &self,
        block_id: &str,
        text: &str,
        replace_machine: bool,
    ) -> Result<AgentSave, LibraryError> {
        edits::save_agent_translation(
            self.library.store(),
            &AgentTranslation {
                doc_id: DOC_ID,
                block_id,
                text,
                model: "mcp:test-agent",
                replace_machine,
            },
        )
        .await
    }
}

#[tokio::test]
async fn saves_agent_translation_as_machine_with_its_name() {
    let f = Fixture::new(&[SOURCE]).await;
    assert_eq!(f.agent("s1.b1", GOOD, false).await, AgentSave::Saved);
    let stored = library::get_translation(f.library.store(), DOC_ID, "s1.b1")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"))
        .unwrap_or_else(|| panic!("no translation"));
    assert_eq!(stored.text, GOOD);
    assert_eq!(stored.origin, TranslationOrigin::Machine);
    assert_eq!(stored.status, TranslationStatus::Ok);
    assert_eq!(stored.model.as_deref(), Some("mcp:test-agent"));
    assert_eq!(stored.mode, None);
    assert_eq!(stored.prompt_version, None);
    assert_eq!(
        f.revisions("s1.b1").await,
        vec![(GOOD.into(), "machine".into())]
    );
    assert_eq!(f.agent("s1.h", "Mở đầu", false).await, AgentSave::Saved);
}

#[tokio::test]
async fn agent_translation_rejects_dropped_duplicated_translated_and_altered_placeholders() {
    let f = Fixture::new(&[SOURCE]).await;
    let cases = [
        ("Năng lượng và ⟦C1⟧.", "missing"),
        ("Năng lượng ⟦M1⟧ ⟦M1⟧ và ⟦C1⟧.", "duplicated"),
        ("Năng lượng ⟦M1⟧ và ⟦Mười⟧ ⟦C1⟧.", "malformed"),
        ("Năng lượng [[M1]] và ⟦C1⟧.", "altered"),
    ];
    for (text, kind) in cases {
        match f.agent("s1.b1", text, false).await {
            AgentSave::Rejected { issues } => {
                let kinds: Vec<String> = issues
                    .iter()
                    .map(|i| {
                        serde_json::to_value(i).unwrap_or_default()["kind"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned()
                    })
                    .collect();
                assert!(kinds.contains(&kind.to_owned()), "{text:?}: {kinds:?}");
            }
            other => panic!("{text:?}: expected rejected, got {other:?}"),
        }
    }
    assert_eq!(f.current("s1.b1").await, None);
    assert!(f.revisions("s1.b1").await.is_empty());
}

#[tokio::test]
async fn agent_translation_never_replaces_a_human_one() {
    let f = Fixture::new(&["Plain."]).await;
    assert_eq!(
        f.saved("s1.b1", "Người dịch.", None).await,
        HumanSave::Saved
    );
    assert_eq!(
        f.agent("s1.b1", "Máy dịch.", true).await,
        AgentSave::KeptHuman
    );
    assert_eq!(
        f.current("s1.b1").await,
        Some(("Người dịch.".into(), TranslationOrigin::Human))
    );
}

#[tokio::test]
async fn agent_translation_replaces_a_machine_one_only_when_asked() {
    let f = Fixture::new(&["Plain."]).await;
    f.machine("s1.b1", "Cũ.").await;
    assert_eq!(
        f.agent("s1.b1", "Mới.", false).await,
        AgentSave::KeptMachine
    );
    assert_eq!(
        f.current("s1.b1").await,
        Some(("Cũ.".into(), TranslationOrigin::Machine))
    );
    assert_eq!(f.agent("s1.b1", "Mới.", true).await, AgentSave::Saved);
    assert_eq!(
        f.current("s1.b1").await,
        Some(("Mới.".into(), TranslationOrigin::Machine))
    );
    // The same text again adds no revision.
    assert_eq!(f.agent("s1.b1", "Mới.", true).await, AgentSave::Saved);
    assert_eq!(f.revisions("s1.b1").await.len(), 2);
}

#[tokio::test]
async fn agent_translation_refuses_empty_text_equations_and_unknown_blocks() {
    let f = Fixture::new(&["Plain."]).await;
    assert_eq!(f.agent("s1.b1", " \n", false).await, AgentSave::Empty);
    assert!(matches!(
        f.agent_result("s1.b2", "E = mc^2", false).await,
        Err(LibraryError::NotTranslatable { .. })
    ));
    assert!(matches!(
        f.agent_result("s9.b1", "Gì đó.", false).await,
        Err(LibraryError::BlockNotFound { .. })
    ));
    assert_eq!(f.current("s1.b1").await, None);
}
