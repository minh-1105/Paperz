use std::future::Future;
use std::ops::AddAssign;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::model::ProviderKind;

/// Who wrote a message in a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

/// One turn of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

impl Message {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: content.into(),
        }
    }
}

/// A completion request.
///
/// `system` holds only trusted instructions. Paper content, which is untrusted,
/// goes in user messages, inside the delimiters the prompt defines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<Message>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
}

/// Token counts reported by the provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl AddAssign for Usage {
    fn add_assign(&mut self, rhs: Self) {
        self.input_tokens = self.input_tokens.saturating_add(rhs.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(rhs.output_tokens);
    }
}

/// A completion result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmResponse {
    pub text: String,
    /// The model that actually answered, as reported by the provider.
    pub model: String,
    pub usage: Usage,
}

/// Errors from an LLM backend.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LlmError {
    #[error("{provider}: request failed: {message}")]
    Request { provider: String, message: String },
    #[error("{provider}: rate limited")]
    RateLimited { provider: String },
    /// The key's quota for the day is used up; waiting minutes does not help.
    #[error("{provider}: the daily request limit of this key is used up")]
    DailyLimit { provider: String },
    #[error(
        "{provider} is overloaded right now ({message}): try again later, or choose another model"
    )]
    Overloaded { provider: String, message: String },
    #[error("{provider} did not answer in time: try again later, or choose another model")]
    NoAnswer { provider: String },
    #[error("{provider}: authentication failed")]
    Auth { provider: String },
    #[error("no API key is set for {provider}")]
    MissingKey { provider: ProviderKind },
    #[error("{provider} has no model {model:?}{}", if *.provider == ProviderKind::Ollama { " (get it with `ollama pull`)" } else { "" })]
    UnknownModel {
        provider: ProviderKind,
        model: String,
    },
    #[error("cannot connect to {provider}{}", if *.provider == ProviderKind::Ollama { ": is Ollama running?" } else { "" })]
    Unreachable { provider: ProviderKind },
    #[error("{0:?} is not a valid http(s) base URL")]
    InvalidBaseUrl(String),
    #[error("mock provider has no scripted response left")]
    MockExhausted,
}

/// An LLM backend. Implementations must be cheap to share across tasks.
pub trait LlmProvider: Send + Sync {
    /// Short provider name for logs and usage records, e.g. `anthropic`.
    fn name(&self) -> &str;

    /// Sends one completion request.
    fn complete(
        &self,
        request: &LlmRequest,
    ) -> impl Future<Output = Result<LlmResponse, LlmError>> + Send;
}

impl<T: LlmProvider> LlmProvider for &T {
    fn name(&self) -> &str {
        (**self).name()
    }

    fn complete(
        &self,
        request: &LlmRequest,
    ) -> impl Future<Output = Result<LlmResponse, LlmError>> + Send {
        (**self).complete(request)
    }
}

impl<T: LlmProvider> LlmProvider for Arc<T> {
    fn name(&self) -> &str {
        (**self).name()
    }

    fn complete(
        &self,
        request: &LlmRequest,
    ) -> impl Future<Output = Result<LlmResponse, LlmError>> + Send {
        (**self).complete(request)
    }
}
