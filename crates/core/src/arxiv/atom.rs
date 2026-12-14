//! Parsing of the arXiv API's Atom feed (`export.arxiv.org/api/query?id_list=…`).

use quick_xml::Reader;
use quick_xml::events::Event;
use serde::Serialize;

use super::ArxivError;
use super::id::ArxivId;

/// Metadata of one arXiv paper version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ArxivMetadata {
    /// The exact version the API returned, e.g. `2401.01234v2`.
    #[serde(serialize_with = "serialize_display")]
    pub id: ArxivId,
    pub title: String,
    pub authors: Vec<String>,
    pub summary: String,
    pub published: String,
    pub updated: String,
}

fn serialize_display<S: serde::Serializer>(id: &ArxivId, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(id)
}

#[derive(Default)]
struct Entry {
    id: String,
    title: String,
    summary: String,
    published: String,
    updated: String,
    authors: Vec<String>,
}

/// Collapses runs of whitespace (titles and abstracts are hard-wrapped in the feed).
fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn feed_error(e: impl std::fmt::Display) -> ArxivError {
    ArxivError::Feed(e.to_string())
}

/// Parses a feed holding one entry.
///
/// The API reports unknown IDs as an empty feed and bad requests as an entry whose
/// `<id>` points to `api/errors`.
pub fn parse_feed(xml: &str) -> Result<ArxivMetadata, ArxivError> {
    let mut reader = Reader::from_str(xml);
    let mut path: Vec<String> = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();

    loop {
        match reader.read_event().map_err(feed_error)? {
            Event::Start(e) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if name == "entry" && path.len() == 1 {
                    entries.push(Entry::default());
                }
                path.push(name);
                if is_at(&path, &["feed", "entry", "author", "name"]) {
                    if let Some(entry) = entries.last_mut() {
                        entry.authors.push(String::new());
                    }
                }
            }
            Event::End(_) => {
                path.pop();
            }
            Event::Text(t) => {
                let text = t.decode().map_err(feed_error)?;
                append_text(&path, entries.last_mut(), &text);
            }
            Event::CData(t) => {
                let text = String::from_utf8_lossy(&t).into_owned();
                append_text(&path, entries.last_mut(), &text);
            }
            Event::GeneralRef(r) => {
                // Entity and character references arrive as separate events.
                let text = match r.resolve_char_ref().map_err(feed_error)? {
                    Some(c) => c.to_string(),
                    None => {
                        let name = r.decode().map_err(feed_error)?;
                        quick_xml::escape::unescape(&format!("&{name};"))
                            .map_err(feed_error)?
                            .into_owned()
                    }
                };
                append_text(&path, entries.last_mut(), &text);
            }
            Event::Eof => break,
            _ => {}
        }
    }

    let entry = match entries.len() {
        0 => return Err(ArxivError::NotFound),
        1 => entries.remove(0),
        n => return Err(ArxivError::Feed(format!("expected one entry, got {n}"))),
    };
    let id_url = entry.id.trim();
    if id_url.contains("/api/errors") {
        return Err(ArxivError::Api(squash(&entry.summary)));
    }
    // `http://arxiv.org/abs/2401.01234v2`
    let id: ArxivId = id_url
        .parse()
        .map_err(|_| ArxivError::Feed(format!("unexpected entry id {id_url:?}")))?;
    Ok(ArxivMetadata {
        id,
        title: squash(&entry.title),
        authors: entry
            .authors
            .iter()
            .map(|a| squash(a))
            .filter(|a| !a.is_empty())
            .collect(),
        summary: squash(&entry.summary),
        published: entry.published.trim().to_owned(),
        updated: entry.updated.trim().to_owned(),
    })
}

fn is_at(path: &[String], expected: &[&str]) -> bool {
    path.len() == expected.len() && path.iter().zip(expected).all(|(a, b)| a == b)
}

fn append_text(path: &[String], entry: Option<&mut Entry>, text: &str) {
    let Some(entry) = entry else { return };
    let field = if is_at(path, &["feed", "entry", "id"]) {
        &mut entry.id
    } else if is_at(path, &["feed", "entry", "title"]) {
        &mut entry.title
    } else if is_at(path, &["feed", "entry", "summary"]) {
        &mut entry.summary
    } else if is_at(path, &["feed", "entry", "published"]) {
        &mut entry.published
    } else if is_at(path, &["feed", "entry", "updated"]) {
        &mut entry.updated
    } else if is_at(path, &["feed", "entry", "author", "name"]) {
        match entry.authors.last_mut() {
            Some(name) => name,
            None => return,
        }
    } else {
        return;
    };
    field.push_str(text);
}
