//! In-app agents (architecture.md, section 7). Agents only propose: glossary
//! changes and overwrites of human edits always need user approval.
//!
//! - [`translator`]: the Translator agent.
//! - [`reviewer`]: the Reviewer agent, for careful mode.
//!
//! Terminology comes later in phase 4.

pub mod reviewer;
pub mod translator;

pub use reviewer::{ReviewIssue, ReviewOutcome, Reviewer, ReviewerConfig};
pub use translator::{
    TranslationContext, TranslationOutcome, Translator, TranslatorConfig, TranslatorError,
    TranslatorOutput,
};
