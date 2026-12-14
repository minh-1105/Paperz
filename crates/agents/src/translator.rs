//! Translator agent (architecture.md, sections 5.2 and 7).
//!
//! For one block: build the context, select the relevant glossary terms, call the
//! LLM, then validate the answer (JSON shape and [`placeholder::check`]). A rejected
//! answer is retried with the problems sent back as feedback, at most
//! [`TranslatorConfig::max_retries`] times; after that the block is marked
//! [`TranslationStatus::NeedsReview`].
//!
//! `equation` and `code` blocks are never sent: only [`Block::translatable_text`] is.

use std::collections::BTreeSet;

use paperz_core::glossary::{self, GlossaryTerm};
use paperz_core::placeholder;
use paperz_core::schema::Block;
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_llm::{LlmError, LlmProvider, LlmRequest, Message, Prompt, PromptError, Usage};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Name of the built-in prompt the Translator uses.
pub const PROMPT_NAME: &str = "translate";

/// Default number of retries after a rejected answer.
pub const DEFAULT_MAX_RETRIES: u32 = 2;

/// Shown in the prompt for context that is not available.
pub(crate) const NONE: &str = "(none)";

/// Translator settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TranslatorConfig {
    pub model: String,
    pub mode: TranslationMode,
    /// Retries after a rejected answer; the LLM is called at most `1 + max_retries` times.
    pub max_retries: u32,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl TranslatorConfig {
    pub fn new(model: impl Into<String>, mode: TranslationMode) -> Self {
        Self {
            model: model.into(),
            mode,
            max_retries: DEFAULT_MAX_RETRIES,
            max_tokens: None,
            temperature: None,
        }
    }
}

/// What the Translator knows about where a block sits in its paper.
#[derive(Debug, Clone, Copy)]
pub struct TranslationContext<'a> {
    pub paper_title: &'a str,
    pub abstract_text: Option<&'a str>,
    pub section_heading: &'a str,
    /// The source text of the preceding block, if any.
    pub previous_paragraph: Option<&'a str>,
    /// Approved glossary terms. Only those occurring in the block are sent.
    pub glossary: &'a [GlossaryTerm],
    /// [`GlossaryTerm::key`]s of terms already introduced earlier in the paper.
    /// Terms not in this set get the "Vietnamese (English)" first-mention form.
    pub introduced_terms: &'a BTreeSet<String>,
}

/// The structured answer the model must return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TranslatorOutput {
    /// The Vietnamese translation, with every placeholder token kept.
    pub translation: String,
}

/// The result of translating one block.
#[derive(Debug, Clone, PartialEq)]
pub struct TranslationOutcome {
    /// The accepted translation when `status` is `Ok`. When it is `NeedsReview`, the
    /// last answer that parsed, kept so a person can fix it; `None` if none parsed.
    pub text: Option<String>,
    pub status: TranslationStatus,
    /// LLM calls made. `0` when the block had nothing to translate.
    pub attempts: u32,
    /// Token usage summed over all attempts.
    pub usage: Usage,
    /// The model that answered last, or the configured model if none was called.
    pub model: String,
    pub prompt_version: String,
    pub mode: TranslationMode,
    /// Why the last answer was rejected. Empty when `status` is `Ok`.
    pub problems: Vec<String>,
    /// Keys of the glossary terms sent with this block. Add them to
    /// [`TranslationContext::introduced_terms`] for the following blocks.
    pub glossary_terms: Vec<String>,
}

/// Errors that stop a translation. Rejected answers are not errors: they end in
/// [`TranslationStatus::NeedsReview`].
#[derive(Debug, thiserror::Error)]
pub enum TranslatorError {
    #[error("block {block_id} has no translatable text")]
    NotTranslatable { block_id: String },
    #[error(transparent)]
    Prompt(#[from] PromptError),
    #[error(transparent)]
    Llm(#[from] LlmError),
}

/// The Translator agent.
#[derive(Debug)]
pub struct Translator<P> {
    provider: P,
    prompt: Prompt,
    config: TranslatorConfig,
}

impl<P: LlmProvider> Translator<P> {
    /// A Translator using the built-in `translate` prompt.
    pub fn new(provider: P, config: TranslatorConfig) -> Result<Self, TranslatorError> {
        Ok(Self::with_prompt(
            provider,
            Prompt::builtin(PROMPT_NAME)?,
            config,
        ))
    }

    /// A Translator with a custom prompt, which must use the same variables as `translate`.
    pub fn with_prompt(provider: P, prompt: Prompt, config: TranslatorConfig) -> Self {
        Self {
            provider,
            prompt,
            config,
        }
    }

    pub fn config(&self) -> &TranslatorConfig {
        &self.config
    }

    /// The provider's name, for usage records.
    pub fn provider_name(&self) -> &str {
        self.provider.name()
    }

    /// The prompt version, part of the translation cache key.
    pub fn prompt_version(&self) -> &str {
        self.prompt.version()
    }

    /// Translates a block's translatable text: paragraph text or a caption.
    pub async fn translate_block(
        &self,
        block: &Block,
        ctx: &TranslationContext<'_>,
    ) -> Result<TranslationOutcome, TranslatorError> {
        let text = block
            .translatable_text()
            .ok_or_else(|| TranslatorError::NotTranslatable {
                block_id: block.id().to_owned(),
            })?;
        let outcome = self.translate_text(text, ctx).await?;
        tracing::info!(
            block_id = block.id(),
            attempts = outcome.attempts,
            status = outcome.status.as_str(),
            "translated block"
        );
        Ok(outcome)
    }

    /// Translates one piece of source text with placeholders.
    pub async fn translate_text(
        &self,
        source: &str,
        ctx: &TranslationContext<'_>,
    ) -> Result<TranslationOutcome, TranslatorError> {
        let mut outcome = TranslationOutcome {
            text: None,
            status: TranslationStatus::NeedsReview,
            attempts: 0,
            usage: Usage::default(),
            model: self.config.model.clone(),
            prompt_version: self.prompt.version().to_owned(),
            mode: self.config.mode,
            problems: Vec::new(),
            glossary_terms: Vec::new(),
        };

        // Nothing but placeholders, digits and punctuation: keep it as-is.
        if !has_words(source) {
            outcome.text = Some(source.to_owned());
            outcome.status = TranslationStatus::Ok;
            return Ok(outcome);
        }

        let terms = glossary::relevant(ctx.glossary, source);
        outcome.glossary_terms = terms.iter().map(|t| t.key()).collect();
        let user = self.prompt.render_user(&[
            ("title", ctx.paper_title),
            ("abstract", ctx.abstract_text.unwrap_or(NONE)),
            ("section", ctx.section_heading),
            ("previous", ctx.previous_paragraph.unwrap_or(NONE)),
            ("glossary", &format_glossary(&terms, ctx.introduced_terms)),
            ("text", source),
        ])?;

        let mut request = LlmRequest {
            model: self.config.model.clone(),
            system: self.prompt.system().to_owned(),
            messages: vec![Message::user(user)],
            max_tokens: self.config.max_tokens,
            temperature: self.config.temperature,
        };

        let max_attempts = self.config.max_retries.saturating_add(1);
        while outcome.attempts < max_attempts {
            outcome.attempts += 1;
            let response = self.provider.complete(&request).await?;
            outcome.usage += response.usage;
            outcome.model = response.model;

            match validate(source, &response.text) {
                Ok(text) => {
                    outcome.text = Some(text);
                    outcome.status = TranslationStatus::Ok;
                    outcome.problems.clear();
                    return Ok(outcome);
                }
                Err(rejection) => {
                    tracing::debug!(
                        attempt = outcome.attempts,
                        problems = rejection.problems.len(),
                        "translation rejected"
                    );
                    if rejection.text.is_some() {
                        outcome.text = rejection.text;
                    }
                    request.messages.push(Message::assistant(response.text));
                    request.messages.push(Message::user(feedback(
                        &rejection.problems,
                        "Translate the same <source_text> again, following every rule.",
                    )));
                    outcome.problems = rejection.problems;
                }
            }
        }
        Ok(outcome)
    }
}

/// Whether `text` has anything to translate outside placeholder tokens.
fn has_words(text: &str) -> bool {
    let mut rest = text.to_owned();
    for id in placeholder::tokens(text) {
        rest = rest.replace(&id.token(), " ");
    }
    rest.chars().any(char::is_alphabetic)
}

pub(crate) fn format_glossary(terms: &[&GlossaryTerm], introduced: &BTreeSet<String>) -> String {
    if terms.is_empty() {
        return NONE.to_owned();
    }
    let lines: Vec<String> = terms
        .iter()
        .map(|term| {
            let source = term.source_term.trim();
            match term.target_term.as_deref() {
                Some(target) if !term.keep_english => {
                    if introduced.contains(&term.key()) {
                        format!("- \"{source}\" → \"{target}\"")
                    } else {
                        format!(
                            "- \"{source}\" → \"{target}\" (first mention in this paper: write \"{target} ({source})\")"
                        )
                    }
                }
                _ => format!("- \"{source}\" → keep in English: \"{source}\""),
            }
        })
        .collect();
    lines.join("\n")
}

/// Why an answer was rejected, and its translation if it parsed.
struct Rejection {
    text: Option<String>,
    problems: Vec<String>,
}

fn validate(source: &str, raw: &str) -> Result<String, Rejection> {
    let text = parse_output(raw).map_err(|problem| Rejection {
        text: None,
        problems: vec![problem],
    })?;
    let issues = placeholder::check(source, &text);
    if issues.is_empty() {
        Ok(text)
    } else {
        Err(Rejection {
            problems: issues.iter().map(ToString::to_string).collect(),
            text: Some(text),
        })
    }
}

/// Parses the model's answer into the translation text.
///
/// Tolerates code fences and text around the JSON object; rejects anything that
/// is not exactly `{"translation": "<non-empty string>"}`.
pub fn parse_output(raw: &str) -> Result<String, String> {
    let output: TranslatorOutput = parse_json(raw, r#"{"translation": "..."}"#)?;
    if output.translation.trim().is_empty() {
        return Err("the translation is empty".to_owned());
    }
    Ok(output.translation)
}

/// Parses the JSON object in a model's answer, ignoring code fences and text around it.
/// `shape` shows the model what was expected.
pub(crate) fn parse_json<T: DeserializeOwned>(raw: &str, shape: &str) -> Result<T, String> {
    let (start, end) = match (raw.find('{'), raw.rfind('}')) {
        (Some(start), Some(end)) if start < end => (start, end),
        _ => {
            return Err(format!(
                "the answer is not a JSON object of the form {shape}"
            ));
        }
    };
    serde_json::from_str(&raw[start..=end])
        .map_err(|e| format!("the answer is not valid JSON of the form {shape}: {e}"))
}

pub(crate) fn feedback(problems: &[String], instruction: &str) -> String {
    let mut out = String::from("Your previous answer was rejected:\n");
    for problem in problems {
        out.push_str("- ");
        out.push_str(problem);
        out.push('\n');
    }
    out.push_str(instruction);
    out.push_str(" Answer with the JSON object only.");
    out
}
