//! Terminology agent (architecture.md, section 7): suggests glossary terms.
//!
//! It only suggests. The caller stores the suggestions as `pending` terms, and the
//! user approves or rejects them.
//!
//! A suggestion is dropped if the Translator could never use it (it does not occur in
//! the text as a whole word) or if it is not a usable glossary entry. Only an answer
//! that is not valid JSON is sent back for a retry.

use std::collections::BTreeSet;

use paperz_core::glossary::storage::TermInput;
use paperz_core::glossary::{self, GlossaryTerm};
use paperz_llm::{LlmProvider, LlmRequest, Message, Prompt, Usage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::translator::{
    DEFAULT_MAX_RETRIES, TranslatorError, feedback, format_glossary, parse_json,
};

/// Name of the built-in prompt the Terminology agent uses.
pub const PROMPT_NAME: &str = "terminology";

/// The most suggestions taken from one answer. The prompt names the same number.
pub const MAX_TERMS: usize = 15;

/// Longer "terms" are sentences.
const MAX_TERM_CHARS: usize = 100;

/// Terminology settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TerminologyConfig {
    pub model: String,
    /// Retries after a rejected answer; the LLM is called at most `1 + max_retries` times.
    pub max_retries: u32,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl TerminologyConfig {
    pub fn new(model: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            max_retries: DEFAULT_MAX_RETRIES,
            max_tokens: None,
            temperature: None,
        }
    }
}

/// The structured answer the model must return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TerminologyOutput {
    pub terms: Vec<SuggestedTerm>,
}

/// One suggestion as the model wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SuggestedTerm {
    pub source_term: String,
    #[serde(default)]
    pub target_term: Option<String>,
    #[serde(default)]
    pub keep_english: bool,
    #[serde(default)]
    pub note: Option<String>,
}

/// The result of reading one part of a paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminologyOutcome {
    /// The usable suggestions; `None` if no answer parsed.
    pub terms: Option<Vec<TermInput>>,
    /// LLM calls made.
    pub attempts: u32,
    /// Token usage summed over all attempts.
    pub usage: Usage,
    /// The model that answered last.
    pub model: String,
}

/// The Terminology agent.
#[derive(Debug)]
pub struct Terminology<P> {
    provider: P,
    prompt: Prompt,
    config: TerminologyConfig,
}

impl<P: LlmProvider> Terminology<P> {
    /// An agent using the built-in `terminology` prompt.
    pub fn new(provider: P, config: TerminologyConfig) -> Result<Self, TranslatorError> {
        Ok(Self {
            provider,
            prompt: Prompt::builtin(PROMPT_NAME)?,
            config,
        })
    }

    pub fn config(&self) -> &TerminologyConfig {
        &self.config
    }

    /// The provider's name, for usage records.
    pub fn provider_name(&self) -> &str {
        self.provider.name()
    }

    /// Suggests terms for `text`, one part of a paper. Terms of `glossary` that occur
    /// in it are shown to the model and never suggested again.
    pub async fn suggest(
        &self,
        paper_title: &str,
        text: &str,
        glossary: &[GlossaryTerm],
    ) -> Result<TerminologyOutcome, TranslatorError> {
        let known = glossary::relevant(glossary, text);
        let known_keys: BTreeSet<String> = known.iter().map(|t| t.key()).collect();
        let user = self.prompt.render_user(&[
            ("title", paper_title),
            // All count as introduced: the first-mention form does not matter here.
            ("glossary", &format_glossary(&known, &known_keys)),
            ("text", text),
        ])?;
        let mut request = LlmRequest {
            model: self.config.model.clone(),
            system: self.prompt.system().to_owned(),
            messages: vec![Message::user(user)],
            max_tokens: self.config.max_tokens,
            temperature: self.config.temperature,
        };
        let mut outcome = TerminologyOutcome {
            terms: None,
            attempts: 0,
            usage: Usage::default(),
            model: self.config.model.clone(),
        };

        let max_attempts = self.config.max_retries.saturating_add(1);
        while outcome.attempts < max_attempts {
            outcome.attempts += 1;
            let response = self.provider.complete(&request).await?;
            outcome.usage += response.usage;
            outcome.model = response.model;
            match parse_output(&response.text) {
                Ok(output) => {
                    outcome.terms = Some(usable_terms(output.terms, text, known_keys));
                    return Ok(outcome);
                }
                Err(problem) => {
                    tracing::debug!(attempt = outcome.attempts, "terminology answer rejected");
                    request.messages.push(Message::assistant(response.text));
                    request.messages.push(Message::user(feedback(
                        &[problem],
                        "Suggest terms for the same <paper_text> again, following every rule.",
                    )));
                }
            }
        }
        Ok(outcome)
    }
}

/// Parses the model's answer. Tolerates code fences and text around the JSON object.
pub fn parse_output(raw: &str) -> Result<TerminologyOutput, String> {
    parse_json(
        raw,
        r#"{"terms": [{"source_term": "...", "target_term": "...", "keep_english": false, "note": "..."}]}"#,
    )
}

/// The suggestions that can become glossary entries, without those in `seen`.
pub(crate) fn usable_terms(
    terms: Vec<SuggestedTerm>,
    text: &str,
    mut seen: BTreeSet<String>,
) -> Vec<TermInput> {
    terms
        .into_iter()
        .filter_map(|suggested| {
            let term = normalize(suggested)?;
            let as_glossary = [GlossaryTerm::keep_english(term.source_term.as_str())];
            let occurs = !glossary::relevant(&as_glossary, text).is_empty();
            (occurs && seen.insert(as_glossary[0].key())).then_some(term)
        })
        .take(MAX_TERMS)
        .collect()
}

/// Cleans up one suggestion; `None` if it is not a usable glossary entry.
fn normalize(suggested: SuggestedTerm) -> Option<TermInput> {
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let usable = |s: &String| {
        !s.is_empty() && s.chars().count() <= MAX_TERM_CHARS && !s.contains(['⟦', '⟧'])
    };

    let source = Some(clean(&suggested.source_term)).filter(usable)?;
    let target = suggested.target_term.as_deref().map(clean);
    let same = target
        .as_ref()
        .is_some_and(|t| t.to_lowercase() == source.to_lowercase());
    let mut term = if suggested.keep_english || same {
        TermInput::keep_english(source)
    } else {
        TermInput::translated(source, target.filter(usable)?)
    };
    term.note = suggested
        .note
        .as_deref()
        .map(clean)
        .filter(|n| !n.is_empty());
    Some(term)
}
