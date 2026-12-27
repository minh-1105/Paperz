//! The translation pipeline (architecture.md, section 5.2): import → translate → save.
//!
//! It lives in its own crate because it needs both `paperz-core` (storage, cache,
//! glossary) and `paperz-agents` (Translator), and `paperz-agents` already depends
//! on `paperz-core` (decision D9). The Tauri app and `mcp-server` call into this
//! crate; they hold no business logic.
//!
//! A section's heading is translated first, as its own unit with ID
//! [`Section::heading_id`](paperz_core::schema::Section::heading_id) (`s3.h`); then each block. Per unit:
//! 1. A block with a human translation is kept unless the user confirmed the overwrite.
//!    A block with a machine translation is skipped unless `retranslate` is set.
//! 2. Cache lookup by [`TranslationKeyParts`]; a hit is saved without calling the LLM.
//! 3. Otherwise the Translator runs; its usage is recorded, a translation that passed
//!    every check is cached, and any translation text is saved with its status.
//!    With a Reviewer (careful mode), it corrects the translation before that.
//!
//! With a figure agent, a figure's labels follow the figure: all labels of the figure that
//! need a translation go in one request, with the caption and the paragraph before the
//! figure as context. The same rules apply per label (human translations kept, machine
//! ones skipped unless `retranslate`); the cache holds the answer for the whole figure.
//! Labels are not reviewed in careful mode.

pub mod arxiv;
pub mod config;
pub mod connect;
pub mod doi;
pub mod figure_files;
pub mod folders;
pub mod latest;
pub mod original;
pub mod pdf;
pub mod pdf_project;
pub mod projects;
pub mod source_project;
pub mod summary;
pub mod terminology;
pub mod tex;
pub mod update;
pub mod xliff;

use std::collections::{BTreeMap, BTreeSet};

use paperz_agents::{
    FigureContext, FigureTranslator, ReviewIssue, Reviewer, TranslationContext, TranslationOutcome,
    Translator, TranslatorError,
};
use paperz_core::cache::{self, TranslationKeyParts};
use paperz_core::carry_over::CarryOver;
use paperz_core::glossary::storage::{self as glossary_storage, GlossaryError, TermInput};
use paperz_core::glossary::{self, GlossaryTerm};
use paperz_core::library::{
    self, Library, LibraryError, MachineTranslation, SaveOutcome, UsageRecord,
};
use paperz_core::schema::{Block, Document, FigureLabel, Section};
use paperz_core::store::Store;
use paperz_core::translation::{TranslationOrigin, TranslationStatus};
use paperz_llm::{LlmError, LlmProvider, ProviderKind, Usage, prices};
use schemars::JsonSchema;
use serde::Serialize;

/// `proposed_by` value of the terms the Reviewer finds.
pub const REVIEW_PROPOSED_BY: &str = "agent:reviewer";

/// Heading of the section the LaTeX importer creates for `\begin{abstract}`.
/// At most this many labels go in one request: a long table takes several.
const MAX_LABELS: usize = 80;

const ABSTRACT_HEADING: &str = "Abstract";

/// Errors that stop the pipeline. Blocks already saved stay saved.
#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error("section {0:?} is not in the document")]
    SectionNotFound(String),
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    Glossary(#[from] GlossaryError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Translator(#[from] TranslatorError),
}

impl PipelineError {
    /// The model's own failure, if that is what this is.
    pub fn llm(&self) -> Option<&LlmError> {
        match self {
            PipelineError::Translator(TranslatorError::Llm(error)) => Some(error),
            _ => None,
        }
    }
}

/// Options for [`Pipeline::translate_section`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TranslateOptions {
    /// Translate blocks that already have a machine translation again.
    pub retranslate: bool,
    /// The user confirmed replacing human translations. Only has effect with `retranslate`.
    pub user_confirmed_overwrite: bool,
}

/// What happened to one block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum BlockResult {
    /// A translation was saved.
    Translated {
        status: TranslationStatus,
        from_cache: bool,
        /// LLM calls made; `0` for cache hits and text with nothing to translate.
        attempts: u32,
        /// What the Reviewer found (careful mode): corrected if `status` is `ok`,
        /// still in the translation if it is `needs_review`.
        issues: Vec<ReviewIssue>,
    },
    /// The block already has a machine translation and `retranslate` was not set.
    AlreadyTranslated,
    /// The block has a human translation, which was left untouched.
    KeptHuman,
    /// No answer could be used; nothing was saved.
    Failed { problems: Vec<String> },
}

/// The result for one translatable unit, in document order: the heading
/// (`block_id` = [`Section::heading_id`](paperz_core::schema::Section::heading_id)), then the blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct BlockReport {
    pub block_id: String,
    pub result: BlockResult,
}

/// Progress of [`Pipeline::translate_section_with_progress`].
///
/// `index` counts from 0 over the section's translatable units, in document order.
/// The end of the section is the method returning; after an error, the unit that
/// was started last has no `BlockFinished`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum TranslateEvent {
    /// Sent once, before the first unit.
    SectionStarted {
        total: usize,
    },
    BlockStarted {
        index: usize,
        block_id: String,
    },
    /// The unit is done and its translation, if any, is already saved.
    BlockFinished {
        index: usize,
        report: BlockReport,
    },
    /// The provider asked to wait (a rate limit, an overload) before the request is sent
    /// again. Not sent by the pipeline itself: the caller gets it from the provider
    /// ([`config::pipeline_with_waits`]) and passes it on with the other events.
    Waiting {
        /// How long, in milliseconds.
        millis: u64,
    },
}

/// The reports so far, and the caller's progress callback.
struct Progress<F> {
    reports: Vec<BlockReport>,
    on_event: F,
}

impl<F: FnMut(TranslateEvent)> Progress<F> {
    fn started(&mut self, block_id: &str) {
        (self.on_event)(TranslateEvent::BlockStarted {
            index: self.reports.len(),
            block_id: block_id.to_owned(),
        });
    }

    fn finished(&mut self, report: BlockReport) {
        (self.on_event)(TranslateEvent::BlockFinished {
            index: self.reports.len(),
            report: report.clone(),
        });
        self.reports.push(report);
    }
}

/// The pipeline over one library, one Translator and, in careful mode, a Reviewer.
#[derive(Debug)]
pub struct Pipeline<P> {
    library: Library,
    translator: Translator<P>,
    reviewer: Option<Reviewer<P>>,
    figure: Option<FigureTranslator<P>>,
}

impl<P: LlmProvider> Pipeline<P> {
    pub fn new(library: Library, translator: Translator<P>) -> Self {
        Self {
            library,
            translator,
            reviewer: None,
            figure: None,
        }
    }

    /// Has `figure` translate the labels inside figures, after each figure.
    #[must_use]
    pub fn with_figure_translator(mut self, figure: FigureTranslator<P>) -> Self {
        self.figure = Some(figure);
        self
    }

    /// Has `reviewer` check every new translation before it is saved.
    #[must_use]
    pub fn with_reviewer(mut self, reviewer: Reviewer<P>) -> Self {
        self.reviewer = Some(reviewer);
        self
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    fn store(&self) -> &Store {
        self.library.store()
    }

    pub fn translator(&self) -> &Translator<P> {
        &self.translator
    }

    /// The configured model as `<provider>::<model>`: part of the cache key, because two
    /// providers can use the same model name.
    pub fn model_id(&self) -> String {
        qualified(
            self.translator.provider_name(),
            &self.translator.config().model,
        )
    }

    /// The prompt versions a translation is made with, e.g. `1` or `1+review1`.
    fn prompt_version(&self) -> String {
        let translate = self.translator.prompt_version();
        match &self.reviewer {
            Some(reviewer) => format!("{translate}+review{}", reviewer.prompt_version()),
            None => translate.to_owned(),
        }
    }

    /// Every model a translation depends on, for the cache key.
    fn cache_model_id(&self) -> String {
        let model = self.model_id();
        match &self.reviewer {
            Some(r) => {
                let reviewer = qualified(r.provider_name(), &r.config().model);
                format!("{model}+{reviewer}")
            }
            None => model,
        }
    }

    /// Saves a parsed Document (`document.json` plus paper and block rows).
    /// Re-importing keeps the translations of texts that are still there.
    pub async fn import_document(&self, doc: &Document) -> Result<CarryOver, PipelineError> {
        let carried = self.library.save_document(doc).await?;
        tracing::info!(doc_id = %doc.doc_id, "document imported");
        Ok(carried)
    }

    /// Translates the translatable blocks of one section of a stored paper
    /// (on-demand translation), using the approved glossary terms.
    ///
    /// A term counts as introduced once it occurs in any earlier block of the paper,
    /// whether or not that block has been translated, so the first-mention form and
    /// the cache key do not depend on the order in which sections are translated.
    pub async fn translate_section(
        &self,
        doc_id: &str,
        section_id: &str,
        options: TranslateOptions,
    ) -> Result<Vec<BlockReport>, PipelineError> {
        self.translate_section_with_progress(doc_id, section_id, options, |_| {})
            .await
    }

    /// [`Self::translate_section`], calling `on_event` as each unit starts and finishes.
    ///
    /// `on_event` runs inline between LLM calls, so it must not block; send the
    /// event on (e.g. to the UI) and return.
    pub async fn translate_section_with_progress(
        &self,
        doc_id: &str,
        section_id: &str,
        options: TranslateOptions,
        on_event: impl FnMut(TranslateEvent),
    ) -> Result<Vec<BlockReport>, PipelineError> {
        let doc = self.library.load_document(doc_id).await?;
        let glossary = glossary_storage::approved_terms(self.store()).await?;
        self.translate_document_section(&doc, section_id, &glossary, options, on_event)
            .await
    }

    async fn translate_document_section(
        &self,
        doc: &Document,
        section_id: &str,
        glossary: &[GlossaryTerm],
        options: TranslateOptions,
        on_event: impl FnMut(TranslateEvent),
    ) -> Result<Vec<BlockReport>, PipelineError> {
        let target = doc
            .sections
            .iter()
            .position(|s| s.id == section_id)
            .ok_or_else(|| PipelineError::SectionNotFound(section_id.to_owned()))?;
        let abstract_text = abstract_text(doc);

        let mut introduced = BTreeSet::new();
        let mut previous: Option<&str> = None;
        let mut progress = Progress {
            reports: Vec::new(),
            on_event,
        };
        (progress.on_event)(TranslateEvent::SectionStarted {
            total: unit_count(&doc.sections[target], self.figure.is_some()),
        });

        for (index, section) in doc.sections.iter().enumerate().take(target + 1) {
            if let Some(heading) = section.translatable_heading() {
                let terms = glossary::relevant(glossary, heading);
                if index == target {
                    let ctx = TranslationContext {
                        paper_title: &doc.title,
                        abstract_text: abstract_text.as_deref(),
                        section_heading: heading,
                        previous_paragraph: None,
                        glossary,
                        introduced_terms: &introduced,
                    };
                    let id = section.heading_id();
                    progress.started(&id);
                    let result = self
                        .translate_one(doc, &id, heading, &terms, &ctx, options)
                        .await?;
                    progress.finished(BlockReport {
                        block_id: id,
                        result,
                    });
                }
                introduced.extend(terms.iter().map(|t| t.key()));
            }
            for block in &section.blocks {
                let Some(text) = block.translatable_text() else {
                    // A figure without a caption may still have labels.
                    if index == target && !block.labels().is_empty() {
                        let ctx = FigureContext {
                            paper_title: &doc.title,
                            caption: None,
                            context: previous,
                            glossary,
                        };
                        self.translate_labels(doc, block.labels(), &ctx, options, &mut progress)
                            .await?;
                    }
                    continue;
                };
                let terms = glossary::relevant(glossary, text);
                if index == target {
                    let ctx = TranslationContext {
                        paper_title: &doc.title,
                        abstract_text: abstract_text.as_deref(),
                        section_heading: &section.heading,
                        previous_paragraph: previous,
                        glossary,
                        introduced_terms: &introduced,
                    };
                    progress.started(block.id());
                    let result = self
                        .translate_one(doc, block.id(), text, &terms, &ctx, options)
                        .await?;
                    progress.finished(BlockReport {
                        block_id: block.id().to_owned(),
                        result,
                    });
                }
                if index == target && !block.labels().is_empty() {
                    let ctx = FigureContext {
                        paper_title: &doc.title,
                        caption: Some(text),
                        context: previous,
                        glossary,
                    };
                    self.translate_labels(doc, block.labels(), &ctx, options, &mut progress)
                        .await?;
                }
                introduced.extend(terms.iter().map(|t| t.key()));
                previous = Some(text);
            }
        }
        Ok(progress.reports)
    }

    async fn translate_one(
        &self,
        doc: &Document,
        block_id: &str,
        text: &str,
        terms: &[&GlossaryTerm],
        ctx: &TranslationContext<'_>,
        options: TranslateOptions,
    ) -> Result<BlockResult, PipelineError> {
        if let Some(existing) =
            library::get_translation(self.store(), &doc.doc_id, block_id).await?
        {
            let human = existing.origin == TranslationOrigin::Human;
            if human && !(options.retranslate && options.user_confirmed_overwrite) {
                return Ok(BlockResult::KeptHuman);
            }
            if !options.retranslate {
                return Ok(BlockResult::AlreadyTranslated);
            }
        }

        let config = self.translator.config();
        let model_id = self.model_id();
        let prompt_version = self.prompt_version();
        let prompt_version = prompt_version.as_str();
        let snapshot = glossary::snapshot_hash(terms, ctx.introduced_terms);
        let key = TranslationKeyParts {
            source_text: text,
            glossary_snapshot_hash: &snapshot,
            model_id: &self.cache_model_id(),
            prompt_version,
            mode: config.mode,
        }
        .key();

        if let Some(cached) = cache::get_translation(self.store(), &key).await? {
            tracing::debug!(block_id, "translation cache hit");
            let saved = self
                .save(
                    &MachineTranslation {
                        doc_id: &doc.doc_id,
                        block_id,
                        text: &cached,
                        model: &model_id,
                        prompt_version,
                        mode: config.mode,
                        status: TranslationStatus::Ok,
                    },
                    options,
                )
                .await?;
            return Ok(match saved {
                SaveOutcome::Saved => BlockResult::Translated {
                    status: TranslationStatus::Ok,
                    from_cache: true,
                    attempts: 0,
                    issues: Vec::new(),
                },
                SaveOutcome::KeptHuman => BlockResult::KeptHuman,
            });
        }

        let mut outcome = self.translator.translate_text(text, ctx).await?;
        tracing::info!(
            block_id,
            attempts = outcome.attempts,
            status = outcome.status.as_str(),
            "translated"
        );
        if outcome.attempts > 0 {
            record_usage(
                self.store(),
                &doc.doc_id,
                self.translator.provider_name(),
                &config.model,
                &outcome.model,
                &outcome.usage,
            )
            .await?;
        }
        let issues = self.review(doc, block_id, text, ctx, &mut outcome).await?;
        let Some(translated) = outcome.text.as_deref() else {
            return Ok(BlockResult::Failed {
                problems: outcome.problems,
            });
        };
        if outcome.status == TranslationStatus::Ok && outcome.attempts > 0 {
            cache::put_translation(self.store(), &key, translated).await?;
        }
        let saved = self
            .save(
                &MachineTranslation {
                    doc_id: &doc.doc_id,
                    block_id,
                    text: translated,
                    model: &qualified(self.translator.provider_name(), &outcome.model),
                    prompt_version,
                    mode: outcome.mode,
                    status: outcome.status,
                },
                options,
            )
            .await?;
        Ok(match saved {
            SaveOutcome::Saved => BlockResult::Translated {
                status: outcome.status,
                from_cache: false,
                attempts: outcome.attempts,
                issues,
            },
            SaveOutcome::KeptHuman => BlockResult::KeptHuman,
        })
    }

    /// Translates the labels of one figure with the figure agent, if there is one.
    async fn translate_labels(
        &self,
        doc: &Document,
        labels: &[FigureLabel],
        ctx: &FigureContext<'_>,
        options: TranslateOptions,
        progress: &mut Progress<impl FnMut(TranslateEvent)>,
    ) -> Result<(), PipelineError> {
        let Some(figure) = &self.figure else {
            return Ok(());
        };
        // Labels that keep their translation are reported first; the rest are sent.
        let mut pending: Vec<FigureLabel> = Vec::new();
        for label in labels {
            let kept = match library::get_translation(self.store(), &doc.doc_id, &label.id).await? {
                Some(existing) if existing.origin == TranslationOrigin::Human => {
                    (!(options.retranslate && options.user_confirmed_overwrite))
                        .then_some(BlockResult::KeptHuman)
                }
                Some(_) if !options.retranslate => Some(BlockResult::AlreadyTranslated),
                _ => None,
            };
            match kept {
                Some(result) => {
                    progress.started(&label.id);
                    progress.finished(BlockReport {
                        block_id: label.id.clone(),
                        result,
                    });
                }
                None => pending.push(label.clone()),
            }
        }
        for label in &pending {
            progress.started(&label.id);
        }
        // Tables repeat their words: each text is sent once.
        let mut ids: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut firsts: Vec<FigureLabel> = Vec::new();
        for label in pending {
            let same = ids.entry(label.text.clone()).or_default();
            same.push(label.id.clone());
            if same.len() == 1 {
                firsts.push(label);
            }
        }
        for batch in firsts.chunks(MAX_LABELS) {
            self.translate_label_batch(figure, doc, batch, &ids, ctx, options, progress)
                .await?;
        }
        Ok(())
    }

    /// Translates `pending`, labels with different texts, in one request. `ids` has every
    /// label with each text: they all take its translation.
    #[allow(clippy::too_many_arguments)] // The parts of one step of `translate_labels`.
    async fn translate_label_batch(
        &self,
        figure: &FigureTranslator<P>,
        doc: &Document,
        pending: &[FigureLabel],
        ids: &BTreeMap<String, Vec<String>>,
        ctx: &FigureContext<'_>,
        options: TranslateOptions,
        progress: &mut Progress<impl FnMut(TranslateEvent)>,
    ) -> Result<(), PipelineError> {
        let ids_of = |label: &FigureLabel| {
            let same = ids.get(&label.text).cloned();
            same.unwrap_or_else(|| vec![label.id.clone()])
        };
        let config = figure.config();
        let model_id = qualified(figure.provider_name(), &config.model);
        let prompt_version = format!("figure{}", figure.prompt_version());
        let texts: Vec<&str> = pending.iter().map(|l| l.text.as_str()).collect();
        let terms = glossary::relevant(ctx.glossary, &texts.join("\n"));
        let all_terms: BTreeSet<String> = terms.iter().map(|t| t.key()).collect();
        let snapshot = glossary::snapshot_hash(&terms, &all_terms);
        let source = serde_json::json!({
            "caption": ctx.caption,
            "context": ctx.context,
            "labels": texts,
        })
        .to_string();
        let key = TranslationKeyParts {
            source_text: &source,
            glossary_snapshot_hash: &snapshot,
            model_id: &model_id,
            prompt_version: &prompt_version,
            mode: config.mode,
        }
        .key();

        let cached: Option<Vec<String>> = cache::get_translation(self.store(), &key)
            .await?
            .and_then(|json| serde_json::from_str(&json).ok())
            .filter(|list: &Vec<String>| list.len() == pending.len());
        if let Some(cached) = cached {
            tracing::debug!(labels = pending.len(), "figure cache hit");
            for (label, text) in pending.iter().zip(&cached) {
                for block_id in ids_of(label) {
                    let saved = self
                        .save(
                            &MachineTranslation {
                                doc_id: &doc.doc_id,
                                block_id: &block_id,
                                text,
                                model: &model_id,
                                prompt_version: &prompt_version,
                                mode: config.mode,
                                status: TranslationStatus::Ok,
                            },
                            options,
                        )
                        .await?;
                    progress.finished(BlockReport {
                        block_id,
                        result: match saved {
                            SaveOutcome::Saved => BlockResult::Translated {
                                status: TranslationStatus::Ok,
                                from_cache: true,
                                attempts: 0,
                                issues: Vec::new(),
                            },
                            SaveOutcome::KeptHuman => BlockResult::KeptHuman,
                        },
                    });
                }
            }
            return Ok(());
        }

        let outcome = figure.translate_labels(pending, ctx).await?;
        tracing::info!(
            labels = pending.len(),
            attempts = outcome.attempts,
            "translated figure labels"
        );
        if outcome.attempts > 0 {
            record_usage(
                self.store(),
                &doc.doc_id,
                figure.provider_name(),
                &config.model,
                &outcome.model,
                &outcome.usage,
            )
            .await?;
        }
        let all_ok = outcome
            .labels
            .iter()
            .all(|l| l.status == TranslationStatus::Ok && l.text.is_some());
        if all_ok && outcome.attempts > 0 {
            let list: Vec<&str> = outcome
                .labels
                .iter()
                .filter_map(|l| l.text.as_deref())
                .collect();
            if let Ok(json) = serde_json::to_string(&list) {
                cache::put_translation(self.store(), &key, &json).await?;
            }
        }
        let model = qualified(figure.provider_name(), &outcome.model);
        for (label, result) in pending.iter().zip(outcome.labels) {
            for block_id in ids_of(label) {
                let Some(text) = result.text.as_deref() else {
                    progress.finished(BlockReport {
                        block_id,
                        result: BlockResult::Failed {
                            problems: result.problems.clone(),
                        },
                    });
                    continue;
                };
                let saved = self
                    .save(
                        &MachineTranslation {
                            doc_id: &doc.doc_id,
                            block_id: &block_id,
                            text,
                            model: &model,
                            prompt_version: &prompt_version,
                            mode: outcome.mode,
                            status: result.status,
                        },
                        options,
                    )
                    .await?;
                progress.finished(BlockReport {
                    block_id,
                    result: match saved {
                        SaveOutcome::Saved => BlockResult::Translated {
                            status: result.status,
                            from_cache: false,
                            attempts: outcome.attempts,
                            issues: Vec::new(),
                        },
                        SaveOutcome::KeptHuman => BlockResult::KeptHuman,
                    },
                });
            }
        }
        Ok(())
    }

    /// Runs the Reviewer, if there is one, on a translation that passed every check,
    /// and puts its result into `outcome`. Returns the issues it found.
    async fn review(
        &self,
        doc: &Document,
        block_id: &str,
        source: &str,
        ctx: &TranslationContext<'_>,
        outcome: &mut TranslationOutcome,
    ) -> Result<Vec<ReviewIssue>, PipelineError> {
        let (Some(reviewer), Some(translated)) = (&self.reviewer, outcome.text.as_deref()) else {
            return Ok(Vec::new());
        };
        if outcome.status != TranslationStatus::Ok || outcome.attempts == 0 {
            return Ok(Vec::new());
        }
        let review = reviewer.review(source, translated, ctx).await?;
        tracing::info!(
            block_id,
            attempts = review.attempts,
            status = review.status.as_str(),
            issues = review.issues.len(),
            "reviewed"
        );
        record_usage(
            self.store(),
            &doc.doc_id,
            reviewer.provider_name(),
            &reviewer.config().model,
            &review.model,
            &review.usage,
        )
        .await?;
        self.propose_review_terms(&review.terms).await?;
        outcome.text = Some(review.text);
        outcome.status = review.status;
        outcome.attempts += review.attempts;
        outcome.problems = review.problems;
        Ok(review.issues)
    }

    /// Stores the Reviewer's new terms as `pending`, for the user to approve. A term already
    /// in the glossary is skipped whatever its status: the user has decided on it, or still
    /// has to.
    async fn propose_review_terms(&self, terms: &[TermInput]) -> Result<(), PipelineError> {
        if terms.is_empty() {
            return Ok(());
        }
        let store = self.store();
        let known: BTreeSet<String> = glossary_storage::list_terms(store, None)
            .await?
            .iter()
            .map(|t| t.to_glossary_term().key())
            .collect();
        for term in terms {
            if !known.contains(&GlossaryTerm::keep_english(term.source_term.as_str()).key()) {
                glossary_storage::propose_term(store, term, REVIEW_PROPOSED_BY).await?;
            }
        }
        Ok(())
    }

    async fn save(
        &self,
        translation: &MachineTranslation<'_>,
        options: TranslateOptions,
    ) -> Result<SaveOutcome, PipelineError> {
        let confirmed = options.retranslate && options.user_confirmed_overwrite;
        Ok(library::save_machine_translation(self.store(), translation, confirmed).await?)
    }
}

/// Records the tokens and, if the price of the model is known, the estimated cost.
/// `configured` is the model asked for, `answered_by` the one the provider reported.
async fn record_usage(
    store: &Store,
    doc_id: &str,
    provider: &str,
    configured: &str,
    answered_by: &str,
    usage: &Usage,
) -> Result<(), LibraryError> {
    let cost_usd = provider.parse::<ProviderKind>().ok().and_then(|kind| {
        prices::cost_usd(kind, configured, usage)
            .or_else(|| prices::cost_usd(kind, answered_by, usage))
    });
    library::record_usage(
        store,
        &UsageRecord {
            provider,
            model: answered_by,
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            cost_usd,
            doc_id: Some(doc_id),
        },
    )
    .await
}

fn qualified(provider: &str, model: &str) -> String {
    format!("{provider}::{model}")
}

/// How many units of `section` are translated: its heading, if any, its blocks and, with
/// a figure agent, the labels of its figures.
fn unit_count(section: &Section, labels: bool) -> usize {
    let blocks = section
        .blocks
        .iter()
        .filter(|b| b.translatable_text().is_some())
        .count();
    let labels = if labels {
        section.blocks.iter().map(|b| b.labels().len()).sum()
    } else {
        0
    };
    usize::from(section.translatable_heading().is_some()) + blocks + labels
}

/// The text of the abstract section, if the paper has one.
fn abstract_text(doc: &Document) -> Option<String> {
    let section = doc
        .sections
        .iter()
        .find(|s| s.heading.trim().eq_ignore_ascii_case(ABSTRACT_HEADING))?;
    let parts: Vec<&str> = section
        .blocks
        .iter()
        .filter_map(Block::translatable_text)
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}
