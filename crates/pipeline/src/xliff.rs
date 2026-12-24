//! A paper's translations as an XLIFF 2.1 file for translation tools outside PaperZ, and
//! the targets of such a file saved back as the user's translations
//! (`core::export::xliff`).

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use paperz_core::edits::{HumanSave, HumanTranslation, save_human_translation};
use paperz_core::export::xliff::{self, XliffError, XliffProblem};
use paperz_core::layout::Layout;
use paperz_core::library::{self, Library, LibraryError};
use paperz_core::paths::InvalidDocId;
use paperz_core::placeholder::PlaceholderIssue;
use paperz_core::schema::Document;
use paperz_core::translation::TranslationOrigin;
use schemars::JsonSchema;
use serde::Serialize;

use crate::pdf_project::EditConflict;

/// The largest XLIFF file read.
pub const MAX_XLIFF_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum XliffExportError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error(transparent)]
    DocId(#[from] InvalidDocId),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
}

/// Writes the XLIFF of paper `doc_id` with its current translations to `dest`.
pub async fn export_xliff(
    library: &Library,
    doc_id: &str,
    dest: &Path,
) -> Result<(), XliffExportError> {
    let doc = library.load_document(doc_id).await?;
    let translations = library::translations_for_doc(library.store(), doc_id).await?;
    // Only a paper read from a PDF has one; a layout that cannot be read is left out.
    let layout = Layout::load(&library.paths().layout(doc_id)?).unwrap_or_else(|e| {
        tracing::warn!("layout of {doc_id} not read for XLIFF: {e}");
        None
    });
    fs::write(dest, xliff::write(&doc, &translations, layout.as_ref()))?;
    Ok(())
}

/// What [`import_xliff`] did with the units of the file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct ImportXliff {
    /// Units whose target was saved as their translation (yours).
    pub saved: Vec<String>,
    /// Units whose target is the translation they have, or the one the file was written with.
    pub unchanged: usize,
    /// Units with a new target whose translation you also changed in PaperZ since the file
    /// was written: nothing was saved; import again with their IDs in `overwrite` to keep it.
    pub conflicts: Vec<EditConflict>,
    /// Units whose target could not be saved, and why.
    pub rejected: Vec<XliffRejected>,
}

#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct XliffRejected {
    pub id: String,
    pub problem: ImportProblem,
}

/// Why a target was not saved.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImportProblem {
    /// The paper has no unit with this ID to translate.
    NotInPaper,
    Unreadable {
        problem: XliffProblem,
    },
    /// The target breaks the unit's placeholders.
    Placeholders {
        issues: Vec<PlaceholderIssue>,
    },
    Empty,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportXliffError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error("file error: {0}")]
    Io(#[from] io::Error),
    #[error("the file is larger than {MAX_XLIFF_BYTES} bytes")]
    TooLarge,
    #[error(transparent)]
    Xliff(#[from] XliffError),
    /// The file was not written for this paper.
    #[error("the file is for another paper")]
    OtherPaper,
}

/// Saves the targets of the XLIFF file at `source` as the translations of paper `doc_id`,
/// `origin = human`. The file must be one PaperZ wrote for this paper (its `<file original>`
/// is the doc ID). A target equal to the unit's translation, or to the one the file was
/// written with, is left. A unit whose translation is a human one that changed in PaperZ
/// since is a conflict and is not saved, unless its ID is in `overwrite`. A target that
/// breaks the unit's placeholders, or has an inline code PaperZ did not write, is reported.
pub async fn import_xliff(
    library: &Library,
    doc_id: &str,
    source: &Path,
    overwrite: &BTreeSet<String>,
) -> Result<ImportXliff, ImportXliffError> {
    if fs::metadata(source)?.len() > MAX_XLIFF_BYTES {
        return Err(ImportXliffError::TooLarge);
    }
    let files = xliff::read(&fs::read_to_string(source)?)?;
    if files.is_empty() || files.iter().any(|f| f.original.as_deref() != Some(doc_id)) {
        return Err(ImportXliffError::OtherPaper);
    }
    let doc = library.load_document(doc_id).await?;
    let units = translatable(&doc);
    let mut current = library::translations_for_doc(library.store(), doc_id).await?;
    let same = |a: &str, b: &str| a.split_whitespace().eq(b.split_whitespace());
    let mut out = ImportXliff::default();
    for unit in files.into_iter().flat_map(|f| f.units) {
        let reject = |problem| XliffRejected {
            id: unit.id.clone(),
            problem,
        };
        if !units.contains(&unit.id) {
            out.rejected.push(reject(ImportProblem::NotInPaper));
            continue;
        }
        let text = match unit.target {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(problem) => {
                out.rejected
                    .push(reject(ImportProblem::Unreadable { problem }));
                continue;
            }
        };
        if text.trim().is_empty() {
            out.rejected.push(reject(ImportProblem::Empty));
            continue;
        }
        let now = current.get(&unit.id);
        if unit.exported.as_deref().is_some_and(|e| same(e, &text))
            || now.is_some_and(|c| same(&c.text, &text))
        {
            out.unchanged += 1;
            continue;
        }
        let replaces = match now {
            Some(c) if c.origin == TranslationOrigin::Human => {
                if unit.exported.as_deref() == Some(c.text.as_str()) || overwrite.contains(&unit.id)
                {
                    Some(c.text.clone())
                } else {
                    out.conflicts.push(EditConflict {
                        id: unit.id.clone(),
                        current: c.text.clone(),
                        edited: text,
                    });
                    continue;
                }
            }
            _ => None,
        };
        let save = HumanTranslation {
            doc_id,
            block_id: &unit.id,
            text: text.trim(),
            replaces: replaces.as_deref(),
            from_set_aside: None,
        };
        match save_human_translation(library.store(), &save).await? {
            HumanSave::Saved => {
                if let Some(saved) =
                    library::get_translation(library.store(), doc_id, &unit.id).await?
                {
                    current.insert(unit.id.clone(), saved);
                }
                out.saved.push(unit.id);
            }
            HumanSave::KeptHuman { current } => out.conflicts.push(EditConflict {
                id: unit.id,
                current,
                edited: text,
            }),
            HumanSave::Rejected { issues } => out
                .rejected
                .push(reject(ImportProblem::Placeholders { issues })),
            HumanSave::Empty => out.rejected.push(reject(ImportProblem::Empty)),
        }
    }
    Ok(out)
}

/// The IDs of the units of `doc` that are translated: headings, paragraphs, captions and
/// figure labels.
fn translatable(doc: &Document) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for section in &doc.sections {
        if section.translatable_heading().is_some() {
            out.insert(section.heading_id());
        }
        for block in &section.blocks {
            if block.translatable_text().is_some() {
                out.insert(block.id().to_owned());
            }
            out.extend(block.labels().iter().map(|l| l.id.clone()));
        }
    }
    out
}
