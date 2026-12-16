//! Academic APIs for papers named by DOI or PMCID (architecture.md, section 5.1):
//!
//! - OpenAlex: a DOI's work, with its PMCID or arXiv ID when it has them;
//! - the PMC Article Datasets (`pmc-oa-opendata` on AWS, published by the US National
//!   Library of Medicine): the JATS XML and figures of open-access PubMed Central articles;
//! - Europe PMC: the JATS XML of articles it holds, when PMC's datasets do not.
//!
//! This module is one of the few allowed to use the network (agents.md, rule 5). Only
//! the DOI or PMCID asked for is sent, with a generic client name. Tests use recorded
//! responses through [`Fetch`], never the network.

use serde::Deserialize;

use crate::arxiv::{ArxivError, Fetch, FetchResponse, HttpFetch};

const OPENALEX: &str = "https://api.openalex.org/works/doi:";
const OPENALEX_FIELDS: &str = "?select=id,doi,title,authorships,ids,best_oa_location,locations";
const PMC_BUCKET: &str = "https://pmc-oa-opendata.s3.amazonaws.com/";
const EUROPE_PMC: &str = "https://www.ebi.ac.uk/europepmc/webservices/rest/";

/// Largest JSON or XML document read.
pub const MAX_DOCUMENT_BYTES: u64 = 32 * 1024 * 1024;
/// Largest figure file read.
pub const MAX_FIGURE_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum AcademicError {
    #[error("not a DOI or PMCID: {0:?}")]
    InvalidId(String),
    #[error("{service} has no record of this paper")]
    NotFound { service: &'static str },
    #[error("{service} returned HTTP {status}")]
    Http { service: &'static str, status: u16 },
    #[error("network error: {0}")]
    Network(String),
    #[error("the download is too large")]
    TooLarge,
    #[error("unexpected {service} response: {message}")]
    Response {
        service: &'static str,
        message: String,
    },
}

impl From<ArxivError> for AcademicError {
    fn from(e: ArxivError) -> Self {
        match e {
            ArxivError::TooLarge => AcademicError::TooLarge,
            ArxivError::Network(message) => AcademicError::Network(message),
            other => AcademicError::Network(other.to_string()),
        }
    }
}

/// A paper named by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaperId {
    /// A DOI, e.g. `10.1371/journal.pone.0123456`.
    Doi(String),
    /// A PubMed Central ID, e.g. `PMC1234567`.
    Pmcid(String),
}

impl PaperId {
    /// Reads a DOI (`10.…/…`, `doi:…`, `https://doi.org/…`) or a PMCID (`PMC123`, a PMC
    /// or Europe PMC article URL).
    pub fn parse(input: &str) -> Result<Self, AcademicError> {
        let s = input.trim();
        let invalid = || AcademicError::InvalidId(s.to_owned());
        if let Some(pmcid) = find_pmcid(s) {
            return Ok(PaperId::Pmcid(pmcid));
        }
        let lower = s.to_ascii_lowercase();
        let doi = [
            "https://doi.org/",
            "http://doi.org/",
            "https://dx.doi.org/",
            "http://dx.doi.org/",
            "doi.org/",
            "doi:",
        ]
        .iter()
        .find_map(|prefix| lower.starts_with(prefix).then(|| &s[prefix.len()..]))
        .unwrap_or(s)
        .trim();
        let valid = doi.starts_with("10.")
            && doi.split_once('/').is_some_and(|(prefix, suffix)| {
                prefix.len() > 3
                    && prefix[3..].chars().all(|c| c.is_ascii_digit() || c == '.')
                    && !suffix.is_empty()
            })
            && !doi.chars().any(|c| c.is_whitespace() || c.is_control());
        if valid {
            Ok(PaperId::Doi(doi.to_owned()))
        } else {
            Err(invalid())
        }
    }
}

/// `PMC` and digits, alone or as a path segment of a URL; uppercase.
fn find_pmcid(s: &str) -> Option<String> {
    let upper = s.to_ascii_uppercase();
    let read = |rest: &str, standalone: bool| -> Option<String> {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let after = &rest[digits.len()..];
        let ends = after.is_empty() || (!standalone && after.starts_with(['/', '?', '#', '.']));
        (!digits.is_empty() && digits.len() <= 10 && ends).then(|| format!("PMC{digits}"))
    };
    if !upper.contains('/') {
        return read(upper.strip_prefix("PMC")?, true);
    }
    upper
        .match_indices("/PMC")
        .find_map(|(at, _)| read(&upper[at + 4..], false))
}

/// A work as OpenAlex describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    pub title: String,
    pub authors: Vec<String>,
    pub doi: Option<String>,
    /// `PMC…`, when PubMed Central has the paper.
    pub pmcid: Option<String>,
    /// The arXiv ID, when the paper is on arXiv.
    pub arxiv: Option<String>,
    /// Where an open copy can be read, if anywhere.
    pub open_url: Option<String>,
}

/// An article in the PMC Article Datasets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PmcArticle {
    pub pmcid: String,
    pub version: u32,
    pub license: Option<String>,
    /// Bucket key of the JATS XML.
    pub xml: String,
    /// Bucket keys of the article's media files (figures, supplements).
    pub media: Vec<String>,
}

impl PmcArticle {
    /// The media file a figure's `xlink:href` names: the same file name, or the same
    /// name with an extension (`f1` → `f1.jpg`).
    pub fn media_for(&self, href: &str) -> Option<&str> {
        let name = href.rsplit('/').next().unwrap_or(href);
        let file = |key: &'_ str| key.rsplit('/').next().map(str::to_owned);
        self.media
            .iter()
            .find(|k| file(k).as_deref() == Some(name))
            .or_else(|| {
                self.media.iter().find(|k| {
                    file(k)
                        .and_then(|f| f.rsplit_once('.').map(|(stem, _)| stem.to_owned()))
                        .as_deref()
                        == Some(name)
                })
            })
            .map(String::as_str)
    }
}

/// The URLs a client requests, for tests with recorded responses.
pub mod urls {
    use super::*;

    pub fn openalex(doi: &str) -> String {
        format!("{OPENALEX}{}{OPENALEX_FIELDS}", encode(doi))
    }

    pub fn pmc_versions(pmcid: &str) -> String {
        format!("{PMC_BUCKET}?list-type=2&prefix={pmcid}.&delimiter=/")
    }

    pub fn pmc_file(key: &str) -> String {
        format!("{PMC_BUCKET}{key}")
    }

    pub fn europe_pmc(pmcid: &str) -> String {
        format!("{EUROPE_PMC}{pmcid}/fullTextXML")
    }
}

/// Percent-encodes what is not safe in a URL path; `/` stays.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A client for the academic APIs.
#[derive(Debug)]
pub struct AcademicClient<F> {
    fetch: F,
}

impl AcademicClient<HttpFetch> {
    pub fn new() -> Result<Self, AcademicError> {
        Ok(Self::with_fetch(HttpFetch::new()?))
    }
}

impl<F: Fetch> AcademicClient<F> {
    pub fn with_fetch(fetch: F) -> Self {
        Self { fetch }
    }

    async fn get(
        &self,
        service: &'static str,
        url: &str,
        max_bytes: u64,
    ) -> Result<FetchResponse, AcademicError> {
        tracing::debug!(service, "academic API request");
        let response = self.fetch.get(url, max_bytes).await?;
        match response.status {
            200 => Ok(response),
            404 | 410 => Err(AcademicError::NotFound { service }),
            status => Err(AcademicError::Http { service, status }),
        }
    }

    /// The OpenAlex work with this DOI.
    pub async fn work(&self, doi: &str) -> Result<Work, AcademicError> {
        let response = self
            .get("OpenAlex", &urls::openalex(doi), MAX_DOCUMENT_BYTES)
            .await?;
        parse_work(&response.body)
    }

    /// The latest version of an article in the PMC Article Datasets.
    pub async fn pmc_article(&self, pmcid: &str) -> Result<PmcArticle, AcademicError> {
        const SERVICE: &str = "PubMed Central";
        let listing = self
            .get(SERVICE, &urls::pmc_versions(pmcid), MAX_DOCUMENT_BYTES)
            .await?;
        let version = latest_version(&String::from_utf8_lossy(&listing.body), pmcid)
            .ok_or(AcademicError::NotFound { service: SERVICE })?;
        let key = format!("{pmcid}.{version}/{pmcid}.{version}.json");
        let response = self
            .get(SERVICE, &urls::pmc_file(&key), MAX_DOCUMENT_BYTES)
            .await?;
        parse_pmc_article(&response.body, pmcid, version)
    }

    /// A file of the PMC Article Datasets, by key.
    pub async fn pmc_file(&self, key: &str, max_bytes: u64) -> Result<Vec<u8>, AcademicError> {
        Ok(self
            .get("PubMed Central", &urls::pmc_file(key), max_bytes)
            .await?
            .body)
    }

    /// The JATS XML of an article from Europe PMC.
    pub async fn europe_pmc_xml(&self, pmcid: &str) -> Result<Vec<u8>, AcademicError> {
        let body = self
            .get("Europe PMC", &urls::europe_pmc(pmcid), MAX_DOCUMENT_BYTES)
            .await?
            .body;
        // Europe PMC answers some missing articles with an empty body.
        if body.iter().all(u8::is_ascii_whitespace) {
            return Err(AcademicError::NotFound {
                service: "Europe PMC",
            });
        }
        Ok(body)
    }
}

#[derive(Deserialize)]
struct OpenAlexWork {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    doi: Option<String>,
    #[serde(default)]
    authorships: Vec<OpenAlexAuthorship>,
    #[serde(default)]
    ids: OpenAlexIds,
    #[serde(default)]
    best_oa_location: Option<OpenAlexLocation>,
    #[serde(default)]
    locations: Vec<OpenAlexLocation>,
}

#[derive(Deserialize)]
struct OpenAlexAuthorship {
    #[serde(default)]
    author: Option<OpenAlexAuthor>,
    #[serde(default)]
    raw_author_name: Option<String>,
}

#[derive(Deserialize)]
struct OpenAlexAuthor {
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
struct OpenAlexIds {
    #[serde(default)]
    pmcid: Option<String>,
    #[serde(default)]
    arxiv: Option<String>,
}

#[derive(Deserialize)]
struct OpenAlexLocation {
    #[serde(default)]
    pdf_url: Option<String>,
    #[serde(default)]
    landing_page_url: Option<String>,
}

impl OpenAlexLocation {
    fn urls(&self) -> impl Iterator<Item = &String> {
        self.landing_page_url.iter().chain(self.pdf_url.iter())
    }
}

/// The arXiv ID in an arXiv URL: `https://arxiv.org/abs/2106.09685v2` → `2106.09685v2`.
fn arxiv_of_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let at = ["arxiv.org/abs/", "arxiv.org/pdf/"]
        .iter()
        .find_map(|marker| lower.find(marker).map(|i| i + marker.len()))?;
    let id = url[at..]
        .split(['?', '#'])
        .next()?
        .trim_end_matches('/')
        .trim_end_matches(".pdf");
    (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| id.to_owned())
}

/// An OpenAlex work record.
pub fn parse_work(body: &[u8]) -> Result<Work, AcademicError> {
    let work: OpenAlexWork = serde_json::from_slice(body).map_err(|e| AcademicError::Response {
        service: "OpenAlex",
        message: e.to_string(),
    })?;
    // `https://www.ncbi.nlm.nih.gov/pmc/articles/13624498` or `…/PMC13624498`.
    let pmcid = work.ids.pmcid.as_deref().and_then(|url| {
        let last = url.trim_end_matches('/').rsplit('/').next()?;
        let digits = last.trim_start_matches("PMC");
        (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
            .then(|| format!("PMC{digits}"))
    });
    // OpenAlex names arXiv copies as locations (`https://arxiv.org/abs/2106.09685`).
    let arxiv = work
        .ids
        .arxiv
        .iter()
        .chain(work.locations.iter().flat_map(|l| l.urls()))
        .chain(work.best_oa_location.iter().flat_map(|l| l.urls()))
        .find_map(|url| arxiv_of_url(url));
    Ok(Work {
        title: work.title.unwrap_or_default().trim().to_owned(),
        authors: work
            .authorships
            .into_iter()
            .filter_map(|a| a.author.and_then(|a| a.display_name).or(a.raw_author_name))
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty())
            .collect(),
        doi: work
            .doi
            .map(|d| d.trim_start_matches("https://doi.org/").to_owned()),
        pmcid,
        arxiv,
        open_url: work
            .best_oa_location
            .and_then(|l| l.pdf_url.or(l.landing_page_url)),
    })
}

/// The highest version in a bucket listing of `<pmcid>.` prefixes.
pub fn latest_version(listing: &str, pmcid: &str) -> Option<u32> {
    let marker = format!("<Prefix>{pmcid}.");
    listing
        .match_indices(&marker)
        .filter_map(|(at, _)| {
            let rest = &listing[at + marker.len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            rest[digits.len()..]
                .starts_with('/')
                .then(|| digits.parse().ok())?
        })
        .max()
}

#[derive(Deserialize)]
struct PmcVersionJson {
    #[serde(default)]
    license_code: Option<String>,
    #[serde(default)]
    is_pmc_openaccess: Option<bool>,
    xml_url: Option<String>,
    #[serde(default)]
    media_urls: Vec<String>,
}

/// The version record of an article (`<pmcid>.<v>/<pmcid>.<v>.json`).
pub fn parse_pmc_article(
    body: &[u8],
    pmcid: &str,
    version: u32,
) -> Result<PmcArticle, AcademicError> {
    let bad = |message: String| AcademicError::Response {
        service: "PubMed Central",
        message,
    };
    let record: PmcVersionJson = serde_json::from_slice(body).map_err(|e| bad(e.to_string()))?;
    if record.is_pmc_openaccess == Some(false) {
        return Err(AcademicError::NotFound {
            service: "PubMed Central",
        });
    }
    let folder = format!("{pmcid}.{version}/");
    // `s3://pmc-oa-opendata/PMC1.1/PMC1.1.xml?md5=…` → `PMC1.1/PMC1.1.xml`, kept only
    // inside the article's own folder.
    let key = |url: &str| -> Option<String> {
        let key = url.strip_prefix("s3://pmc-oa-opendata/")?;
        let key = key.split('?').next()?;
        (key.starts_with(&folder) && !key.contains("..") && !key[folder.len()..].contains('/'))
            .then(|| key.to_owned())
    };
    let xml = record
        .xml_url
        .as_deref()
        .and_then(key)
        .ok_or_else(|| bad("no XML in the article record".into()))?;
    Ok(PmcArticle {
        pmcid: pmcid.to_owned(),
        version,
        license: record.license_code,
        xml,
        media: record.media_urls.iter().filter_map(|u| key(u)).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_read_from_what_users_paste() {
        let doi = |s: &str| PaperId::Doi(s.to_owned());
        let pmc = |s: &str| PaperId::Pmcid(s.to_owned());
        for (input, want) in [
            (
                "10.1371/journal.pone.0123456",
                doi("10.1371/journal.pone.0123456"),
            ),
            (" doi:10.1000/xyz(1)2 ", doi("10.1000/xyz(1)2")),
            (
                "https://doi.org/10.12688/wellcomeopenres.26477.1",
                doi("10.12688/wellcomeopenres.26477.1"),
            ),
            ("pmc13624498", pmc("PMC13624498")),
            (
                "https://pmc.ncbi.nlm.nih.gov/articles/PMC13624498/",
                pmc("PMC13624498"),
            ),
            ("https://europepmc.org/article/PMC/PMC123", pmc("PMC123")),
        ] {
            assert_eq!(PaperId::parse(input).ok(), Some(want), "{input}");
        }
        for bad in [
            "",
            "10.1/",
            "11.1000/x",
            "PMC",
            "PMC12a",
            "2106.09685",
            "10.1000/a b",
        ] {
            assert!(PaperId::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn dois_are_encoded_in_urls() {
        assert_eq!(
            urls::openalex("10.1000/a<b>#c"),
            "https://api.openalex.org/works/doi:10.1000/a%3Cb%3E%23c?select=id,doi,title,authorships,ids,best_oa_location,locations"
        );
    }

    #[test]
    fn version_records_keep_keys_inside_the_article_folder() {
        let body = br#"{"is_pmc_openaccess": true, "license_code": "CC BY",
            "xml_url": "s3://pmc-oa-opendata/PMC1.2/PMC1.2.xml?md5=x",
            "media_urls": ["s3://pmc-oa-opendata/PMC1.2/f1.jpg?md5=y", "s3://pmc-oa-opendata/PMC9.1/x.jpg", "s3://pmc-oa-opendata/PMC1.2/../../x.jpg"]}"#;
        let article = parse_pmc_article(body, "PMC1", 2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(article.xml, "PMC1.2/PMC1.2.xml");
        assert_eq!(article.media, ["PMC1.2/f1.jpg"]);
        assert_eq!(article.media_for("f1"), Some("PMC1.2/f1.jpg"));
        assert_eq!(article.media_for("f1.jpg"), Some("PMC1.2/f1.jpg"));
        assert_eq!(article.media_for("f2"), None);
        let closed =
            br#"{"is_pmc_openaccess": false, "xml_url": "s3://pmc-oa-opendata/PMC1.2/PMC1.2.xml"}"#;
        assert!(matches!(
            parse_pmc_article(closed, "PMC1", 2),
            Err(AcademicError::NotFound { .. })
        ));
    }

    #[test]
    fn arxiv_copies_are_found_among_the_locations() {
        let body = br#"{"title": "LoRA", "ids": {},
            "locations": [{"landing_page_url": "https://doi.org/10.1/x"},
                          {"landing_page_url": "https://arxiv.org/abs/2106.09685v2", "pdf_url": null}]}"#;
        let work = parse_work(body).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(work.arxiv.as_deref(), Some("2106.09685v2"));
        assert_eq!(
            arxiv_of_url("http://arxiv.org/pdf/2106.09685.pdf"),
            Some("2106.09685".into())
        );
        assert_eq!(arxiv_of_url("https://arxiv.org/abs/"), None);
        assert_eq!(arxiv_of_url("https://example.org/paper"), None);
    }

    #[test]
    fn the_latest_version_is_found() {
        let listing = "<CommonPrefixes><Prefix>PMC12.1/</Prefix></CommonPrefixes>\
                       <CommonPrefixes><Prefix>PMC12.3/</Prefix></CommonPrefixes>\
                       <CommonPrefixes><Prefix>PMC123.9/</Prefix></CommonPrefixes>";
        assert_eq!(latest_version(listing, "PMC12"), Some(3));
        assert_eq!(latest_version("<Prefix>PMC12.</Prefix>", "PMC12"), None);
    }
}
