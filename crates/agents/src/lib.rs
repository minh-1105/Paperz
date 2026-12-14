//! In-app agents (architecture.md, section 7). Agents only propose: glossary
//! changes and overwrites of human edits always need user approval.
//!
//! - [`translator`]: the Translator agent. Reviewer and Terminology come in phase 4.

pub mod translator;

pub use translator::{
    TranslationContext, TranslationOutcome, Translator, TranslatorConfig, TranslatorError,
    TranslatorOutput,
};
