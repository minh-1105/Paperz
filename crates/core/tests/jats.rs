use paperz_core::jats::{self, JatsMeta, JatsWarning};
use paperz_core::schema::Block;

const ARTICLE: &str = include_str!("../../../tests/fixtures/pmc-13624498/article.xml");

#[test]
fn real_article_snapshot() {
    let parsed = jats::parse(
        ARTICLE,
        JatsMeta {
            doc_id: "sha256:test".into(),
            source_ref: "PMC13624498".into(),
        },
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let doc = &parsed.document;
    assert!(
        doc.title
            .starts_with("Surveillance-Driven Machine Learning")
    );
    assert!(!doc.authors.is_empty());
    assert!(!doc.references.is_empty());
    assert!(!parsed.graphics.is_empty());
    // No raw markup left in translatable text, and every placeholder resolves.
    for section in &doc.sections {
        for block in &section.blocks {
            if let Some(text) = block.translatable_text() {
                assert!(!text.contains('<') || text.contains("< "), "{text}");
                for id in paperz_core::placeholder::tokens(text) {
                    assert!(
                        doc.placeholders.contains_key(&id.to_string()),
                        "{id} in {text}"
                    );
                }
            }
            if let Block::Figure { asset, .. } = block {
                assert!(asset.is_some(), "{block:?}");
            }
        }
    }
    // Peer-review reports are not part of the paper.
    let all = serde_json::to_string(doc).unwrap_or_default();
    assert!(!all.contains("Reviewer Report") && !all.contains("Reviewer Status"));
    let unknown: Vec<&JatsWarning> = parsed
        .warnings
        .iter()
        .filter(|w| matches!(w, JatsWarning::UnknownElements { .. }))
        .collect();
    insta::assert_json_snapshot!("pmc_13624498_warnings", unknown);
    insta::assert_json_snapshot!("pmc_13624498_document", doc);
}

// ---------- import with recorded responses ----------

use std::collections::HashMap;
use std::sync::Mutex;

use paperz_core::academic::{AcademicClient, AcademicError, PaperId, urls};
use paperz_core::arxiv::{ArxivError, Fetch, FetchResponse};
use paperz_core::jats::{JatsImportError, JatsOrigin, import_pmc};
use paperz_core::library::Library;
use paperz_core::schema::SourceKind;

const VERSION_JSON: &str = include_str!("../../../tests/fixtures/pmc-13624498/version.json");
const LISTING: &str = include_str!("../../../tests/fixtures/pmc-13624498/list.xml");
const OPENALEX: &str = include_str!("../../../tests/fixtures/pmc-13624498/openalex.json");
const PMCID: &str = "PMC13624498";

#[derive(Default)]
struct Recorded {
    responses: HashMap<String, FetchResponse>,
    requests: Mutex<Vec<String>>,
}

impl Recorded {
    fn with(mut self, url: String, status: u16, body: &[u8]) -> Self {
        self.responses.insert(
            url,
            FetchResponse {
                status,
                body: body.to_vec(),
            },
        );
        self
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

/// PMC's datasets with the article and two of its three figures (the third fails).
fn pmc() -> Recorded {
    let folder = format!("{PMCID}.1");
    Recorded::default()
        .with(
            urls::pmc_versions(PMCID),
            200,
            format!("<ListBucketResult><CommonPrefixes><Prefix>{folder}/</Prefix></CommonPrefixes></ListBucketResult>").as_bytes(),
        )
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
        .with(
            urls::pmc_file(&format!("{folder}/wellcomeopenres-11-29157-g0000.webp")),
            200,
            b"RIFF0000WEBPfake",
        )
        .with(
            urls::pmc_file(&format!("{folder}/wellcomeopenres-11-29157-g0001.webp")),
            200,
            b"RIFF0000WEBPfake",
        )
        .with(
            urls::pmc_file(&format!("{folder}/wellcomeopenres-11-29157-g0002.webp")),
            503,
            b"",
        )
}

async fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let library = Library::open(dir.path())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    (dir, library)
}

#[tokio::test]
async fn an_article_is_imported_with_its_figures() {
    let (_dir, library) = library().await;
    let client = AcademicClient::with_fetch(pmc());
    let import = import_pmc(&library, &client, PMCID, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(import.origin, JatsOrigin::Pmc);
    assert_eq!(import.license.as_deref(), Some("CC BY"));
    assert_eq!(
        import.missing_figures,
        ["wellcomeopenres-11-29157-g0002.webp"]
    );
    let doc = &import.document;
    assert_eq!(doc.source.kind, SourceKind::Jats);
    assert_eq!(doc.source.reference, PMCID);
    let source = library
        .paths()
        .source_dir(&doc.doc_id)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(source.join("article.xml").is_file());
    let assets = library
        .paths()
        .assets_dir(&doc.doc_id)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(assets.join("wellcomeopenres-11-29157-g0000.webp").is_file());
    assert!(!assets.join("wellcomeopenres-11-29157-g0002.webp").exists());

    // The library has it, and a second import keeps its ID.
    let again = import_pmc(&library, &client, PMCID, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(again.document.doc_id, doc.doc_id);
}

#[tokio::test]
async fn europe_pmc_is_the_fallback_without_figures() {
    let (_dir, library) = library().await;
    let fetch = Recorded::default()
        .with(
            urls::pmc_versions(PMCID),
            200,
            b"<ListBucketResult></ListBucketResult>",
        )
        .with(urls::europe_pmc(PMCID), 200, ARTICLE.as_bytes());
    let import = import_pmc(&library, &AcademicClient::with_fetch(fetch), PMCID, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(import.origin, JatsOrigin::EuropePmc);
    assert_eq!(import.missing_figures.len(), 3);

    let nowhere = Recorded::default()
        .with(
            urls::pmc_versions(PMCID),
            200,
            b"<ListBucketResult></ListBucketResult>",
        )
        .with(urls::europe_pmc(PMCID), 404, b"");
    let err = import_pmc(&library, &AcademicClient::with_fetch(nowhere), PMCID, None).await;
    assert!(matches!(
        err,
        Err(JatsImportError::Academic(AcademicError::NotFound { .. }))
    ));
}

#[test]
fn the_recorded_listing_has_two_versions() {
    assert_eq!(
        paperz_core::academic::latest_version(LISTING, PMCID),
        Some(2)
    );
}

#[tokio::test]
async fn openalex_gives_the_pmcid_of_a_doi() {
    let doi = "10.12688/wellcomeopenres.26477.1";
    assert_eq!(PaperId::parse(doi).ok(), Some(PaperId::Doi(doi.into())));
    let client = AcademicClient::with_fetch(Recorded::default().with(
        urls::openalex(doi),
        200,
        OPENALEX.as_bytes(),
    ));
    let work = client.work(doi).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(work.pmcid.as_deref(), Some(PMCID));
    assert!(work.title.starts_with("Surveillance-Driven"));
    assert_eq!(
        work.authors.first().map(String::as_str),
        Some("Raphael Mutua")
    );
    assert_eq!(work.arxiv, None);
}
