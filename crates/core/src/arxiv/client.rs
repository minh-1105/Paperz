//! HTTP access to arXiv: the Atom API for metadata and `/e-print/` for sources.
//!
//! arXiv asks automated clients for at most one request every 3 seconds; every
//! request goes through one rate limiter per [`ArxivClient`]. Requests go
//! through the [`Fetch`] trait so tests can use recorded responses offline.

use std::future::Future;
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::Instant;

use super::ArxivError;
use super::atom::{self, ArxivMetadata};
use super::id::ArxivId;

/// arXiv's requested minimum interval between requests.
pub const DEFAULT_MIN_INTERVAL: Duration = Duration::from_secs(3);
/// Largest source download accepted.
pub const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

const API_URL: &str = "https://export.arxiv.org/api/query?id_list=";
const EPRINT_URL: &str = "https://arxiv.org/e-print/";
/// Generic client name: no user or machine details are sent.
const USER_AGENT: &str = concat!("PaperZ/", env!("CARGO_PKG_VERSION"));

/// An HTTP response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

/// A way to GET a URL.
pub trait Fetch: Send + Sync {
    /// GETs `url`, reading at most `max_bytes` of body ([`ArxivError::TooLarge`] beyond).
    fn get(
        &self,
        url: &str,
        max_bytes: u64,
    ) -> impl Future<Output = Result<FetchResponse, ArxivError>> + Send;
}

/// [`Fetch`] over HTTPS with `reqwest`.
#[derive(Debug, Clone)]
pub struct HttpFetch {
    client: reqwest::Client,
}

impl HttpFetch {
    pub fn new() -> Result<Self, ArxivError> {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|e| ArxivError::Network(e.to_string()))?;
        Ok(Self { client })
    }
}

impl Fetch for HttpFetch {
    async fn get(&self, url: &str, max_bytes: u64) -> Result<FetchResponse, ArxivError> {
        let network = |e: reqwest::Error| ArxivError::Network(e.to_string());
        let mut response = self.client.get(url).send().await.map_err(network)?;
        let status = response.status().as_u16();
        if response.content_length().is_some_and(|n| n > max_bytes) {
            return Err(ArxivError::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            body.extend_from_slice(&chunk);
            if body.len() as u64 > max_bytes {
                return Err(ArxivError::TooLarge);
            }
        }
        Ok(FetchResponse { status, body })
    }
}

/// A rate-limited arXiv client.
#[derive(Debug)]
pub struct ArxivClient<F> {
    fetch: F,
    min_interval: Duration,
    last_request: Mutex<Option<Instant>>,
}

impl ArxivClient<HttpFetch> {
    /// A client for the real arXiv, at most one request every 3 seconds.
    pub fn new() -> Result<Self, ArxivError> {
        Ok(Self::with_fetch(HttpFetch::new()?, DEFAULT_MIN_INTERVAL))
    }
}

impl<F: Fetch> ArxivClient<F> {
    pub fn with_fetch(fetch: F, min_interval: Duration) -> Self {
        Self {
            fetch,
            min_interval,
            last_request: Mutex::new(None),
        }
    }

    /// The underlying fetcher.
    pub fn fetch(&self) -> &F {
        &self.fetch
    }

    async fn get(&self, url: &str, max_bytes: u64) -> Result<FetchResponse, ArxivError> {
        {
            let mut last = self.last_request.lock().await;
            if let Some(previous) = *last {
                tokio::time::sleep_until(previous + self.min_interval).await;
            }
            *last = Some(Instant::now());
        }
        tracing::debug!(url, "arXiv request");
        let response = self.fetch.get(url, max_bytes).await?;
        match response.status {
            200 => Ok(response),
            404 => Err(ArxivError::NotFound),
            429 | 503 => Err(ArxivError::RateLimited),
            status => Err(ArxivError::Http { status }),
        }
    }

    /// Metadata of `id`; the latest version when `id` has none.
    pub async fn metadata(&self, id: &ArxivId) -> Result<ArxivMetadata, ArxivError> {
        // The ID was validated, so it contains only URL-safe characters.
        let response = self.get(&format!("{API_URL}{id}"), 4 * 1024 * 1024).await?;
        let xml = String::from_utf8_lossy(&response.body);
        atom::parse_feed(&xml)
    }

    /// The raw source download of `id` (use a versioned ID for reproducible imports).
    pub async fn source(&self, id: &ArxivId) -> Result<Vec<u8>, ArxivError> {
        let response = self
            .get(&format!("{EPRINT_URL}{id}"), MAX_DOWNLOAD_BYTES)
            .await?;
        Ok(response.body)
    }
}

/// The URLs a client requests for `id`, for tests with recorded responses.
pub fn urls(id: &ArxivId) -> (String, String) {
    (format!("{API_URL}{id}"), format!("{EPRINT_URL}{id}"))
}
