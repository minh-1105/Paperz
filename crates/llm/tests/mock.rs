use paperz_llm::{LlmError, LlmProvider, LlmRequest, Message, MockProvider};

fn request(text: &str) -> LlmRequest {
    LlmRequest {
        model: "m".into(),
        system: "sys".into(),
        messages: vec![Message::user(text)],
        max_tokens: None,
        temperature: None,
    }
}

#[tokio::test]
async fn returns_scripted_responses_in_order_and_records_requests() {
    let mock = MockProvider::with_texts(["one", "two"]);
    let a = mock.complete(&request("a")).await;
    let b = mock.complete(&request("b")).await;
    assert_eq!(a.map(|r| r.text), Ok("one".into()));
    assert_eq!(b.map(|r| r.text), Ok("two".into()));

    let seen: Vec<String> = mock
        .requests()
        .iter()
        .map(|r| r.messages[0].content.clone())
        .collect();
    assert_eq!(seen, ["a", "b"]);
    assert_eq!(mock.remaining(), 0);
}

#[tokio::test]
async fn fails_once_the_script_is_used_up() {
    let mock = MockProvider::new();
    assert_eq!(
        mock.complete(&request("a")).await,
        Err(LlmError::MockExhausted)
    );
}

#[tokio::test]
async fn returns_scripted_errors() {
    let mock = MockProvider::new();
    mock.push(Err(LlmError::RateLimited {
        provider: "mock".into(),
    }));
    // Also usable through a reference.
    let by_ref = &mock;
    assert!(matches!(
        by_ref.complete(&request("a")).await,
        Err(LlmError::RateLimited { .. })
    ));
}
