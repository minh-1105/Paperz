//! Reviewer agent (architecture.md, sections 5.2 and 7), used in careful mode.
//!
//! Compares a translation with its source and returns the issues found together with
//! a corrected translation and new glossary terms, in one LLM call. The terms are only
//! suggestions: the caller stores them as `pending`, and the user approves or rejects them. The answer is validated like the
//! Translator's: JSON shape, then [`placeholder::check`] on the correction. A rejected
//! answer is retried with the problems sent back; if none is usable, the original
//! translation is kept and marked [`TranslationStatus::NeedsReview`].

use std::collections::BTreeSet;

use paperz_core::glossary;
use paperz_core::glossary::storage::TermInput;
use paperz_core::placeholder;
use paperz_core::translation::TranslationStatus;
use paperz_llm::{LlmProvider, LlmRequest, Message, Prompt, Usage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::terminology::{SuggestedTerm, usable_terms};
use crate::translator::{
    DEFAULT_MAX_RETRIES, NONE, TranslationContext, TranslatorError, feedback, format_glossary,
    parse_json,
};

/// Name of the built-in prompt the Reviewer uses.
pub const PROMPT_NAME: &str = "review";

/// Reviewer settings.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewerConfig {
    pub model: String,
    /// Retries after a rejected answer; the LLM is called at most `1 + max_retries` times.
    pub max_retries: u32,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl ReviewerConfig {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            max_retries: DEFAULT_MAX_RETRIES,
            max_tokens: None,
            temperature: None,
        }
    }
}

/// What is wrong with a translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    WrongMeaning,
    Omission,
    Addition,
    WrongTerm,
    Language,
}

/// One error the Reviewer found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewIssue {
    pub kind: IssueKind,
    /// What is wrong, in Vietnamese. Written by the model: show it as plain text.
    pub explanation: String,
}

/// The structured answer the model must return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewerOutput {
    pub issues: Vec<ReviewIssue>,
    /// The whole translation with every issue fixed; `null` if there are none.
    pub corrected_translation: Option<String>,
    /// Technical terms of the source that are not in the glossary yet.
    #[serde(default)]
    pub terms: Vec<SuggestedTerm>,
}

/// The result of reviewing one translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewOutcome {
    /// The text to save: corrected if there were issues and the correction is usable,
    /// otherwise the translation as it was.
    pub text: String,
    /// `NeedsReview` if no answer was usable: the translation is then unapproved.
    pub status: TranslationStatus,
    /// The issues found. With status `Ok` they are fixed in `text`; with `NeedsReview`
    /// they are the ones of the last answer that parsed.
    pub issues: Vec<ReviewIssue>,
    /// LLM calls made.
    pub attempts: u32,
    /// Token usage summed over all attempts.
    pub usage: Usage,
    /// The model that answered last.
    pub model: String,
    /// Why the last answer was rejected. Empty when `status` is `Ok`.
    pub problems: Vec<String>,
    /// New glossary terms of the source, checked like the Terminology agent's
    /// suggestions, from the answer that was used. Store them only as `pending`.
    pub terms: Vec<TermInput>,
}

/// The Reviewer agent.
#[derive(Debug)]
pub struct Reviewer<P> {
    provider: P,
    prompt: Prompt,
    config: ReviewerConfig,
}

impl<P: LlmProvider> Reviewer<P> {
    /// A Reviewer using the built-in `review` prompt.
    pub fn new(provider: P, config: ReviewerConfig) -> Result<Self, TranslatorError> {
        Ok(Self {
            provider,
            prompt: Prompt::builtin(PROMPT_NAME)?,
            config,
        })
    }

    pub fn config(&self) -> &ReviewerConfig {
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

    /// Reviews `translation`, which must already have passed the placeholder check
    /// against `source`. `ctx` is the one the translation was made with.
    pub async fn review(
        &self,
        source: &str,
        translation: &str,
        ctx: &TranslationContext<'_>,
    ) -> Result<ReviewOutcome, TranslatorError> {
        let terms = glossary::relevant(ctx.glossary, source);
        let known: BTreeSet<String> = terms.iter().map(|t| t.key()).collect();
        let user = self.prompt.render_user(&[
            ("title", ctx.paper_title),
            ("section", ctx.section_heading),
            ("previous", ctx.previous_paragraph.unwrap_or(NONE)),
            ("glossary", &format_glossary(&terms, ctx.introduced_terms)),
            ("text", source),
            ("translation", translation),
        ])?;
        let mut request = LlmRequest {
            model: self.config.model.clone(),
            system: self.prompt.system().to_owned(),
            messages: vec![Message::user(user)],
            max_tokens: self.config.max_tokens,
            temperature: self.config.temperature,
        };
        let mut outcome = ReviewOutcome {
            text: translation.to_owned(),
            status: TranslationStatus::NeedsReview,
            issues: Vec::new(),
            attempts: 0,
            usage: Usage::default(),
            model: self.config.model.clone(),
            problems: Vec::new(),
            terms: Vec::new(),
        };

        let max_attempts = self.config.max_retries.saturating_add(1);
        while outcome.attempts < max_attempts {
            outcome.attempts += 1;
            let response = self.provider.complete(&request).await?;
            outcome.usage += response.usage;
            outcome.model = response.model;

            let mut suggested = Vec::new();
            let checked = match parse_output(&response.text) {
                Ok(output) => {
                    let checked = check(source, translation, &output);
                    outcome.issues = output.issues;
                    suggested = output.terms;
                    checked
                }
                Err(problem) => Err(vec![problem]),
            };
            match checked {
                Ok(correction) => {
                    if let Some(text) = correction {
                        outcome.text = text;
                    }
                    outcome.terms = usable_terms(suggested, source, known);
                    outcome.status = TranslationStatus::Ok;
                    outcome.problems.clear();
                    return Ok(outcome);
                }
                Err(problems) => {
                    tracing::debug!(
                        attempt = outcome.attempts,
                        problems = problems.len(),
                        "review rejected"
                    );
                    request.messages.push(Message::assistant(response.text));
                    request.messages.push(Message::user(feedback(
                        &problems,
                        "Review the same <translation> again, following every rule.",
                    )));
                    outcome.problems = problems;
                }
            }
        }
        Ok(outcome)
    }
}

/// Parses the model's answer. Tolerates code fences and text around the JSON object.
pub fn parse_output(raw: &str) -> Result<ReviewerOutput, String> {
    parse_json(
        raw,
        r#"{"issues": [{"kind": "...", "explanation": "..."}], "corrected_translation": "...", "terms": []}"#,
    )
}

/// The correction to use (`None`: the translation is approved), or why the answer
/// cannot be used.
fn check(
    source: &str,
    translation: &str,
    output: &ReviewerOutput,
) -> Result<Option<String>, Vec<String>> {
    if output.issues.is_empty() {
        return Ok(None);
    }
    let corrected = output
        .corrected_translation
        .as_deref()
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| vec!["there are issues but no corrected_translation".to_owned()])?;
    if corrected.trim() == translation.trim() {
        return Err(vec![
            "there are issues but corrected_translation is the same as the translation".to_owned(),
        ]);
    }
    // Seen with weak models given an empty or poor draft.
    if corrected.trim() == source.trim() {
        return Err(vec![
            "corrected_translation is the English source, not a Vietnamese translation".to_owned(),
        ]);
    }
    let problems: Vec<String> = placeholder::check(source, corrected)
        .iter()
        .map(ToString::to_string)
        .collect();
    if problems.is_empty() {
        Ok(Some(corrected.to_owned()))
    } else {
        Err(problems)
    }
}
