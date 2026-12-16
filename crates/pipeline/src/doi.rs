//! Import by DOI or PMCID (architecture.md, section 5.1).
//!
//! A PMCID is read from PubMed Central as JATS XML. A DOI is looked up on OpenAlex:
//! a paper in PubMed Central is read from there, a paper on arXiv through the arXiv
//! import, and anything else is reported with where an open copy may be read.

use std::future::Future;

use crate::pdf::{PageProgress, Sidecar, SidecarError};
use paperz_core::academic::{AcademicClient, AcademicError, PaperId, Work};
use paperz_core::arxiv::{ArxivClient, Fetch};
use paperz_core::jats::{self, JatsImport, JatsImportError};
use paperz_core::library::Library;

use crate::arxiv::{ArxivImportError, ImportedPaper, import_arxiv};

/// The DOI prefix arXiv registers its papers under (`10.48550/arXiv.2106.09685`).
const ARXIV_DOI_PREFIX: &str = "10.48550/arxiv.";

#[derive(Debug, thiserror::Error)]
pub enum DoiImportError {
    #[error(transparent)]
    Academic(#[from] AcademicError),
    #[error(transparent)]
    Jats(#[from] JatsImportError),
    #[error(transparent)]
    Arxiv(#[from] ArxivImportError),
    /// The paper exists, but neither PubMed Central nor arXiv has its full text.
    #[error("no open full text of {title:?} in PubMed Central or on arXiv")]
    NoOpenFullText {
        title: String,
        /// Where an open copy may be read, if OpenAlex knows one.
        open_url: Option<String>,
    },
}

/// A paper imported by DOI or PMCID.
#[derive(Debug, Clone)]
pub enum DoiImported {
    Jats(Box<JatsImport>),
    Arxiv(ImportedPaper),
}

/// Imports the paper `input` names: a DOI (`10.…`, `doi:…`, a doi.org link) or a PMCID
/// (`PMC…`, a PMC or Europe PMC link).
///
/// `start_sidecar` and `on_progress` are only used when the paper is on arXiv as a PDF
/// only, as in [`import_arxiv`].
pub async fn import_doi<A, P, S>(
    library: &Library,
    arxiv: &ArxivClient<A>,
    academic: &AcademicClient<P>,
    input: &str,
    start_sidecar: impl FnOnce() -> S,
    on_progress: impl FnMut(PageProgress),
) -> Result<DoiImported, DoiImportError>
where
    A: Fetch,
    P: Fetch,
    S: Future<Output = Result<Sidecar, SidecarError>>,
{
    let doi = match PaperId::parse(input)? {
        PaperId::Pmcid(pmcid) => {
            let import = jats::import_pmc(library, academic, &pmcid, None).await?;
            return Ok(DoiImported::Jats(Box::new(import)));
        }
        PaperId::Doi(doi) => doi,
    };
    if let Some(id) = arxiv_of_doi(&doi) {
        let paper = import_arxiv(library, arxiv, id, start_sidecar, on_progress).await?;
        return Ok(DoiImported::Arxiv(paper));
    }
    let work = academic.work(&doi).await?;
    if let Some(pmcid) = &work.pmcid {
        match jats::import_pmc(library, academic, pmcid, Some(&work)).await {
            Ok(import) => return Ok(DoiImported::Jats(Box::new(import))),
            // PMC lists the paper but has no open text of it: try arXiv.
            Err(JatsImportError::Academic(AcademicError::NotFound { .. })) => {
                tracing::debug!(pmcid, "no open full text in PubMed Central");
            }
            Err(e) => return Err(e.into()),
        }
    }
    if let Some(id) = &work.arxiv {
        let paper = import_arxiv(library, arxiv, id, start_sidecar, on_progress).await?;
        return Ok(DoiImported::Arxiv(paper));
    }
    Err(no_full_text(work))
}

fn no_full_text(work: Work) -> DoiImportError {
    DoiImportError::NoOpenFullText {
        title: work.title,
        open_url: work.open_url,
    }
}

/// The arXiv ID in a DOI that arXiv registered, e.g. `2106.09685`.
fn arxiv_of_doi(doi: &str) -> Option<&str> {
    let prefix = doi.get(..ARXIV_DOI_PREFIX.len())?;
    prefix
        .eq_ignore_ascii_case(ARXIV_DOI_PREFIX)
        .then(|| &doi[ARXIV_DOI_PREFIX.len()..])
        .filter(|id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arxiv_dois_give_their_arxiv_id() {
        assert_eq!(
            arxiv_of_doi("10.48550/arXiv.2106.09685"),
            Some("2106.09685")
        );
        assert_eq!(
            arxiv_of_doi("10.48550/ARXIV.2106.09685"),
            Some("2106.09685")
        );
        assert_eq!(arxiv_of_doi("10.48550/arXiv."), None);
        assert_eq!(arxiv_of_doi("10.1371/journal.pone.0123456"), None);
        assert_eq!(arxiv_of_doi("10.4"), None);
    }
}
