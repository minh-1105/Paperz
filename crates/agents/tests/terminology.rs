use paperz_agents::TranslatorError;
use paperz_agents::terminology::{MAX_TERMS, Terminology, TerminologyConfig, TerminologyOutcome};
use paperz_core::glossary::GlossaryTerm;
use paperz_core::glossary::storage::TermInput;
use paperz_llm::{LlmError, MockProvider};

const TEXT: &str =
    "Self-attention relates positions ⟦M1⟧.\n\nWe apply layer normalization and BLEU.";

async fn try_suggest(mock: &MockProvider) -> Result<TerminologyOutcome, TranslatorError> {
    let glossary = [
        GlossaryTerm::translated("attention", "cơ chế chú ý"),
        GlossaryTerm::translated("dropout", "bỏ ngẫu nhiên"),
    ];
    Terminology::new(mock, TerminologyConfig::new("cheap-model"))
        .unwrap_or_else(|e| panic!("{e}"))
        .suggest("A Synthetic Paper", TEXT, &glossary)
        .await
}

async fn suggest(answers: &[&str]) -> (TerminologyOutcome, MockProvider) {
    let mock = MockProvider::with_texts(answers.iter().copied());
    let out = try_suggest(&mock).await.unwrap_or_else(|e| panic!("{e}"));
    (out, mock)
}

fn term(source: &str, target: &str) -> String {
    format!(r#"{{"source_term": "{source}", "target_term": "{target}"}}"#)
}

fn answer(terms: &[String]) -> String {
    format!(r#"{{"terms": [{}]}}"#, terms.join(","))
}

#[tokio::test]
async fn suggests_translated_and_english_terms() {
    let (out, _) = suggest(&[r#"{"terms": [
        {"source_term": " layer  normalization ", "target_term": "chuẩn hóa theo lớp", "note": "Kỹ thuật."},
        {"source_term": "BLEU", "target_term": null, "keep_english": true},
        {"source_term": "Self-attention", "target_term": "self-attention"}
    ]}"#])
    .await;
    assert_eq!(
        out.terms,
        Some(vec![
            TermInput {
                note: Some("Kỹ thuật.".into()),
                ..TermInput::translated("layer normalization", "chuẩn hóa theo lớp")
            },
            TermInput::keep_english("BLEU"),
            // "Translated" as itself means kept in English.
            TermInput::keep_english("Self-attention"),
        ])
    );
    assert_eq!(out.attempts, 1);
}

#[tokio::test]
async fn unusable_suggestions_are_dropped_one_by_one() {
    let (out, _) = suggest(&[&answer(&[
        // Not in the text, or not as a whole word: it could never be used.
        term("beam search", "tìm kiếm chùm"),
        term("norm", "chuẩn"),
        // Already in the glossary.
        term("Attention", "sự chú ý"),
        // No translation, a placeholder, nothing, the same term twice.
        term("positions", " "),
        term("⟦M1⟧", "x"),
        term("layer", "lớp ⟦M1⟧"),
        term("", "x"),
        term("BLEU", "điểm BLEU"),
        term("bleu", "BLEU khác"),
    ])])
    .await;
    assert_eq!(
        out.terms,
        Some(vec![TermInput::translated("BLEU", "điểm BLEU")])
    );
}

#[tokio::test]
async fn one_answer_cannot_flood_the_glossary() {
    let words: Vec<String> = (0..MAX_TERMS + 5).map(|i| format!("word{i}")).collect();
    let terms: Vec<String> = words.iter().map(|w| term(w, "x")).collect();
    let mock = MockProvider::with_texts([answer(&terms)]);
    let out = Terminology::new(&mock, TerminologyConfig::new("m"))
        .unwrap_or_else(|e| panic!("{e}"))
        .suggest("T", &words.join(" "), &[])
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(out.terms.map(|t| t.len()), Some(MAX_TERMS));
}

#[tokio::test]
async fn paper_content_goes_only_into_the_user_message() {
    let (_, mock) = suggest(&[r#"{"terms": []}"#]).await;
    let request = &mock.requests()[0];
    assert_eq!(request.model, "cheap-model");
    assert!(!request.system.contains("relates positions"));
    let user = &request.messages[0].content;
    assert!(user.contains(&format!("<paper_text>\n{TEXT}\n</paper_text>")));
    assert!(user.contains("\"attention\" → \"cơ chế chú ý\""));
    assert!(!user.contains("first mention"));
    assert!(!user.contains("dropout"));
}

#[tokio::test]
async fn malformed_answers_are_retried_then_given_up() {
    let good = r#"{"terms": []}"#;
    for bad in [
        "no terms",
        r#"{"terms": "none"}"#,
        r#"{"terms": [{"term": "x"}]}"#,
    ] {
        let (out, mock) = suggest(&[bad, good]).await;
        assert_eq!(out.terms, Some(vec![]), "{bad}");
        assert_eq!(out.attempts, 2);
        assert_eq!(out.usage.input_tokens, 20);
        assert!(mock.requests()[1].messages[2].content.contains("JSON"));
    }
    let (out, _) = suggest(&["no", "no", "no"]).await;
    assert_eq!(out.terms, None);
    assert_eq!(out.attempts, 3);
}

#[tokio::test]
async fn provider_errors_are_returned() {
    let mock = MockProvider::new();
    assert!(matches!(
        try_suggest(&mock).await,
        Err(TranslatorError::Llm(LlmError::MockExhausted))
    ));
}
