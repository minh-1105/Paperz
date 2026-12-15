//! Text search over the library: titles, source text and translations.
//!
//! A plain scan: a personal library has some ten thousand short blocks, which is
//! fast enough without an index, and unlike SQLite's `LIKE` it ignores the case
//! of Vietnamese letters.

use schemars::JsonSchema;
use serde::Serialize;

use crate::library::LibraryError;
use crate::store::Store;

/// Characters of context kept on each side of the first match in a snippet.
const CONTEXT: usize = 120;

/// What [`search`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SearchResults {
    /// All matches, including those beyond the limit.
    pub total: usize,
    pub hits: Vec<SearchHit>,
}

/// A paper title or a block that contains every word of the query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SearchHit {
    pub doc_id: String,
    pub title: String,
    /// `None` when the paper's title matched.
    pub section_id: Option<String>,
    /// `None` when the paper's title matched.
    pub block_id: Option<String>,
    /// The heading of the block's section; `None` for a title match or an untitled section.
    pub section_heading: Option<String>,
    /// The text around the first match, from the source or the translation.
    pub snippet: String,
}

type BlockRow = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
);

/// Finds titles and blocks that contain every whitespace-separated word of
/// `query`, ignoring case. A block matches in its source text or in its
/// translation. Title matches come first, then blocks in reading order.
pub async fn search(
    store: &Store,
    query: &str,
    limit: usize,
) -> Result<SearchResults, LibraryError> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut results = SearchResults::default();
    if words.is_empty() {
        return Ok(results);
    }
    let mut add = |hit: SearchHit| {
        results.total += 1;
        if results.hits.len() < limit {
            results.hits.push(hit);
        }
    };

    let papers: Vec<(String, String)> =
        sqlx::query_as("SELECT doc_id, title FROM papers ORDER BY updated_at DESC, doc_id")
            .fetch_all(store.pool())
            .await?;
    for (doc_id, title) in papers {
        if let Some(snippet) = find(&title, &words) {
            add(SearchHit {
                doc_id,
                title,
                section_id: None,
                block_id: None,
                section_heading: None,
                snippet,
            });
        }
    }

    let blocks: Vec<BlockRow> = sqlx::query_as(
        "SELECT p.doc_id, p.title, b.section_id, b.block_id, b.source_text, t.text, h.source_text
         FROM blocks b
         JOIN papers p ON p.doc_id = b.doc_id
         LEFT JOIN translations t ON t.doc_id = b.doc_id AND t.block_id = b.block_id
         LEFT JOIN blocks h ON h.doc_id = b.doc_id AND h.block_id = b.section_id || '.h'
         WHERE b.source_text IS NOT NULL
         ORDER BY p.updated_at DESC, p.doc_id, b.position",
    )
    .fetch_all(store.pool())
    .await?;
    for (doc_id, title, section_id, block_id, source, translation, heading) in blocks {
        let snippet = find(&source, &words)
            .or_else(|| translation.as_deref().and_then(|text| find(text, &words)));
        if let Some(snippet) = snippet {
            add(SearchHit {
                doc_id,
                title,
                section_id: Some(section_id),
                block_id: Some(block_id),
                section_heading: heading,
                snippet,
            });
        }
    }
    Ok(results)
}

/// A snippet of `text` if it contains every word, which must be lowercase.
fn find(text: &str, words: &[String]) -> Option<String> {
    let lower = text.to_lowercase();
    let mut first = usize::MAX;
    for word in words {
        first = first.min(lower.find(word.as_str())?);
    }
    // Lowercasing can change byte lengths, but hardly ever the number of
    // characters, and a snippet that is off by a few is still fine.
    let total = text.chars().count();
    let at = lower[..first].chars().count().min(total);
    let start = at.saturating_sub(CONTEXT);
    let end = (at + CONTEXT).min(total);
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.extend(text.chars().skip(start).take(end - start));
    if end < total {
        snippet.push('…');
    }
    Some(snippet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_grows_when_lowercased_is_safe() {
        let text = format!("{} end", "İ".repeat(400));
        assert!(find(&text, &["end".to_owned()]).is_some());
    }
}
