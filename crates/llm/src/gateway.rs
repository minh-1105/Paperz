//! The real LLM backend, over the `genai` crate. No other file uses `genai` types.
//!
//! `genai` errors can contain the request and response bodies, that is, paper text.
//! They are turned into [`LlmError`]s with our own wording and never displayed or logged.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use genai::adapter::AdapterKind;
use genai::chat::{ChatMessage, ChatOptions, ChatRequest, ChatResponse};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, ModelIden, ServiceTarget, webc};
use reqwest::StatusCode;
use reqwest::header::HeaderMap;

use crate::model::ProviderKind;
use crate::provider::{LlmError, LlmProvider, LlmRequest, LlmResponse, Message, Role, Usage};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Longer, because Ollama may first have to load the model.
const OLLAMA_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// How long [`GenaiProvider::check`] waits, and how long a list of models may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const OLLAMA_CHECK_TIMEOUT: Duration = Duration::from_secs(3 * 60);

/// Parts of the names of models that do not translate text (OpenAI and Gemini list them all).
const NOT_TEXT: [&str; 21] = [
    "antigravity",
    "audio",
    "babbage",
    "banana",
    "computer-use",
    "dall-e",
    "davinci",
    "deep-research",
    "embed",
    "genie",
    "image",
    "instruct",
    "-live",
    "lyria",
    "moderation",
    "realtime",
    "robotics",
    "sora",
    "transcribe",
    "tts",
    "whisper",
];

/// Retries after a temporary failure (overload, server error).
const MAX_RETRIES: u32 = 3;
/// Retries after a rate limit. Per-minute limits are common (Gemini's free tier), so the
/// waits must add up to more than a minute even when the server does not say how long.
const MAX_RATE_LIMIT_RETRIES: u32 = 8;
/// The wait before the first retry; it doubles each time.
const RETRY_DELAY: Duration = Duration::from_secs(2);
/// The longest wait of our own choosing.
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
/// The longest wait a server can ask for that is still waited; a longer one ends the call.
const MAX_ASKED_DELAY: Duration = Duration::from_secs(5 * 60);

/// Called before each wait between retries, with its length: the app shows a countdown.
pub type OnWait = Arc<dyn Fn(Duration) + Send + Sync>;

/// One provider: Anthropic, OpenAI, Gemini or Ollama.
///
/// There is deliberately no fallback to another provider: paper text only goes where
/// the user sent it.
pub struct GenaiProvider {
    kind: ProviderKind,
    key: Option<String>,
    base_url: Option<String>,
    client: Client,
    /// The client under `client`, for the lists of models.
    http: reqwest::Client,
    retry_delay: Duration,
    on_wait: Option<OnWait>,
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
        let client = Client::builder().with_reqwest(http.clone()).build();
        Ok(Self {
            kind,
            key,
            base_url: base_url.map(normalize_base_url).transpose()?,
            client: client.map_err(|_| setup_failed())?,
            http,
            retry_delay: RETRY_DELAY,
            on_wait: None,
        })
    }

    /// Changes the wait before the first retry.
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
    }

    /// Calls `on_wait` before each wait between retries.
    pub fn with_on_wait(mut self, on_wait: OnWait) -> Self {
        self.on_wait = Some(on_wait);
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
            webc::Error::Reqwest(e) => return (self.connection_failure(e), None),
            _ => return (self.request_error("the answer could not be read"), None),
        };
        self.status_failure(status, body, headers, model, retry)
    }

    /// Our error for a request that got no answer.
    fn connection_failure(&self, error: &reqwest::Error) -> LlmError {
        if error.is_connect() {
            LlmError::Unreachable {
                provider: self.kind,
            }
        } else if error.is_timeout() {
            self.no_answer()
        } else {
            self.request_error("the connection failed")
        }
    }

    fn no_answer(&self) -> LlmError {
        LlmError::NoAnswer {
            provider: self.kind.to_string(),
        }
    }

    /// Our error for an answer with a failed status, and how long to wait if it is worth
    /// retrying.
    fn status_failure(
        &self,
        status: StatusCode,
        body: &str,
        headers: &HeaderMap,
        model: &str,
        retry: u32,
    ) -> (LlmError, Option<Duration>) {
        let provider = self.kind.to_string();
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
        let rate_limited = status == StatusCode::TOO_MANY_REQUESTS;
        if rate_limited && daily_quota(body) {
            return (LlmError::DailyLimit { provider }, None);
        }
        let temporary = matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504 | 529);
        let wait = temporary
            .then(|| match retry_after(headers).or_else(|| retry_info(body)) {
                Some(asked) => (asked <= MAX_ASKED_DELAY).then_some(asked),
                None => Some(
                    self.retry_delay
                        .saturating_mul(1 << retry.min(16))
                        .min(MAX_RETRY_DELAY),
                ),
            })
            .flatten();
        let error = if rate_limited {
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

    /// Sends one request, again up to `retries` times after temporary failures; after a rate
    /// limit, up to [`MAX_RATE_LIMIT_RETRIES`] times if `retries` is not 0.
    async fn send(&self, request: &LlmRequest, retries: u32) -> Result<LlmResponse, LlmError> {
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
            let limit = match error {
                LlmError::RateLimited { .. } if retries > 0 => MAX_RATE_LIMIT_RETRIES,
                _ => retries,
            };
            match wait {
                Some(wait) if retry < limit => {
                    retry += 1;
                    tracing::debug!(provider = %self.kind, retry, ?wait, "temporary LLM failure");
                    if let Some(on_wait) = &self.on_wait {
                        on_wait(wait);
                    }
                    // A stopped translation drops this future, so the wait ends with it.
                    tokio::time::sleep(wait).await;
                }
                _ => return Err(error),
            }
        }
    }

    /// Asks `model` for one word, to see that the key, the name and the model work. Tries
    /// once and does not wait long: a model that is slow now would be slow to translate too.
    pub async fn check(&self, model: &str) -> Result<(), LlmError> {
        let request = LlmRequest {
            model: model.to_owned(),
            system: "You check a connection.".to_owned(),
            messages: vec![Message::user("Reply with the word OK.")],
            max_tokens: None,
            temperature: None,
        };
        let limit = match self.kind {
            ProviderKind::Ollama => OLLAMA_CHECK_TIMEOUT,
            _ => CHECK_TIMEOUT,
        };
        match tokio::time::timeout(limit, self.send(&request, 0)).await {
            Ok(answer) => answer.map(|_| ()),
            Err(_) => Err(self.no_answer()),
        }
    }

    /// The names of the provider's models that take text, newest versions first.
    pub async fn models(&self) -> Result<Vec<String>, LlmError> {
        // Only the address is used: the name does not matter.
        let target = self.target("models").await?;
        let base = target.endpoint.base_url();
        let key = self.key.as_deref().unwrap_or_default();
        let request = match self.kind {
            ProviderKind::Anthropic => self
                .http
                .get(format!("{base}models?limit=1000"))
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01"),
            ProviderKind::OpenAi => self.http.get(format!("{base}models")).bearer_auth(key),
            ProviderKind::Gemini => self
                .http
                .get(format!("{base}models?pageSize=1000"))
                .header("x-goog-api-key", key),
            ProviderKind::Ollama => self.http.get(format!("{base}api/tags")),
        };
        let answer = request
            .timeout(CHECK_TIMEOUT)
            .send()
            .await
            .map_err(|e| self.connection_failure(&e))?;
        let (status, headers) = (answer.status(), answer.headers().clone());
        let body = answer
            .text()
            .await
            .map_err(|e| self.connection_failure(&e))?;
        if !status.is_success() {
            return Err(self.status_failure(status, &body, &headers, "models", 0).0);
        }
        model_names(self.kind, &body)
            .ok_or_else(|| self.request_error("the answer could not be read"))
    }
}

/// The models in a provider's list that take text.
fn model_names(kind: ProviderKind, body: &str) -> Option<Vec<String>> {
    let body: serde_json::Value = serde_json::from_str(body).ok()?;
    let (list, name) = match kind {
        ProviderKind::Anthropic | ProviderKind::OpenAi => ("data", "id"),
        ProviderKind::Gemini | ProviderKind::Ollama => ("models", "name"),
    };
    let listed = body.get(list)?.as_array()?;
    let mut names: Vec<String> = listed
        .iter()
        .filter(|model| {
            // Only Gemini says what a model can do.
            model
                .get("supportedGenerationMethods")
                .and_then(|methods| methods.as_array())
                .is_none_or(|methods| methods.iter().any(|m| m == "generateContent"))
        })
        .filter_map(|model| model.get(name)?.as_str())
        .map(|name| name.strip_prefix("models/").unwrap_or(name))
        .filter(|name| kind == ProviderKind::Ollama || !NOT_TEXT.iter().any(|p| name.contains(p)))
        .map(str::to_owned)
        .collect();
    names.sort_unstable_by(|a, b| b.cmp(a));
    names.dedup();
    Some(names)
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

/// The `error.details` of a Google error body (`google.rpc.Status`).
fn google_details(body: &str) -> Vec<serde_json::Value> {
    let body: Option<serde_json::Value> = serde_json::from_str(body).ok();
    body.as_ref()
        .and_then(|b| b.get("error")?.get("details")?.as_array().cloned())
        .unwrap_or_default()
}

/// Whether a Google 429 is for a quota per day, which resets only at midnight Pacific time.
/// Only the quota's ID is read, never the message, which may quote the request.
fn daily_quota(body: &str) -> bool {
    google_details(body)
        .iter()
        .filter_map(|detail| detail.get("violations")?.as_array())
        .flatten()
        .filter_map(|violation| violation.get("quotaId")?.as_str())
        .any(|quota| quota.contains("PerDay"))
}

/// The wait in a Google `RetryInfo`, written like `43s` or `0.5s`.
fn retry_info(body: &str) -> Option<Duration> {
    google_details(body).iter().find_map(|detail| {
        let delay = detail.get("retryDelay")?.as_str()?;
        let seconds: f64 = delay.strip_suffix('s')?.parse().ok()?;
        Duration::try_from_secs_f64(seconds).ok()
    })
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
        self.send(request, MAX_RETRIES).await
    }
}
