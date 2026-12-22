//! `GenaiProvider` against a fake local server. No real LLM is called, except by the
//! `#[ignore]`d test at the end.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use paperz_llm::testing::{FakeResponse, FakeServer};
use paperz_llm::{
    GenaiProvider, KeyStore, Keychain, LlmError, LlmProvider, LlmRequest, LlmResponse, Message,
    ModelRef, ProviderKind,
};
use serde_json::{Value, json};

const KEY: &str = "secret-key-123";
const PAPER: &str = "Attention is all you need";

fn request(model: &str) -> LlmRequest {
    LlmRequest {
        model: model.to_owned(),
        system: "Translate.".to_owned(),
        messages: vec![
            Message::user(PAPER),
            Message::assistant("first try"),
            Message::user("again"),
        ],
        max_tokens: None,
        temperature: None,
    }
}

fn provider(kind: ProviderKind, url: &str) -> GenaiProvider {
    let key = kind.needs_key().then(|| KEY.to_owned());
    GenaiProvider::new(kind, key, Some(url))
        .unwrap_or_else(|e| panic!("{e}"))
        .with_retry_delay(Duration::ZERO)
}

/// Sends one request to a server that answers with `responses`.
async fn run(
    kind: ProviderKind,
    model: &str,
    responses: Vec<FakeResponse>,
) -> (Result<LlmResponse, LlmError>, FakeServer) {
    let server = FakeServer::start(responses).await;
    let result = provider(kind, server.url()).complete(&request(model)).await;
    (result, server)
}

/// Checks the answer and returns the one request sent.
async fn succeeds(
    kind: ProviderKind,
    model: &str,
    answer: Value,
) -> paperz_llm::testing::FakeRequest {
    let (result, server) = run(kind, model, vec![FakeResponse::new(200, answer)]).await;
    let response = result.unwrap_or_else(|e| panic!("{kind}: {e}"));
    assert_eq!(response.text, "xin chào", "{kind}");
    assert_eq!(response.usage.input_tokens, 11, "{kind}");
    assert_eq!(response.usage.output_tokens, 7, "{kind}");
    assert!(!response.model.is_empty());
    let mut requests = server.requests();
    assert_eq!(requests.len(), 1, "{kind}");
    let request = requests.remove(0);
    let body = request.body.to_string();
    for text in ["Translate.", PAPER, "first try", "again"] {
        assert!(body.contains(text), "{kind}: {text} not in {body}");
    }
    request
}

#[tokio::test]
async fn anthropic_round_trip() {
    let answer = json!({
        "id": "m", "type": "message", "role": "assistant", "model": "claude-opus-5-5",
        "content": [{"type": "text", "text": "xin chào"}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 11, "output_tokens": 7}
    });
    let sent = succeeds(ProviderKind::Anthropic, "claude-opus-5-5", answer).await;
    assert_eq!(sent.path, "/messages");
    assert_eq!(sent.header("x-api-key"), Some(KEY));
    assert_eq!(sent.body["model"], "claude-opus-5-5");
}

#[tokio::test]
async fn openai_round_trips_over_both_protocols() {
    let answer = json!({
        "id": "c", "object": "chat.completion", "model": "gpt-4.1",
        "choices": [{"index": 0, "finish_reason": "stop",
            "message": {"role": "assistant", "content": "xin chào"}}],
        "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}
    });
    // A name `genai` does not know still goes to OpenAI, with the key.
    for model in ["gpt-4.1", "ft:my-model"] {
        let sent = succeeds(ProviderKind::OpenAi, model, answer.clone()).await;
        assert_eq!(sent.path, "/chat/completions");
        let bearer = format!("Bearer {KEY}");
        assert_eq!(sent.header("authorization"), Some(bearer.as_str()));
    }

    let answer = json!({
        "id": "r", "object": "response", "model": "gpt-6-sol", "status": "completed",
        "output": [{"type": "message", "role": "assistant", "status": "completed", "id": "m",
            "content": [{"type": "output_text", "text": "xin chào", "annotations": []}]}],
        "usage": {"input_tokens": 11, "output_tokens": 7, "total_tokens": 18}
    });
    let sent = succeeds(ProviderKind::OpenAi, "gpt-6-sol", answer).await;
    assert_eq!(sent.path, "/responses");
    assert_eq!(sent.body["store"], false);
}

#[tokio::test]
async fn gemini_round_trip() {
    let answer = json!({
        "candidates": [{"finishReason": "STOP",
            "content": {"role": "model", "parts": [{"text": "xin chào"}]}}],
        "usageMetadata": {"promptTokenCount": 11, "candidatesTokenCount": 7, "totalTokenCount": 18},
        "modelVersion": "gemini-3.8-flash"
    });
    let sent = succeeds(ProviderKind::Gemini, "gemini-3.8-flash", answer).await;
    assert_eq!(sent.path, "/models/gemini-3.8-flash:generateContent");
    assert_eq!(sent.header("x-goog-api-key"), Some(KEY));
}

#[tokio::test]
async fn ollama_round_trip_without_a_key() {
    let answer = FakeResponse::ollama("xin chào").body;
    // Also for a name that looks like another provider's.
    for model in ["gemma3:4b", "gpt-oss:20b", "claude-like"] {
        let sent = succeeds(ProviderKind::Ollama, model, answer.clone()).await;
        assert_eq!(sent.path, "/api/chat");
        assert_eq!(sent.header("authorization"), None);
        assert_eq!(sent.body["model"], model);
    }
}

#[tokio::test]
async fn temporary_failures_are_retried() {
    let busy = || FakeResponse::new(429, json!({"error": {"type": "rate_limit_error"}}));
    let responses = vec![
        busy().header("retry-after", "0"),
        FakeResponse::new(529, json!({"error": {"type": "overloaded_error"}})),
        FakeResponse::ollama("ok"),
    ];
    let (result, server) = run(ProviderKind::Ollama, "m", responses).await;
    assert_eq!(result.map(|r| r.text), Ok("ok".to_owned()));
    assert_eq!(server.requests().len(), 3);

    let (result, server) = run(
        ProviderKind::Anthropic,
        "m",
        (0..10).map(|_| busy()).collect(),
    )
    .await;
    let provider = "anthropic".to_owned();
    assert_eq!(result, Err(LlmError::RateLimited { provider }));
    assert_eq!(server.requests().len(), 9);

    let down = || FakeResponse::new(503, json!({"error": {"type": "overloaded_error"}}));
    let (result, server) = run(
        ProviderKind::Anthropic,
        "m",
        (0..10).map(|_| down()).collect(),
    )
    .await;
    assert!(
        matches!(result, Err(LlmError::Overloaded { .. })),
        "{result:?}"
    );
    assert_eq!(server.requests().len(), 4);
}

/// A Gemini quota answer, as Google sends it: `quota` is the `quotaId` of the limit hit.
fn gemini_quota(quota: &str, retry: Option<&str>) -> FakeResponse {
    let mut details = vec![json!({
        "@type": "type.googleapis.com/google.rpc.QuotaFailure",
        "violations": [{
            "quotaMetric": "generativelanguage.googleapis.com/generate_content_free_tier_requests",
            "quotaId": quota,
            "quotaValue": "15"
        }]
    })];
    if let Some(delay) = retry {
        details.push(json!({
            "@type": "type.googleapis.com/google.rpc.RetryInfo",
            "retryDelay": delay
        }));
    }
    FakeResponse::new(
        429,
        json!({"error": {"code": 429, "status": "RESOURCE_EXHAUSTED",
            "message": format!("quota exceeded for {PAPER}"), "details": details}}),
    )
}

#[tokio::test]
async fn a_per_minute_limit_waits_as_long_as_gemini_asks_and_says_so() {
    let minute = || {
        gemini_quota(
            "GenerateRequestsPerMinutePerProjectPerModel-FreeTier",
            Some("0.2s"),
        )
    };
    let server = FakeServer::start([minute(), minute(), FakeResponse::gemini("ok")]).await;
    let waits = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&waits);
    let provider = provider(ProviderKind::Gemini, server.url()).with_on_wait(Arc::new(
        move |wait: Duration| seen.lock().unwrap_or_else(|e| e.into_inner()).push(wait),
    ));
    let started = Instant::now();
    let result = provider.complete(&request("gemini-3.5-flash-lite")).await;
    assert_eq!(result.map(|r| r.text), Ok("ok".to_owned()));
    assert!(started.elapsed() >= Duration::from_millis(400));
    let waits = waits.lock().unwrap_or_else(|e| e.into_inner()).clone();
    assert_eq!(waits, vec![Duration::from_millis(200); 2]);
}

#[tokio::test]
async fn a_rate_limit_is_waited_out_more_often_than_other_failures() {
    let busy = || FakeResponse::new(429, json!({"error": {"type": "rate_limit_error"}}));
    let mut responses: Vec<FakeResponse> = (0..6).map(|_| busy()).collect();
    responses.push(FakeResponse::ollama("ok"));
    let (result, server) = run(ProviderKind::Ollama, "m", responses).await;
    assert_eq!(result.map(|r| r.text), Ok("ok".to_owned()));
    assert_eq!(server.requests().len(), 7);
}

#[tokio::test]
async fn a_daily_limit_stops_at_once() {
    for retry in [None, Some("30s")] {
        let daily = gemini_quota("GenerateRequestsPerDayPerProjectPerModel-FreeTier", retry);
        let (result, server) = run(ProviderKind::Gemini, "m", vec![daily]).await;
        let provider = "gemini".to_owned();
        assert_eq!(result, Err(LlmError::DailyLimit { provider }));
        assert_eq!(server.requests().len(), 1);
    }
}

#[tokio::test]
async fn a_wait_longer_than_a_few_minutes_is_not_waited() {
    let long = gemini_quota("SomeOtherLimit", Some("3600s"));
    let started = Instant::now();
    let (result, server) = run(ProviderKind::Gemini, "m", vec![long]).await;
    let provider = "gemini".to_owned();
    assert_eq!(result, Err(LlmError::RateLimited { provider }));
    assert_eq!(server.requests().len(), 1);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn permanent_failures_are_reported_once() {
    let gemini_bad_key = json!({"error": {"code": 400, "status": "INVALID_ARGUMENT",
        "details": [{"reason": "API_KEY_INVALID"}]}});
    let auth = |provider: &str| LlmError::Auth {
        provider: provider.to_owned(),
    };
    let cases = [
        (ProviderKind::Anthropic, 401, json!({}), auth("anthropic")),
        (ProviderKind::Gemini, 400, gemini_bad_key, auth("gemini")),
        (
            ProviderKind::Ollama,
            404,
            json!({"error": "model 'm' not found"}),
            LlmError::UnknownModel {
                provider: ProviderKind::Ollama,
                model: "m".to_owned(),
            },
        ),
        (
            ProviderKind::OpenAi,
            429,
            json!({"error": {"code": "insufficient_quota", "message": "pay"}}),
            LlmError::Request {
                provider: "openai".to_owned(),
                message: "HTTP 429 (insufficient_quota)".to_owned(),
            },
        ),
    ];
    for (kind, status, body, expected) in cases {
        let (result, server) = run(kind, "m", vec![FakeResponse::new(status, body)]).await;
        assert_eq!(result, Err(expected));
        assert_eq!(server.requests().len(), 1, "{kind}");
    }
}

#[tokio::test]
async fn errors_never_contain_the_key_or_the_paper() {
    let echo = format!("bad request: {PAPER} {KEY}");
    let bodies = [
        (400, json!({"error": {"type": echo, "message": echo}})),
        (400, json!({"error": echo})),
        (418, json!(echo)),
        // Not an answer in the provider's format.
        (200, json!({"unexpected": echo})),
    ];
    for (status, body) in bodies {
        for kind in ProviderKind::ALL {
            let responses = vec![FakeResponse::new(status, body.clone())];
            let (result, _server) = run(kind, "m", responses).await;
            let shown = match result {
                Err(e) => format!("{e} {e:?}"),
                // Some formats allow an empty answer; the Translator rejects it.
                Ok(r) => r.text,
            };
            assert!(!shown.contains(PAPER) && !shown.contains(KEY), "{shown}");
        }
    }
    let debug = format!("{:?}", provider(ProviderKind::OpenAi, "http://localhost/"));
    assert!(!debug.contains(KEY), "{debug}");
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let other = FakeServer::start([]).await;
    let redirect = FakeResponse::new(307, json!({})).header("location", other.url());
    let (result, _server) = run(ProviderKind::Anthropic, "m", vec![redirect]).await;
    assert!(result.is_err());
    assert!(other.requests().is_empty());
}

#[tokio::test]
async fn an_unreachable_server_is_named() {
    // Nothing listens on port 1.
    let provider = provider(ProviderKind::Ollama, "http://127.0.0.1:1");
    let error = provider.complete(&request("m")).await;
    let expected = LlmError::Unreachable {
        provider: ProviderKind::Ollama,
    };
    assert_eq!(error, Err(expected.clone()));
    assert!(expected.to_string().contains("is Ollama running?"));
}

#[test]
fn keys_and_urls_are_checked_up_front() {
    let missing = GenaiProvider::new(ProviderKind::Gemini, None, None).map(|_| ());
    assert_eq!(
        missing,
        Err(LlmError::MissingKey {
            provider: ProviderKind::Gemini
        })
    );
    let normal = paperz_llm::gateway::normalize_base_url;
    assert_eq!(normal("http://host:1/x"), Ok("http://host:1/x/".to_owned()));
    for bad in ["", "localhost:11434", "file:///etc", "http://h/?a=b"] {
        assert!(normal(bad).is_err(), "{bad}");
    }
}

#[tokio::test]
async fn an_overloaded_provider_is_named_as_such() {
    let full = || FakeResponse::new(503, json!({"error": {"status": "UNAVAILABLE"}}));
    let responses = vec![full(), full(), full(), full()];
    let (result, server) = run(ProviderKind::Gemini, "m", responses).await;
    assert_eq!(
        result.map(|r| r.text),
        Err(LlmError::Overloaded {
            provider: "gemini".to_owned(),
            message: "HTTP 503 (UNAVAILABLE)".to_owned(),
        })
    );
    assert_eq!(server.requests().len(), 4);
}

#[tokio::test]
async fn a_check_asks_once_and_sends_nothing_of_a_paper() {
    let busy = FakeResponse::new(503, json!({"error": {"status": "UNAVAILABLE"}}));
    let server = FakeServer::start([busy, FakeResponse::ollama("OK")]).await;
    let failed = provider(ProviderKind::Gemini, server.url())
        .check("m")
        .await;
    assert!(
        matches!(failed, Err(LlmError::Overloaded { .. })),
        "{failed:?}"
    );
    assert_eq!(server.requests().len(), 1);
    let worked = provider(ProviderKind::Ollama, server.url())
        .check("m")
        .await;
    assert_eq!(worked, Ok(()));
}

#[tokio::test]
async fn models_are_listed_by_each_provider() {
    let ids = |names: [&str; 3]| json!({"data": names.map(|n| json!({"id": n}))});
    let gemini = json!({"models": [
        {"name": "models/gemini-3.1-flash-lite", "supportedGenerationMethods": ["generateContent"]},
        {"name": "models/gemini-3.5-flash-lite", "supportedGenerationMethods": ["generateContent"]},
        {"name": "models/gemini-3.5-flash-tts", "supportedGenerationMethods": ["generateContent"]},
        {"name": "models/other", "supportedGenerationMethods": ["embedContent"]},
    ]});
    let ollama = json!({"models": [{"name": "qwen3:8b"}]});
    let cases = [
        (
            ProviderKind::Anthropic,
            ids(["a-1", "a-2", "a-2"]),
            "/models?limit=1000",
            "x-api-key",
            vec!["a-2", "a-1"],
        ),
        (
            ProviderKind::OpenAi,
            ids(["gpt-4.1", "whisper-1", "gpt-6-sol"]),
            "/models",
            "authorization",
            vec!["gpt-6-sol", "gpt-4.1"],
        ),
        (
            ProviderKind::Gemini,
            gemini,
            "/models?pageSize=1000",
            "x-goog-api-key",
            vec!["gemini-3.5-flash-lite", "gemini-3.1-flash-lite"],
        ),
        (
            ProviderKind::Ollama,
            ollama,
            "/api/tags",
            "",
            vec!["qwen3:8b"],
        ),
    ];
    for (kind, body, path, key_header, expected) in cases {
        let server = FakeServer::start([FakeResponse::new(200, body)]).await;
        let models = provider(kind, server.url()).models().await;
        assert_eq!(
            models,
            Ok(expected.into_iter().map(str::to_owned).collect())
        );
        let sent = &server.requests()[0];
        assert_eq!(sent.path, path);
        if kind.needs_key() {
            assert!(sent.header(key_header).is_some_and(|v| v.contains(KEY)));
        }
    }
}

#[tokio::test]
async fn a_list_of_models_fails_like_a_request() {
    let bad_key = FakeResponse::new(401, json!({"error": {"message": KEY}}));
    let server = FakeServer::start([bad_key, FakeResponse::new(200, json!({}))]).await;
    let openai = provider(ProviderKind::OpenAi, server.url());
    let provider = "openai".to_owned();
    assert_eq!(openai.models().await, Err(LlmError::Auth { provider }));
    assert!(matches!(
        openai.models().await,
        Err(LlmError::Request { .. })
    ));
}

/// Calls a real model with the key from the keychain. Run by hand, e.g.
/// `PAPERZ_TEST_MODEL=anthropic::<model> cargo test -p paperz-llm --test gateway -- --ignored`
#[tokio::test]
#[ignore = "calls a real LLM"]
async fn real_model() {
    let model: ModelRef = std::env::var("PAPERZ_TEST_MODEL")
        .unwrap_or_else(|e| panic!("PAPERZ_TEST_MODEL: {e}"))
        .parse()
        .unwrap_or_else(|e| panic!("{e}"));
    let kind = model.provider();
    let key = if kind.needs_key() {
        Keychain.get(kind).unwrap_or_else(|e| panic!("{e}"))
    } else {
        None
    };
    let provider = GenaiProvider::new(kind, key, None).unwrap_or_else(|e| panic!("{e}"));
    let response = provider
        .complete(&request(model.name()))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!response.text.is_empty());
    assert!(response.usage.input_tokens > 0 && response.usage.output_tokens > 0);
    provider
        .check(model.name())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let models = provider.models().await.unwrap_or_else(|e| panic!("{e}"));
    assert!(models.iter().any(|m| m == model.name()));
}
