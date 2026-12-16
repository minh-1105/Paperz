//! Import by DOI or PMCID, with recorded responses.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use paperz_core::academic::{AcademicClient, AcademicError, urls};
use paperz_core::arxiv::{ArxivClient, ArxivError, Fetch, FetchResponse};
use paperz_core::library::Library;
use paperz_core::schema::SourceKind;
use paperz_pipeline::doi::{DoiImportError, DoiImported, import_doi};
use paperz_pipeline::pdf::{Sidecar, SidecarError};
use paperz_pipeline::summary::ImportSummary;

const ARTICLE: &str = include_str!("../../../tests/fixtures/pmc-13624498/article.xml");
const VERSION_JSON: &str = include_str!("../../../tests/fixtures/pmc-13624498/version.json");
const OPENALEX: &str = include_str!("../../../tests/fixtures/pmc-13624498/openalex.json");
const PMCID: &str = "PMC13624498";
const DOI: &str = "10.12688/wellcomeopenres.26477.2";

#[derive(Default)]
struct Recorded {
    responses: HashMap<String, FetchResponse>,
    requests: Mutex<Vec<String>>,
}

impl Recorded {
    fn with(mut self, url: String, status: u16, body: &[u8]) -> Self {
        let body = body.to_vec();
        self.responses.insert(url, FetchResponse { status, body });
        self
    }

    fn requests(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
}

impl Fetch for Recorded {
    async fn get(&self, url: &str, _max: u64) -> Result<FetchResponse, ArxivError> {
        self.requests
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(url.to_owned());
        self.responses
            .get(url)
            .cloned()
            .ok_or_else(|| ArxivError::Network(format!("unrecorded URL {url}")))
    }
}

/// PMC's datasets with the article; its figures fail to download.
fn pmc() -> Recorded {
    let folder = format!("{PMCID}.1");
    let listing = format!(
        "<ListBucketResult><CommonPrefixes><Prefix>{folder}/</Prefix></CommonPrefixes></ListBucketResult>"
    );
    Recorded::default()
        .with(urls::pmc_versions(PMCID), 200, listing.as_bytes())
        .with(
            urls::pmc_file(&format!("{folder}/{folder}.json")),
            200,
            VERSION_JSON.as_bytes(),
        )
        .with(
            urls::pmc_file(&format!("{folder}/{folder}.xml")),
            200,
            ARTICLE.as_bytes(),
        )
}

async fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    (dir, library)
}

fn arxiv() -> ArxivClient<Recorded> {
    ArxivClient::with_fetch(Recorded::default(), Duration::ZERO)
}

async fn no_sidecar() -> Result<Sidecar, SidecarError> {
    Err(SidecarError::NotSetUp)
}

async fn import(
    library: &Library,
    academic: &AcademicClient<Recorded>,
    input: &str,
) -> Result<DoiImported, DoiImportError> {
    import_doi(library, &arxiv(), academic, input, no_sidecar, |_| {}).await
}

#[tokio::test]
async fn a_doi_in_pubmed_central_is_read_as_jats() {
    let (_dir, library) = library().await;
    let academic =
        AcademicClient::with_fetch(pmc().with(urls::openalex(DOI), 200, OPENALEX.as_bytes()));
    let imported = import(&library, &academic, &format!("https://doi.org/{DOI}"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let DoiImported::Jats(jats) = &imported else {
        panic!("{imported:?}");
    };
    assert_eq!(jats.document.source.kind, SourceKind::Jats);
    assert_eq!(jats.document.source.reference, PMCID);

    let summary = ImportSummary::of_doi(&imported);
    assert!(summary.title.starts_with("Surveillance-Driven"));
    assert!(!summary.from_pdf);
    assert!(
        summary
            .warnings
            .iter()
            .any(|w| w.contains("could not be downloaded")),
        "{:?}",
        summary.warnings
    );
}

#[tokio::test]
async fn a_pmcid_skips_openalex() {
    let (_dir, library) = library().await;
    let academic = AcademicClient::with_fetch(pmc());
    let imported = import(&library, &academic, "pmc13624498")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(imported, DoiImported::Jats(_)));
}

#[tokio::test]
async fn a_doi_without_open_full_text_says_where_to_read_it() {
    let (_dir, library) = library().await;
    let doi = "10.1000/closed";
    let work = br#"{"title": "A Closed Paper", "ids": {},
        "best_oa_location": {"landing_page_url": "https://example.org/closed"}}"#;
    let fetch = Recorded::default().with(urls::openalex(doi), 200, work);
    let academic = AcademicClient::with_fetch(fetch);
    let err = import(&library, &academic, doi).await;
    match err {
        Err(DoiImportError::NoOpenFullText { title, open_url }) => {
            assert_eq!(title, "A Closed Paper");
            assert_eq!(open_url.as_deref(), Some("https://example.org/closed"));
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn unknown_dois_and_bad_input_are_errors() {
    let (_dir, library) = library().await;
    let doi = "10.1000/unknown";
    let academic =
        AcademicClient::with_fetch(Recorded::default().with(urls::openalex(doi), 404, b""));
    let err = import(&library, &academic, doi).await;
    assert!(matches!(
        err,
        Err(DoiImportError::Academic(AcademicError::NotFound { .. }))
    ));
    let err = import(&library, &academic, "not a doi").await;
    assert!(matches!(
        err,
        Err(DoiImportError::Academic(AcademicError::InvalidId(_)))
    ));
}

#[tokio::test]
async fn pmc_without_open_text_falls_back_to_arxiv() {
    let (_dir, library) = library().await;
    let doi = "10.1000/both";
    let work = format!(
        r#"{{"title": "T", "ids": {{"pmcid": "https://www.ncbi.nlm.nih.gov/pmc/articles/{PMCID}"}},
            "locations": [{{"landing_page_url": "https://arxiv.org/abs/2401.00001"}}]}}"#
    );
    let fetch = Recorded::default()
        .with(urls::openalex(doi), 200, work.as_bytes())
        .with(
            urls::pmc_versions(PMCID),
            200,
            b"<ListBucketResult></ListBucketResult>",
        )
        .with(urls::europe_pmc(PMCID), 404, b"");
    let academic = AcademicClient::with_fetch(fetch);
    let arxiv = arxiv();
    let err = import_doi(&library, &arxiv, &academic, doi, no_sidecar, |_| {}).await;
    // The arXiv client has nothing recorded, so the import fails there: what matters is
    // that it was asked for 2401.00001.
    assert!(matches!(err, Err(DoiImportError::Arxiv(_))), "{err:?}");
    let asked = arxiv.fetch().requests();
    assert!(asked.iter().any(|u| u.contains("2401.00001")), "{asked:?}");
}
