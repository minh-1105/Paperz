//! Proposing glossary terms for a whole paper or one section.
//!
//! The paper is read in parts of at most [`PART_BYTES`] bytes, split between blocks.
//! Suggestions are stored after each part as `pending` terms; only the user approves
//! them. A term that is already in the glossary is never proposed again, whatever its
//! status: the user has decided on it, or still has to.

use std::collections::BTreeSet;

use paperz_agents::terminology::Terminology;
use paperz_core::glossary::GlossaryTerm;
use paperz_core::glossary::storage::{self, ProposeOutcome, StoredTerm, TermStatus};
use paperz_core::library::Library;
use paperz_core::schema::{Document, Section};
use paperz_llm::LlmProvider;
use schemars::JsonSchema;
use serde::Serialize;

use crate::{PipelineError, record_usage};

/// `proposed_by` value of the Terminology agent's terms.
pub const PROPOSED_BY: &str = "agent:terminology";

/// The size of one part in bytes, about 3,000 tokens of English. A longer block is a
/// part of its own.
pub const PART_BYTES: usize = 12_000;

/// What [`propose_terms`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TermsReport {
    /// The new pending terms, in the order they were found.
    pub proposed: Vec<StoredTerm>,
    /// How many parts the paper was read in.
    pub parts: usize,
    /// Parts for which the model gave no usable answer.
    pub failed_parts: usize,
}

/// Reads a stored paper and proposes glossary terms for it.
///
/// `on_progress(done, total)` is called before the first part and after each one; it
/// must not block. Provider errors stop the run; terms already proposed stay.
pub async fn propose_terms<P: LlmProvider>(
    library: &Library,
    agent: &Terminology<P>,
    doc_id: &str,
    on_progress: impl FnMut(usize, usize),
) -> Result<TermsReport, PipelineError> {
    let doc = library.load_document(doc_id).await?;
    let parts = parts(&doc.sections);
    propose_in_parts(library, agent, &doc, parts, on_progress).await
}

/// As [`propose_terms`], reading only the section `section_id`.
pub async fn propose_section_terms<P: LlmProvider>(
    library: &Library,
    agent: &Terminology<P>,
    doc_id: &str,
    section_id: &str,
    on_progress: impl FnMut(usize, usize),
) -> Result<TermsReport, PipelineError> {
    let doc = library.load_document(doc_id).await?;
    let section = doc
        .sections
        .iter()
        .find(|s| s.id == section_id)
        .ok_or_else(|| PipelineError::SectionNotFound(section_id.to_owned()))?;
    let parts = parts(std::slice::from_ref(section));
    propose_in_parts(library, agent, &doc, parts, on_progress).await
}

/// Asks for terms in each part of `doc`'s text and stores the new ones as `pending`.
async fn propose_in_parts<P: LlmProvider>(
    library: &Library,
    agent: &Terminology<P>,
    doc: &Document,
    parts: Vec<String>,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<TermsReport, PipelineError> {
    let store = library.store();
    let existing = storage::list_terms(store, None).await?;
    let mut known: BTreeSet<String> = existing
        .iter()
        .map(|t| t.to_glossary_term().key())
        .collect();
    // Shown to the model, so that its suggestions fit; rejected terms would mislead it.
    let mut glossary: Vec<GlossaryTerm> = existing
        .iter()
        .filter(|t| t.status != TermStatus::Rejected)
        .map(StoredTerm::to_glossary_term)
        .collect();

    let mut report = TermsReport {
        proposed: Vec::new(),
        parts: parts.len(),
        failed_parts: 0,
    };
    on_progress(0, parts.len());
    for (index, text) in parts.iter().enumerate() {
        let outcome = agent.suggest(&doc.title, text, &glossary).await?;
        record_usage(
            store,
            &doc.doc_id,
            agent.provider_name(),
            &agent.config().model,
            &outcome.model,
            &outcome.usage,
        )
        .await?;
        if outcome.terms.is_none() {
            report.failed_parts += 1;
        }
        for input in outcome.terms.unwrap_or_default() {
            if !known.insert(GlossaryTerm::keep_english(input.source_term.as_str()).key()) {
                continue;
            }
            // The user may have added the term since the run started.
            if let ProposeOutcome::Proposed { id } =
                storage::propose_term(store, &input, PROPOSED_BY).await?
            {
                let term = storage::get_term(store, id).await?;
                glossary.push(term.to_glossary_term());
                report.proposed.push(term);
            }
        }
        tracing::info!(
            part = index + 1,
            parts = parts.len(),
            proposed = report.proposed.len(),
            "read for terms"
        );
        on_progress(index + 1, parts.len());
    }
    Ok(report)
}

/// The translatable text of `sections` (figure labels included), in order, in parts of
/// whole units.
fn parts(sections: &[Section]) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for section in sections {
        let blocks = section.blocks.iter().flat_map(|b| {
            b.translatable_text()
                .into_iter()
                .chain(b.labels().iter().map(|l| l.text.as_str()))
        });
        for text in section.translatable_heading().into_iter().chain(blocks) {
            match parts.last_mut() {
                Some(part) if part.len() + text.len() + 2 <= PART_BYTES => {
                    part.push_str("\n\n");
                    part.push_str(text);
                }
                _ => parts.push(text.to_owned()),
            }
        }
    }
    parts
}
