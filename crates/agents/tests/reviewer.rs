use std::collections::BTreeSet;

use paperz_agents::reviewer::{IssueKind, ReviewOutcome, Reviewer, ReviewerConfig};
use paperz_agents::{TranslationContext, TranslatorError};
use paperz_core::glossary::GlossaryTerm;
use paperz_core::translation::TranslationStatus;
use paperz_llm::{LlmError, MockProvider, Role};

const SOURCE: &str = "We do not compute ⟦M1⟧ with attention.";
const TRANSLATION: &str = "Chúng tôi tính ⟦M1⟧ bằng sự chú ý.";
const FIXED: &str = "Chúng tôi không tính ⟦M1⟧ bằng cơ chế chú ý.";
const NO_ISSUES: &str = r#"{"issues": [], "corrected_translation": null}"#;

fn issues_with(corrected: &str) -> String {
    format!(
        r#"{{"issues": [
            {{"kind": "wrong_meaning", "explanation": "Thiếu phủ định."}},
            {{"kind": "wrong_term", "explanation": "Sai thuật ngữ."}}
        ], "corrected_translation": {corrected}}}"#
    )
}

fn fixed_answer() -> String {
    issues_with(&format!("\"{FIXED}\""))
}

async fn try_review(mock: &MockProvider) -> Result<ReviewOutcome, TranslatorError> {
    let glossary = [
        GlossaryTerm::translated("attention", "cơ chế chú ý"),
        GlossaryTerm::translated("dropout", "bỏ ngẫu nhiên"),
    ];
    let introduced = BTreeSet::from([glossary[0].key()]);
    let ctx = TranslationContext {
        paper_title: "A Synthetic Paper",
        abstract_text: None,
        section_heading: "Method",
        previous_paragraph: Some("Before."),
        glossary: &glossary,
        introduced_terms: &introduced,
    };
    Reviewer::new(mock, ReviewerConfig::new("strong-model"))
        .unwrap_or_else(|e| panic!("reviewer: {e}"))
        .review(SOURCE, TRANSLATION, &ctx)
        .await
}

async fn review(mock: &MockProvider) -> ReviewOutcome {
    try_review(mock).await.unwrap_or_else(|e| panic!("{e}"))
}

#[tokio::test]
async fn a_good_translation_is_approved_unchanged() {
    let mock = MockProvider::with_texts([NO_ISSUES]);
    let out = review(&mock).await;
    assert_eq!(out.status, TranslationStatus::Ok);
    assert_eq!(out.text, TRANSLATION);
    assert!(out.issues.is_empty());
    assert_eq!(out.attempts, 1);
    assert_eq!(out.model, "mock-model");
}

#[tokio::test]
async fn issues_come_with_the_corrected_translation() {
    let mock = MockProvider::with_texts([format!("```json\n{}\n```", fixed_answer())]);
    let out = review(&mock).await;
    assert_eq!(out.status, TranslationStatus::Ok);
    assert_eq!(out.text, FIXED);
    let kinds: Vec<IssueKind> = out.issues.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [IssueKind::WrongMeaning, IssueKind::WrongTerm]);
    assert_eq!(out.issues[0].explanation, "Thiếu phủ định.");
}

#[tokio::test]
async fn paper_content_goes_only_into_the_user_message() {
    let mock = MockProvider::with_texts([NO_ISSUES]);
    review(&mock).await;
    let request = &mock.requests()[0];
    assert_eq!(request.model, "strong-model");
    assert!(!request.system.contains(SOURCE));
    assert!(!request.system.contains(TRANSLATION));
    let user = &request.messages[0].content;
    assert!(user.contains(&format!("<source_text>\n{SOURCE}\n</source_text>")));
    assert!(user.contains(&format!("<translation>\n{TRANSLATION}\n</translation>")));
    // Only the terms that occur in the text.
    assert!(user.contains("\"attention\" → \"cơ chế chú ý\""));
    assert!(!user.contains("dropout"));
}

#[tokio::test]
async fn unusable_answers_are_sent_back_and_retried() {
    let same = issues_with(&format!("\"{TRANSLATION}\""));
    let cases = [
        ("Looks fine to me.".to_owned(), "not a JSON object"),
        (r#"{"issues": []"#.to_owned(), "not a JSON object"),
        (r#"{"issues": "none"}"#.to_owned(), "not valid JSON"),
        (
            r#"{"issues": [{"kind": "ugly", "explanation": "x"}], "corrected_translation": "y"}"#
                .to_owned(),
            "not valid JSON",
        ),
        (issues_with("null"), "no corrected_translation"),
        (issues_with("\"  \""), "no corrected_translation"),
        (same, "same as the translation"),
        // Placeholder dropped, duplicated, translated, with altered brackets.
        (issues_with("\"Không tính.\""), "⟦M1⟧"),
        (issues_with("\"Không tính ⟦M1⟧ ⟦M1⟧.\""), "⟦M1⟧"),
        (issues_with("\"Không tính ⟦Công thức 1⟧.\""), "⟦M1⟧"),
        (issues_with("\"Không tính [M1].\""), "⟦M1⟧"),
    ];
    for (bad, problem) in cases {
        let mock = MockProvider::with_texts([bad.clone(), fixed_answer()]);
        let out = review(&mock).await;
        assert_eq!(out.status, TranslationStatus::Ok, "{bad}");
        assert_eq!(out.text, FIXED, "{bad}");
        assert_eq!(out.attempts, 2, "{bad}");
        assert_eq!(out.usage.input_tokens, 20, "{bad}");
        assert!(out.problems.is_empty(), "{bad}");
        let retry = &mock.requests()[1].messages;
        assert_eq!(retry.len(), 3, "{bad}");
        assert_eq!(retry[1].role, Role::Assistant);
        assert!(retry[2].content.contains(problem), "{}", retry[2].content);
    }
}

#[tokio::test]
async fn without_a_usable_fix_the_translation_is_kept_for_a_person() {
    let mock = MockProvider::with_texts(vec![issues_with("\"Không tính.\""); 3]);
    let out = review(&mock).await;
    assert_eq!(out.status, TranslationStatus::NeedsReview);
    assert_eq!(out.text, TRANSLATION);
    assert_eq!(out.issues.len(), 2);
    assert_eq!(out.attempts, 3);
    assert!(!out.problems.is_empty());
}

#[tokio::test]
async fn a_review_that_never_parsed_is_not_an_approval() {
    let mock = MockProvider::with_texts(["ok", "ok", "ok"]);
    let out = review(&mock).await;
    assert_eq!(out.status, TranslationStatus::NeedsReview);
    assert_eq!(out.text, TRANSLATION);
    assert!(out.issues.is_empty());
}

#[tokio::test]
async fn provider_errors_are_returned() {
    let mock = MockProvider::new();
    mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    assert!(matches!(
        try_review(&mock).await,
        Err(TranslatorError::Llm(LlmError::RateLimited { .. }))
    ));
}

#[tokio::test]
async fn new_terms_come_with_the_review_and_only_usable_ones_are_kept() {
    let answer = r#"{"issues": [], "corrected_translation": null, "terms": [
        {"source_term": "compute", "target_term": "tính toán", "keep_english": false,
         "note": "Động từ."},
        {"source_term": "attention", "target_term": "cơ chế chú ý", "keep_english": false},
        {"source_term": "transformer", "target_term": null, "keep_english": true},
        {"source_term": "⟦M1⟧", "target_term": "x", "keep_english": false}
    ]}"#;
    let mock = MockProvider::with_texts([answer]);
    let out = review(&mock).await;
    assert_eq!(out.status, TranslationStatus::Ok);
    assert_eq!(out.text, TRANSLATION);
    // "attention" is in the glossary, "transformer" is not in the source, the token is no term.
    let sources: Vec<&str> = out.terms.iter().map(|t| t.source_term.as_str()).collect();
    assert_eq!(sources, ["compute"]);
    assert_eq!(out.terms[0].target_term.as_deref(), Some("tính toán"));
}

#[tokio::test]
async fn an_answer_without_terms_still_parses() {
    let mock = MockProvider::with_texts([NO_ISSUES]);
    assert!(review(&mock).await.terms.is_empty());
}

#[tokio::test]
async fn a_correction_that_is_the_english_source_is_rejected() {
    let mock = MockProvider::with_texts([issues_with(&format!("\"{SOURCE}\"")), fixed_answer()]);
    let out = review(&mock).await;
    assert_eq!(out.text, FIXED);
    assert_eq!(out.attempts, 2);
    let feedback = &mock.requests()[1].messages[2].content;
    assert!(feedback.contains("English source"), "{feedback}");
}
