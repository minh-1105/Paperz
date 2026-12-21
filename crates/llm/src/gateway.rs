//! The real LLM backend, over the `genai` crate. No other file uses `genai` types.
//!
//! `genai` errors can contain the request and response bodies, that is, paper text.
//! They are turned into [`LlmError`]s with our own wording and never displayed or logged.

use std::fmt;
use std::time::Duration;

use genai::adapter::AdapterKind;
use genai::chat::{ChatMessage, ChatOptions, ChatRequest, ChatResponse};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget, webc};
use reqwest::StatusCode;
use reqwest::header::HeaderMap;

use crate::model::ProviderKind;
use crate::provider::{LlmError, LlmProvider, LlmRequest, LlmResponse, Role, Usage};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Longer, because Ollama may first have to load the model.
const OLLAMA_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Retries after a temporary failure (rate limit, overload, server error).
const MAX_RETRIES: u32 = 3;
/// The wait before the first retry; it doubles each time.
const RETRY_DELAY: Duration = Duration::from_secs(2);
/// The longest wait a server can ask for.
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);

/// One provider: Anthropic, OpenAI, Gemini or Ollama.
///
/// There is deliberately no fallback to another provider: paper text only goes where
/// the user sent it.
pub struct GenaiProvider {
    kind: ProviderKind,
    key: Option<String>,
    base_url: Option<String>,
    client: Client,
    retry_delay: Duration,
}

impl fmt::Debug for GenaiProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GenaiProvider")
            .field("kind", &self.kind)
            .field("has_key", &self.key.is_some())
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// Checks a provider's base URL and makes it end in `/`.
pub fn normalize_base_url(url: &str) -> Result<String, LlmError> {
    let invalid = || LlmError::InvalidBaseUrl(url.to_owned());
    let parsed = reqwest::Url::parse(url.trim()).map_err(|_| invalid())?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.has_host()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(invalid());
    }
    let mut url = parsed.to_string();
    if !url.ends_with('/') {
        url.push('/');
    }
    Ok(url)
}

impl GenaiProvider {
    /// `base_url` replaces the provider's public address; for Ollama the default is
    /// `http://localhost:11434/`.
    pub fn new(
        kind: ProviderKind,
        key: Option<String>,
        base_url: Option<&str>,
    ) -> Result<Self, LlmError> {
        if kind.needs_key() && key.is_none() {
            return Err(LlmError::MissingKey { provider: kind });
        }
        let setup_failed = || LlmError::Request {
            provider: kind.to_string(),
            message: "cannot set up the HTTP client".to_owned(),
        };
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(match kind {
                ProviderKind::Ollama => OLLAMA_TIMEOUT,
                _ => TIMEOUT,
            })
            // A redirect could carry the key and the paper text to another host.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| setup_failed())?;
        let client = Client::builder().with_reqwest(http).build();
        Ok(Self {
            kind,
            key,
            base_url: base_url.map(normalize_base_url).transpose()?,
            client: client.map_err(|_| setup_failed())?,
            retry_delay: RETRY_DELAY,
        })
    }

    /// Changes the wait before the first retry.
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    pub fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn request_error(&self, message: impl Into<String>) -> LlmError {
        LlmError::Request {
            provider: self.kind.to_string(),
            message: message.into(),
        }
    }

    /// The address, key and protocol for `model`. Environment variables are not used.
    async fn target(&self, model: &str) -> Result<ServiceTarget, LlmError> {
        // Two providers have two protocols each, which `genai` picks by model name.
        // Its guess is used only for that, never to pick the provider.
        let guess = AdapterKind::from_model(model).ok();
        let adapter = match (self.kind, guess) {
            (ProviderKind::Anthropic, _) => AdapterKind::Anthropic,
            (ProviderKind::OpenAi, Some(AdapterKind::OpenAIResp)) => AdapterKind::OpenAIResp,
            (ProviderKind::OpenAi, _) => AdapterKind::OpenAI,
            (ProviderKind::Gemini, Some(AdapterKind::GeminiIx)) => AdapterKind::GeminiIx,
            (ProviderKind::Gemini, _) => AdapterKind::Gemini,
            (ProviderKind::Ollama, _) => AdapterKind::Ollama,
        };
        let mut target = self
            .client
            .resolve_service_target(ModelIden::new(adapter, model))
            .await
            .map_err(|_| self.request_error("cannot set up the request"))?;
        if let Some(url) = &self.base_url {
            target.endpoint = Endpoint::from_owned(url.as_str());
        }
        target.auth = match &self.key {
            Some(key) => AuthData::from_single(key.as_str()),
            None => AuthData::None,
        };
        Ok(target)
    }

    /// Our error for a failed call, and how long to wait if it is worth retrying.
    fn failure(
        &self,
        error: &genai::Error,
        model: &str,
        retry: u32,
    ) -> (LlmError, Option<Duration>) {
        let provider = self.kind.to_string();
        let web = match error {
            genai::Error::WebModelCall { webc_error, .. }
            | genai::Error::WebAdapterCall { webc_error, .. } => webc_error,
            _ => return (self.request_error("the answer could not be read"), None),
        };
        let (status, body, headers) = match web {
            webc::Error::ResponseFailedStatus {
                status,
                body,
                headers,
            } => (*status, body.as_str(), headers),
            webc::Error::Reqwest(e) if e.is_connect() => {
                return (
                    LlmError::Unreachable {
                        provider: self.kind,
                    },
                    None,
                );
            }
            webc::Error::Reqwest(e) if e.is_timeout() => {
                return (self.request_error("no answer in time"), None);
            }
            webc::Error::Reqwest(_) => {
                return (self.request_error("the connection failed"), None);
            }
            _ => return (self.request_error("the answer could not be read"), None),
        };

        let reason = reason(body);
        let described = match &reason {
            Some(reason) => format!("HTTP {} ({reason})", status.as_u16()),
            None => format!("HTTP {}", status.as_u16()),
        };
        // Gemini answers 400 for a bad key.
        let bad_key = matches!(status.as_u16(), 401 | 403)
            || (self.kind == ProviderKind::Gemini && body.contains("API_KEY_INVALID"));
        if bad_key {
            return (LlmError::Auth { provider }, None);
        }
        if status == StatusCode::NOT_FOUND {
            let model = model.to_owned();
            let provider = self.kind;
            return (LlmError::UnknownModel { provider, model }, None);
        }
        // Also a 429, but waiting does not help.
        if reason.as_deref() == Some("insufficient_quota") {
            return (self.request_error(described), None);
        }
        let temporary = matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504 | 529);
        let wait = temporary.then(|| {
            retry_after(headers)
                .unwrap_or_else(|| self.retry_delay.saturating_mul(1 << retry))
                .min(MAX_RETRY_DELAY)
        });
        let error = if status == StatusCode::TOO_MANY_REQUESTS {
            LlmError::RateLimited { provider }
        } else if matches!(status.as_u16(), 503 | 529) {
            LlmError::Overloaded {
                provider,
                message: described,
            }
        } else {
            self.request_error(described)
        };
        (error, wait)
    }
}

/// The provider's error code from an error body, e.g. `invalid_request_error`.
///
/// Only an identifier is accepted: the message next to it may quote the request.
fn reason(body: &str) -> Option<String> {
    let body: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = body.get("error")?;
    ["code", "type", "status"]
        .iter()
        .filter_map(|field| error.get(field)?.as_str())
        .find(|code| {
            (1..=64).contains(&code.len())
                && code
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
        .map(str::to_owned)
}

/// How long the server asked to wait. Dates are ignored.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let number = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse().ok();
    number("retry-after-ms")
        .map(Duration::from_millis)
        .or_else(|| number("retry-after").map(Duration::from_secs))
}

fn response(response: ChatResponse) -> LlmResponse {
    let tokens = |count: Option<i32>| count.and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
    LlmResponse {
        text: response.texts().concat(),
        model: response.provider_model_iden.model_name.to_string(),
        usage: Usage {
            input_tokens: tokens(response.usage.prompt_tokens),
            output_tokens: tokens(response.usage.completion_tokens),
        },
    }
}

impl LlmProvider for GenaiProvider {
    fn name(&self) -> &str {
        self.kind.as_str()
    }

    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse, LlmError> {
        let target = self.target(&request.model).await?;
        let messages = request.messages.iter().map(|m| match m.role {
            Role::User => ChatMessage::user(m.content.as_str()),
            Role::Assistant => ChatMessage::assistant(m.content.as_str()),
        });
        let chat = ChatRequest::new(messages.collect()).with_system(request.system.as_str());
        let options = ChatOptions {
            max_tokens: request.max_tokens,
            temperature: request.temperature.map(f64::from),
            ..ChatOptions::default()
        };

        let mut retry = 0;
        loop {
            let result = self
                .client
                .exec_chat(target.clone(), chat.clone(), Some(&options))
                .await;
            let (error, wait) = match result {
                Ok(answer) => return Ok(response(answer)),
                Err(e) => self.failure(&e, &request.model, retry),
            };
            match wait {
                Some(wait) if retry < MAX_RETRIES => {
                    retry += 1;
                    tracing::debug!(provider = %self.kind, retry, ?wait, "temporary LLM failure");
                    tokio::time::sleep(wait).await;
                }
                _ => return Err(error),
            }
        }
    }
}
