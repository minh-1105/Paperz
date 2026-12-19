//! Figure agent (architecture.md, section 7): translates the labels drawn inside one
//! figure (axis titles, legend entries, the boxes of a diagram).
//!
//! Labels are short and lose their meaning alone, so all labels of a figure go in one
//! request, with the figure's caption and the paragraph before it as context (prompt
//! `translate_figure`). The answer must give every label sent exactly once, by ID; each
//! translation is checked with [`placeholder::check`] against its own label. When any
//! label is rejected, the whole request is retried with the problems sent back, at most
//! [`FigureTranslatorConfig::max_retries`] times; labels that never passed end as
//! [`TranslationStatus::NeedsReview`], with their last parsed text if there is one.
//!
//! Labels with nothing to translate (only placeholders, digits and punctuation) are not
//! sent; they keep their text.

use std::collections::{BTreeMap, BTreeSet};

use paperz_core::glossary::{self, GlossaryTerm};
use paperz_core::placeholder;
use paperz_core::schema::FigureLabel;
use paperz_core::translation::{TranslationMode, TranslationStatus};
use paperz_llm::{LlmProvider, LlmRequest, Message, Prompt, Usage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::translator::{
    DEFAULT_MAX_RETRIES, NONE, TranslatorError, feedback, format_glossary, has_words, parse_json,
};

/// Name of the built-in prompt the figure agent uses.
pub const PROMPT_NAME: &str = "translate_figure";

/// Figure agent settings.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureTranslatorConfig {
    pub model: String,
    pub mode: TranslationMode,
    /// Retries after a rejected answer; the LLM is called at most `1 + max_retries` times.
    pub max_retries: u32,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl FigureTranslatorConfig {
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

/// What the figure agent knows about the figure.
#[derive(Debug, Clone, Copy)]
pub struct FigureContext<'a> {
    pub paper_title: &'a str,
    pub caption: Option<&'a str>,
    /// The source text of the paragraph before the figure, if any.
    pub context: Option<&'a str>,
    /// Approved glossary terms. Only those occurring in the labels are sent.
    pub glossary: &'a [GlossaryTerm],
}

/// One label of the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LabelTranslation {
    pub id: String,
    /// The Vietnamese translation, with every placeholder token of the label kept.
    pub translation: String,
}

/// The structured answer the model must return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FigureOutput {
    pub labels: Vec<LabelTranslation>,
}

/// The result for one label.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelOutcome {
    pub id: String,
    /// The accepted translation when `status` is `Ok`. When it is `NeedsReview`, the last
    /// answer for this label that parsed; `None` if none did.
    pub text: Option<String>,
    pub status: TranslationStatus,
    /// Why the last answer for this label was rejected. Empty when `status` is `Ok`.
    pub problems: Vec<String>,
}

/// The result of translating the labels of one figure.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureOutcome {
    /// One per label given, in the same order.
    pub labels: Vec<LabelOutcome>,
    /// LLM calls made. `0` when no label had anything to translate.
    pub attempts: u32,
    /// Token usage summed over all attempts.
    pub usage: Usage,
    /// The model that answered last, or the configured model if none was called.
    pub model: String,
    pub prompt_version: String,
    pub mode: TranslationMode,
    /// Keys of the glossary terms sent.
    pub glossary_terms: Vec<String>,
}

/// The figure agent.
#[derive(Debug)]
pub struct FigureTranslator<P> {
    provider: P,
    prompt: Prompt,
    config: FigureTranslatorConfig,
}

impl<P: LlmProvider> FigureTranslator<P> {
    /// A figure agent using the built-in `translate_figure` prompt.
    pub fn new(provider: P, config: FigureTranslatorConfig) -> Result<Self, TranslatorError> {
        Ok(Self::with_prompt(
            provider,
            Prompt::builtin(PROMPT_NAME)?,
            config,
        ))
    }

    /// A figure agent with a custom prompt, which must use the same variables as
    /// `translate_figure`.
    pub fn with_prompt(provider: P, prompt: Prompt, config: FigureTranslatorConfig) -> Self {
        Self {
            provider,
            prompt,
            config,
        }
    }

    pub fn config(&self) -> &FigureTranslatorConfig {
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

    /// Translates `labels`, all from one figure.
    pub async fn translate_labels(
        &self,
        labels: &[FigureLabel],
        ctx: &FigureContext<'_>,
    ) -> Result<FigureOutcome, TranslatorError> {
        let mut outcome = FigureOutcome {
            labels: labels
                .iter()
                .map(|l| LabelOutcome {
                    id: l.id.clone(),
                    text: None,
                    status: TranslationStatus::NeedsReview,
                    problems: Vec::new(),
                })
                .collect(),
            attempts: 0,
            usage: Usage::default(),
            model: self.config.model.clone(),
            prompt_version: self.prompt.version().to_owned(),
            mode: self.config.mode,
            glossary_terms: Vec::new(),
        };
        // Labels with nothing to translate keep their text.
        let mut pending: Vec<&FigureLabel> = Vec::new();
        for (label, result) in labels.iter().zip(&mut outcome.labels) {
            if has_words(&label.text) {
                pending.push(label);
            } else {
                result.text = Some(label.text.clone());
                result.status = TranslationStatus::Ok;
            }
        }
        if pending.is_empty() {
            return Ok(outcome);
        }

        let all_text: Vec<&str> = pending.iter().map(|l| l.text.as_str()).collect();
        let terms = glossary::relevant(ctx.glossary, &all_text.join("\n"));
        outcome.glossary_terms = terms.iter().map(|t| t.key()).collect();
        // A figure has no room for the "Vietnamese (English)" first-mention form.
        let introduced: BTreeSet<String> = outcome.glossary_terms.iter().cloned().collect();
        let sent: Vec<serde_json::Value> = pending
            .iter()
            .map(|l| serde_json::json!({ "id": l.id, "text": l.text }))
            .collect();
        let labels_json = serde_json::Value::Array(sent).to_string();
        let user = self.prompt.render_user(&[
            ("title", ctx.paper_title),
            ("caption", ctx.caption.unwrap_or(NONE)),
            ("context", ctx.context.unwrap_or(NONE)),
            ("glossary", &format_glossary(&terms, &introduced)),
            ("labels", &labels_json),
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

            let problems = match parse_output(&response.text) {
                Ok(answer) => {
                    let mut problems = apply(&pending, &answer, &mut outcome.labels);
                    // IDs that were not asked for only matter when something else is wrong.
                    if !problems.is_empty() {
                        problems.extend(unknown_ids(&pending, &answer));
                    }
                    problems
                }
                Err(problem) => vec![problem],
            };
            if problems.is_empty() {
                return Ok(outcome);
            }
            tracing::debug!(
                attempt = outcome.attempts,
                problems = problems.len(),
                "figure labels rejected"
            );
            request.messages.push(Message::assistant(response.text));
            request.messages.push(Message::user(feedback(
                &problems,
                "Translate the same <labels> again, following every rule, and give every label.",
            )));
        }
        Ok(outcome)
    }
}

/// Parses the model's answer into translations by label ID.
///
/// Tolerates code fences and text around the JSON object; rejects anything that is not
/// `{"labels": [{"id": "...", "translation": "..."}]}` or that gives an ID twice.
pub fn parse_output(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let output: FigureOutput =
        parse_json(raw, r#"{"labels": [{"id": "...", "translation": "..."}]}"#)?;
    let mut out = BTreeMap::new();
    for label in output.labels {
        if out.contains_key(&label.id) {
            return Err(format!("label {:?} is given more than once", label.id));
        }
        out.insert(label.id, label.translation);
    }
    Ok(out)
}

/// Checks each pending label's translation and records it in `results`. Returns the
/// problems; labels that already passed in an earlier attempt are not checked again.
fn apply(
    pending: &[&FigureLabel],
    answer: &BTreeMap<String, String>,
    results: &mut [LabelOutcome],
) -> Vec<String> {
    let mut problems = Vec::new();
    for label in pending {
        let Some(result) = results.iter_mut().find(|r| r.id == label.id) else {
            continue;
        };
        if result.status == TranslationStatus::Ok {
            continue;
        }
        let Some(text) = answer.get(&label.id) else {
            let problem = format!("label {:?} is missing", label.id);
            result.problems = vec![problem.clone()];
            problems.push(problem);
            continue;
        };
        if text.trim().is_empty() {
            let problem = format!("the translation of label {:?} is empty", label.id);
            result.problems = vec![problem.clone()];
            problems.push(problem);
            continue;
        }
        let issues = placeholder::check(&label.text, text);
        result.text = Some(text.clone());
        if issues.is_empty() {
            result.status = TranslationStatus::Ok;
            result.problems.clear();
        } else {
            result.problems = issues
                .iter()
                .map(|issue| format!("label {:?}: {issue}", label.id))
                .collect();
            problems.extend(result.problems.iter().cloned());
        }
    }
    problems
}

/// Problems for the IDs of `answer` that were not sent.
fn unknown_ids(pending: &[&FigureLabel], answer: &BTreeMap<String, String>) -> Vec<String> {
    let known: BTreeSet<&str> = pending.iter().map(|l| l.id.as_str()).collect();
    answer
        .keys()
        .filter(|id| !known.contains(id.as_str()))
        .map(|id| format!("label {id:?} is not one of the <labels>"))
        .collect()
}
