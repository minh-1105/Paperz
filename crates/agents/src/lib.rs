//! In-app agents (architecture.md, section 7). Agents only propose: glossary
//! changes and overwrites of human edits always need user approval.
//!
//! - [`translator`]: the Translator agent.
//! - [`reviewer`]: the Reviewer agent, for careful mode.
//! - [`terminology`]: the Terminology agent, which suggests glossary terms.

pub mod reviewer;
pub mod terminology;
pub mod translator;

pub use reviewer::{ReviewIssue, ReviewOutcome, Reviewer, ReviewerConfig};
pub use terminology::{Terminology, TerminologyConfig, TerminologyOutcome};
pub use translator::{
    TranslationContext, TranslationOutcome, Translator, TranslatorConfig, TranslatorError,
    TranslatorOutput,
};
