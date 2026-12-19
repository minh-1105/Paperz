use paperz_agents::figure::parse_output;
use paperz_agents::{FigureContext, FigureTranslator, FigureTranslatorConfig};
use paperz_core::glossary::GlossaryTerm;
use paperz_core::schema::{FigureLabel, LabelKind};
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_llm::{LlmError, MockProvider, Role};

fn agent(mock: &MockProvider) -> FigureTranslator<&MockProvider> {
    FigureTranslator::new(
        mock,
        FigureTranslatorConfig::new("test-model", TranslationMode::Draft),
    )
    .unwrap_or_else(|e| panic!("agent: {e}"))
}

fn label(n: usize, text: &str) -> FigureLabel {
    FigureLabel {
        id: format!("s1.b2.l{n}"),
        text: text.into(),
        kind: LabelKind::Tikz,
        bbox: None,
        size: None,
        rotation: None,
        align: None,
    }
}

fn labels() -> Vec<FigureLabel> {
    vec![
        label(1, "Encoder"),
        label(2, "hidden state ⟦M1⟧"),
        label(3, "⟦M2⟧"),
    ]
}

fn glossary() -> Vec<GlossaryTerm> {
    vec![
        GlossaryTerm::translated("encoder", "bộ mã hoá"),
        GlossaryTerm::translated("dropout", "bỏ ngẫu nhiên"),
    ]
}

fn ctx(glossary: &[GlossaryTerm]) -> FigureContext<'_> {
    FigureContext {
        paper_title: "A Synthetic Paper",
        caption: Some("The model."),
        context: Some("Figure 1 shows the model."),
        glossary,
    }
}

const GOOD: &str = r#"{"labels": [
    {"id": "s1.b2.l1", "translation": "Bộ mã hoá"},
    {"id": "s1.b2.l2", "translation": "trạng thái ẩn ⟦M1⟧"}
]}"#;

fn texts(out: &paperz_agents::FigureOutcome) -> Vec<(TranslationStatus, Option<&str>)> {
    out.labels
        .iter()
        .map(|l| (l.status, l.text.as_deref()))
        .collect()
}

#[tokio::test]
async fn every_label_is_translated_in_one_request() {
    let mock = MockProvider::with_texts([GOOD]);
    let glossary = glossary();
    let out = agent(&mock)
        .translate_labels(&labels(), &ctx(&glossary))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.attempts, 1);
    assert_eq!(
        texts(&out),
        [
            (TranslationStatus::Ok, Some("Bộ mã hoá")),
            (TranslationStatus::Ok, Some("trạng thái ẩn ⟦M1⟧")),
            // Only a placeholder: kept, not sent.
            (TranslationStatus::Ok, Some("⟦M2⟧")),
        ]
    );
    assert_eq!(out.prompt_version, "1");

    let requests = mock.requests();
    assert_eq!(requests.len(), 1);
    let user = &requests[0].messages[0].content;
    assert!(
        user.contains(r#"{"id":"s1.b2.l1","text":"Encoder"}"#),
        "{user}"
    );
    assert!(!user.contains("s1.b2.l3"), "{user}");
    assert!(user.contains("<figure_caption>\nThe model.\n</figure_caption>"));
    assert!(user.contains("Figure 1 shows the model."));
    // Only the glossary terms in the labels, without the first-mention form.
    assert!(user.contains("\"encoder\" → \"bộ mã hoá\""), "{user}");
    assert!(!user.contains("dropout"));
    assert!(!user.contains("first mention"));
    assert_eq!(out.glossary_terms.len(), 1);
}

#[tokio::test]
async fn labels_without_words_need_no_request() {
    let mock = MockProvider::new();
    let out = agent(&mock)
        .translate_labels(&[label(1, "⟦M1⟧ 0.5")], &ctx(&[]))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.attempts, 0);
    assert_eq!(texts(&out), [(TranslationStatus::Ok, Some("⟦M1⟧ 0.5"))]);
    assert!(mock.requests().is_empty());
}

#[tokio::test]
async fn a_broken_placeholder_is_sent_back_and_fixed() {
    let bad = r#"{"labels": [
        {"id": "s1.b2.l1", "translation": "Bộ mã hoá"},
        {"id": "s1.b2.l2", "translation": "trạng thái ẩn"}
    ]}"#;
    let fixed = r#"{"labels": [
        {"id": "s1.b2.l1", "translation": "Bộ mã hoá khác"},
        {"id": "s1.b2.l2", "translation": "trạng thái ẩn ⟦M1⟧"}
    ]}"#;
    let mock = MockProvider::with_texts([bad, fixed]);
    let out = agent(&mock)
        .translate_labels(&labels(), &ctx(&[]))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.attempts, 2);
    // A label accepted in the first answer keeps that answer.
    assert_eq!(
        texts(&out)[..2],
        [
            (TranslationStatus::Ok, Some("Bộ mã hoá")),
            (TranslationStatus::Ok, Some("trạng thái ẩn ⟦M1⟧")),
        ]
    );
    let retry = &mock.requests()[1].messages;
    assert_eq!(retry.len(), 3);
    assert_eq!(retry[1].role, Role::Assistant);
    assert!(
        retry[2].content.contains("s1.b2.l2"),
        "{}",
        retry[2].content
    );
    assert!(retry[2].content.contains("M1"));
}

#[tokio::test]
async fn labels_that_never_pass_need_review_with_their_last_text() {
    let missing = r#"{"labels": [{"id": "s1.b2.l1", "translation": "Bộ mã hoá"},
        {"id": "s1.b2.l2", "translation": "trạng thái ẩn"}]}"#;
    let mock = MockProvider::with_texts([missing, "not json", missing]);
    let out = agent(&mock)
        .translate_labels(&labels(), &ctx(&[]))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.attempts, 3);
    assert_eq!(
        texts(&out)[..2],
        [
            (TranslationStatus::Ok, Some("Bộ mã hoá")),
            (TranslationStatus::NeedsReview, Some("trạng thái ẩn")),
        ]
    );
    assert!(!out.labels[1].problems.is_empty());
}

#[tokio::test]
async fn a_missing_label_is_asked_for_again() {
    let partial = r#"{"labels": [{"id": "s1.b2.l1", "translation": "Bộ mã hoá"}]}"#;
    let mock = MockProvider::with_texts([partial, GOOD]);
    let out = agent(&mock)
        .translate_labels(&labels(), &ctx(&[]))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.attempts, 2);
    assert!(out.labels.iter().all(|l| l.status == TranslationStatus::Ok));
    let feedback = &mock.requests()[1].messages[2].content;
    assert!(feedback.contains("\"s1.b2.l2\" is missing"), "{feedback}");
}

#[tokio::test]
async fn unknown_ids_are_ignored_when_every_label_passed() {
    let extra = r#"{"labels": [
        {"id": "s1.b2.l1", "translation": "Bộ mã hoá"},
        {"id": "s1.b2.l2", "translation": "trạng thái ẩn ⟦M1⟧"},
        {"id": "s9.b9.l9", "translation": "thêm"}
    ]}"#;
    let mock = MockProvider::with_texts([extra]);
    let out = agent(&mock)
        .translate_labels(&labels(), &ctx(&[]))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.attempts, 1);
    assert!(out.labels.iter().all(|l| l.status == TranslationStatus::Ok));
}

#[tokio::test]
async fn provider_errors_stop_the_agent() {
    let mock = MockProvider::new();
    mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    let result = agent(&mock).translate_labels(&labels(), &ctx(&[])).await;
    assert!(result.is_err());
}

#[test]
fn malformed_answers_are_rejected() {
    for raw in [
        "no json here",
        r#"{"labels": "Bộ mã hoá"}"#,
        r#"{"labels": [{"id": "a"}]}"#,
        r#"{"labels": [{"id": "a", "translation": "x", "note": "y"}]}"#,
        r#"{"translation": "x"}"#,
        r#"{"labels": [{"id": "a", "translation": "x"}, {"id": "a", "translation": "y"}]}"#,
    ] {
        assert!(parse_output(raw).is_err(), "{raw}");
    }
    let fenced = "```json\n{\"labels\": [{\"id\": \"a\", \"translation\": \"x\"}]}\n```";
    let parsed = parse_output(fenced).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(parsed.get("a").map(String::as_str), Some("x"));
}
