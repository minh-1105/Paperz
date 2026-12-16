//! What a caller shows the user after an import.

use schemars::JsonSchema;
use serde::Serialize;

use paperz_core::jats::{JatsImport, JatsOrigin};

use crate::arxiv::ImportedPaper;
use crate::doi::DoiImported;
use crate::pdf::PdfImport;

/// The outcome of one import, for display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ImportSummary {
    pub doc_id: String,
    pub title: String,
    /// The text was read from a PDF, so its layout may be imperfect.
    pub from_pdf: bool,
    pub sections: usize,
    /// Translations of an earlier import that followed their text to another block.
    pub moved: usize,
    /// Translations of an earlier import whose text is gone or changed; set aside, not deleted.
    pub outdated: usize,
    /// What the parser could not read well.
    pub warnings: Vec<String>,
}

impl ImportSummary {
    pub fn of_arxiv(paper: &ImportedPaper) -> Self {
        match paper {
            ImportedPaper::Latex(import) => Self {
                doc_id: import.document.doc_id.clone(),
                title: import.document.title.clone(),
                from_pdf: false,
                sections: import.document.sections.len(),
                moved: import.translations.moved,
                outdated: import.translations.outdated,
                warnings: import.warnings.iter().map(ToString::to_string).collect(),
            },
            ImportedPaper::Pdf { import, .. } => Self::of_pdf(import),
        }
    }

    pub fn of_pdf(import: &PdfImport) -> Self {
        Self {
            doc_id: import.document.doc_id.clone(),
            title: import.document.title.clone(),
            from_pdf: true,
            sections: import.document.sections.len(),
            moved: import.translations.moved,
            outdated: import.translations.outdated,
            warnings: import.warnings.iter().map(|w| w.message.clone()).collect(),
        }
    }

    pub fn of_doi(paper: &DoiImported) -> Self {
        match paper {
            DoiImported::Jats(import) => Self::of_jats(import),
            DoiImported::Arxiv(paper) => Self::of_arxiv(paper),
        }
    }

    /// Figures that could not be downloaded, and a text-only copy, are reported as warnings.
    pub fn of_jats(import: &JatsImport) -> Self {
        let mut warnings: Vec<String> = import.warnings.iter().map(ToString::to_string).collect();
        if import.origin == JatsOrigin::EuropePmc {
            warnings.push(
                "PubMed Central had no copy with figures; the text is from Europe PMC".to_owned(),
            );
        } else if !import.missing_figures.is_empty() {
            warnings.push(format!(
                "figures that could not be downloaded: {}",
                import.missing_figures.join(", ")
            ));
        }
        Self {
            doc_id: import.document.doc_id.clone(),
            title: import.document.title.clone(),
            from_pdf: false,
            sections: import.document.sections.len(),
            moved: import.translations.moved,
            outdated: import.translations.outdated,
            warnings,
        }
    }
}
