//! LLM gateway and prompt templates (architecture.md, section 6.2).
//!
//! - [`LlmProvider`]: the trait every backend implements. Tests use [`MockProvider`];
//!   unit tests never call a real LLM.
//! - [`GenaiProvider`]: Anthropic, OpenAI, Gemini and Ollama.
//! - [`ModelRef`]: `<provider>::<model>`; [`keys`]: API keys; [`prices`]: cost estimates;
//!   [`log`]: log targets that must stay silent.
//! - [`prompt`]: prompt templates from `prompts/*.md`, each with a `version`
//!   that is part of the translation cache key.

pub mod gateway;
pub mod keys;
pub mod log;
pub mod mock;
pub mod model;
pub mod prices;
pub mod prompt;
mod provider;
#[cfg(feature = "test-util")]
pub mod testing;

pub use gateway::{GenaiProvider, OnWait};
pub use keys::{KeyError, KeyStore, Keychain, MemoryKeys};
pub use mock::MockProvider;
pub use model::{ModelRef, ModelRefError, ProviderKind};
pub use prompt::{Prompt, PromptError};
pub use provider::{LlmError, LlmProvider, LlmRequest, LlmResponse, Message, Role, Usage};
