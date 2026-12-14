//! LLM gateway and prompt templates (architecture.md, section 6.2).
//!
//! - [`LlmProvider`]: the trait every backend implements. Tests use [`MockProvider`];
//!   unit tests never call a real LLM.
//! - [`prompt`]: prompt templates from `prompts/*.md`, each with a `version`
//!   that is part of the translation cache key.

pub mod mock;
pub mod prompt;
mod provider;

pub use mock::MockProvider;
pub use prompt::{Prompt, PromptError};
pub use provider::{LlmError, LlmProvider, LlmRequest, LlmResponse, Message, Role, Usage};
