//! Importing from arXiv, with or without LaTeX source (architecture.md, section 5.1).

use std::future::Future;

use paperz_core::arxiv::{self, ArxivClient, ArxivError, ArxivImport, ArxivMetadata, Fetch};
use paperz_core::library::Library;

use crate::figure_files;
use crate::pdf::{self, PageProgress, PdfError, PdfImport, Sidecar, SidecarError};

/// Errors importing from arXiv.
#[derive(Debug, thiserror::Error)]
pub enum ArxivImportError {
    #[error(transparent)]
    Arxiv(#[from] ArxivError),
    #[error(transparent)]
    Pdf(#[from] PdfError),
}

/// A paper imported from arXiv.
#[derive(Debug, Clone)]
pub enum ImportedPaper {
    Latex(Box<ArxivImport>),
    /// arXiv has no LaTeX source for this paper.
    Pdf {
        import: Box<PdfImport>,
        metadata: ArxivMetadata,
    },
}

/// Imports a paper from arXiv: from its LaTeX source, or from the PDF if arXiv has
/// nothing else.
///
/// `start_sidecar` is only called for a PDF, or for LaTeX source with figures kept as PDF
/// files (to read the words drawn in them, [`figure_files`]), as starting Python takes
/// seconds. The sidecar is stopped again after the import. `on_progress` is only called
/// for a PDF.
pub async fn import_arxiv<F, S>(
    library: &Library,
    client: &ArxivClient<F>,
    input: &str,
    start_sidecar: impl FnOnce() -> S,
    on_progress: impl FnMut(PageProgress),
) -> Result<ImportedPaper, ArxivImportError>
where
    F: Fetch,
    S: Future<Output = Result<Sidecar, SidecarError>>,
{
    let download = arxiv::download(client, input).await?;
    let Some(bytes) = download.pdf()? else {
        let import = arxiv::import_latex_with(library, download, |dir, doc| {
            let dir = dir.to_owned();
            async move { figure_files::finish_import(library, start_sidecar, &dir, doc).await }
        })
        .await?;
        return Ok(ImportedPaper::Latex(Box::new(import)));
    };
    let (id, metadata) = (&download.id, &download.metadata);
    let sidecar = start_sidecar().await.map_err(PdfError::from)?;
    let import = pdf::import_arxiv_pdf(library, &sidecar, id, metadata, &bytes, on_progress).await;
    sidecar.close().await;
    Ok(ImportedPaper::Pdf {
        import: Box::new(import?),
        metadata: metadata.clone(),
    })
}
