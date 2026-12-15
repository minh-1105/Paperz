//! Placeholders: protected spans of a paragraph (math, citations, refs, URLs,
//! inline code) replaced by tokens `⟦<KIND><n>⟧` before translation.
//!
//! - [`PlaceholderAllocator`] assigns IDs while a parser builds a Document.
//! - [`check`] compares a translation with its source and lists every placeholder
//!   that was dropped, duplicated, invented, translated, or had its brackets changed.
//!   An empty list means the translation is safe to keep.
//! - [`restore`] puts the original content back, e.g. for export.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::Serialize;

use crate::schema::{Placeholder, PlaceholderKind};

const OPEN: char = '⟦';
const CLOSE: char = '⟧';
/// Longest content between `⟦` and `⟧` still treated as one (possibly damaged) token.
/// Anything longer is reported as stray brackets.
const MAX_TOKEN_CHARS: usize = 16;

/// Bracket pairs a model may substitute for `⟦…⟧`. Longer pairs come first so
/// `[[M1]]` is not matched as `[M1]`.
const ALTERED_BRACKETS: &[(&str, &str)] = &[
    ("[[", "]]"),
    ("((", "))"),
    ("{{", "}}"),
    ("⟦", "]"),
    ("[", "⟧"),
    ("[", "]"),
    ("(", ")"),
    ("{", "}"),
    ("<", ">"),
    ("〚", "〛"),
    ("【", "】"),
    ("⟨", "⟩"),
    ("«", "»"),
];

// ---------------------------------------------------------------------------
// IDs
// ---------------------------------------------------------------------------

/// A placeholder ID such as `M1` or `C12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlaceholderId {
    pub kind: PlaceholderKind,
    /// Sequence number, starting at 1.
    pub n: u32,
}

impl PlaceholderId {
    /// The token written into text, e.g. `⟦M1⟧`.
    pub fn token(&self) -> String {
        format!("{OPEN}{self}{CLOSE}")
    }

    fn sort_key(&self) -> (char, u32) {
        (self.kind.prefix(), self.n)
    }
}

impl Ord for PlaceholderId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}

impl PartialOrd for PlaceholderId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for PlaceholderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.kind.prefix(), self.n)
    }
}

/// Written as its text, e.g. `"M1"`.
impl JsonSchema for PlaceholderId {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "PlaceholderId".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^[MCRUK][1-9][0-9]*$" })
    }
}

impl Serialize for PlaceholderId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Error parsing a [`PlaceholderId`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid placeholder id {0:?}: expected one of M, C, R, U, K followed by a number from 1")]
pub struct ParseIdError(pub String);

impl FromStr for PlaceholderId {
    type Err = ParseIdError;

    /// Strict: an uppercase prefix, then a number without leading zeros, nothing else.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseIdError(s.to_owned());
        let mut chars = s.chars();
        let kind = chars
            .next()
            .and_then(PlaceholderKind::from_prefix)
            .ok_or_else(err)?;
        let digits = chars.as_str();
        if digits.is_empty()
            || digits.starts_with('0')
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(err());
        }
        let n = digits.parse().map_err(|_| err())?;
        Ok(PlaceholderId { kind, n })
    }
}

/// Lenient parse for damaged tokens: ignores whitespace and case, and leading zeros.
fn parse_id_lenient(s: &str) -> Option<PlaceholderId> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    let mut chars = cleaned.chars();
    let kind = PlaceholderKind::from_prefix(chars.next()?)?;
    let digits = chars.as_str().trim_start_matches('0');
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(PlaceholderId {
        kind,
        n: digits.parse().ok()?,
    })
}

// ---------------------------------------------------------------------------
// Allocation
// ---------------------------------------------------------------------------

/// Error building an allocator from an existing placeholder table.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TableError {
    #[error(transparent)]
    InvalidKey(#[from] ParseIdError),
    #[error("placeholder {key} has kind {kind:?}, which does not match its prefix")]
    KindMismatch { key: String, kind: PlaceholderKind },
}

/// Assigns placeholder IDs while a parser builds a Document.
///
/// IDs are numbered per kind (`M1`, `M2`, `C1`…). Identical content of the same
/// kind reuses its ID, so a citation cited twice is `⟦C1⟧` both times.
#[derive(Debug, Default)]
pub struct PlaceholderAllocator {
    placeholders: BTreeMap<String, Placeholder>,
    last: HashMap<PlaceholderKind, u32>,
    by_content: HashMap<(PlaceholderKind, String), PlaceholderId>,
}

impl PlaceholderAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Continues numbering after the IDs already in `existing`.
    pub fn from_existing(existing: &BTreeMap<String, Placeholder>) -> Result<Self, TableError> {
        let mut alloc = Self::new();
        for (key, placeholder) in existing {
            let id: PlaceholderId = key.parse()?;
            if id.kind != placeholder.kind {
                return Err(TableError::KindMismatch {
                    key: key.clone(),
                    kind: placeholder.kind,
                });
            }
            let last = alloc.last.entry(id.kind).or_default();
            *last = (*last).max(id.n);
            alloc
                .by_content
                .entry((id.kind, placeholder.value.clone()))
                .or_insert(id);
            alloc.placeholders.insert(key.clone(), placeholder.clone());
        }
        Ok(alloc)
    }

    /// Registers `value` and returns the token to put in the text, e.g. `⟦M1⟧`.
    pub fn insert(&mut self, kind: PlaceholderKind, value: &str) -> String {
        let content_key = (kind, value.to_owned());
        if let Some(id) = self.by_content.get(&content_key) {
            return id.token();
        }
        let last = self.last.entry(kind).or_default();
        // A paper cannot hold u32::MAX placeholders of one kind; this cannot overflow in practice.
        *last += 1;
        let id = PlaceholderId { kind, n: *last };
        self.placeholders.insert(
            id.to_string(),
            Placeholder {
                kind,
                value: value.to_owned(),
            },
        );
        self.by_content.insert(content_key, id);
        id.token()
    }

    /// The table to store in [`crate::schema::Document::placeholders`].
    pub fn into_placeholders(self) -> BTreeMap<String, Placeholder> {
        self.placeholders
    }
}

// ---------------------------------------------------------------------------
// Scanning
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    end: usize,
}

impl Span {
    fn overlaps(&self, other: &Span) -> bool {
        self.start < other.end && other.start < self.end
    }
}

#[derive(Debug)]
enum Fragment {
    /// A well-formed token.
    Valid { id: PlaceholderId, span: Span },
    /// `⟦…⟧` with content that is not a valid ID, or a stray bracket.
    Bad { span: Span, content: Option<String> },
}

/// Finds every `⟦…⟧` token and every stray bracket in `text`, in order.
fn scan(text: &str) -> Vec<Fragment> {
    let mut out = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        match c {
            OPEN => {
                let rest = &text[i + OPEN.len_utf8()..];
                let next = rest.char_indices().find(|&(_, c)| c == OPEN || c == CLOSE);
                match next {
                    Some((j, CLOSE)) if rest[..j].chars().count() <= MAX_TOKEN_CHARS => {
                        let content = &rest[..j];
                        let end = i + OPEN.len_utf8() + j + CLOSE.len_utf8();
                        let span = Span { start: i, end };
                        out.push(match content.parse::<PlaceholderId>() {
                            Ok(id) => Fragment::Valid { id, span },
                            Err(_) => Fragment::Bad {
                                span,
                                content: Some(content.to_owned()),
                            },
                        });
                        while iter.peek().is_some_and(|&(k, _)| k < end) {
                            iter.next();
                        }
                    }
                    _ => out.push(Fragment::Bad {
                        span: Span {
                            start: i,
                            end: i + OPEN.len_utf8(),
                        },
                        content: None,
                    }),
                }
            }
            CLOSE => out.push(Fragment::Bad {
                span: Span {
                    start: i,
                    end: i + CLOSE.len_utf8(),
                },
                content: None,
            }),
            _ => {}
        }
    }
    out
}

/// The well-formed placeholder IDs in `text`, in order of appearance.
pub fn tokens(text: &str) -> Vec<PlaceholderId> {
    scan(text)
        .into_iter()
        .filter_map(|f| match f {
            Fragment::Valid { id, .. } => Some(id),
            Fragment::Bad { .. } => None,
        })
        .collect()
}

fn count(ids: impl IntoIterator<Item = PlaceholderId>) -> BTreeMap<PlaceholderId, usize> {
    let mut counts = BTreeMap::new();
    for id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    counts
}

// ---------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------

/// A problem with the placeholders of a translation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlaceholderIssue {
    /// The source has this placeholder; the translation has fewer copies of it.
    Missing { id: PlaceholderId },
    /// The translation has more copies than the source.
    Duplicated {
        id: PlaceholderId,
        expected: usize,
        found: usize,
    },
    /// The translation has a well-formed placeholder the source does not have.
    Unknown { id: PlaceholderId },
    /// A missing placeholder appears in damaged form: other brackets, changed case
    /// or spacing, or no brackets at all.
    Altered { id: PlaceholderId, found: String },
    /// Placeholder brackets with unrecognizable content (e.g. a translated ID) or a stray bracket.
    Malformed { found: String },
}

impl PlaceholderIssue {
    fn id(&self) -> Option<PlaceholderId> {
        match self {
            PlaceholderIssue::Missing { id }
            | PlaceholderIssue::Duplicated { id, .. }
            | PlaceholderIssue::Unknown { id }
            | PlaceholderIssue::Altered { id, .. } => Some(*id),
            PlaceholderIssue::Malformed { .. } => None,
        }
    }
}

impl fmt::Display for PlaceholderIssue {
    /// English message, also used as feedback when asking the model to retry.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlaceholderIssue::Missing { id } => {
                write!(f, "placeholder {} is missing", id.token())
            }
            PlaceholderIssue::Duplicated {
                id,
                expected,
                found,
            } => write!(
                f,
                "placeholder {} appears {found} times, expected {expected}",
                id.token()
            ),
            PlaceholderIssue::Unknown { id } => {
                write!(f, "placeholder {} does not exist in the source", id.token())
            }
            PlaceholderIssue::Altered { id, found } => write!(
                f,
                "placeholder {} was changed to {found:?}; copy it exactly",
                id.token()
            ),
            PlaceholderIssue::Malformed { found } => {
                write!(f, "malformed placeholder text {found:?}")
            }
        }
    }
}

/// Checks that `translated` keeps exactly the placeholders of `source`:
/// same IDs, same number of each, unmodified. Order may change.
///
/// Returns the issues sorted by placeholder ID, with [`PlaceholderIssue::Malformed`]
/// last in order of appearance. An empty list means the translation is valid.
pub fn check(source: &str, translated: &str) -> Vec<PlaceholderIssue> {
    let expected = count(tokens(source));
    let fragments = scan(translated);

    let mut claimed: Vec<Span> = Vec::new();
    let mut found_ids = Vec::new();
    for fragment in &fragments {
        if let Fragment::Valid { id, span } = fragment {
            found_ids.push(*id);
            claimed.push(*span);
        }
    }
    let found = count(found_ids);

    let mut issues = Vec::new();
    let mut altered_spans: Vec<Span> = Vec::new();

    let all_ids: std::collections::BTreeSet<PlaceholderId> =
        expected.keys().chain(found.keys()).copied().collect();
    for id in all_ids {
        let want = expected.get(&id).copied().unwrap_or(0);
        let have = found.get(&id).copied().unwrap_or(0);
        if want == 0 {
            issues.push(PlaceholderIssue::Unknown { id });
        } else if have > want {
            issues.push(PlaceholderIssue::Duplicated {
                id,
                expected: want,
                found: have,
            });
        } else if have < want {
            let mut deficit = want - have;
            for (span, text) in find_altered(translated, &fragments, id, deficit, &claimed) {
                claimed.push(span);
                altered_spans.push(span);
                issues.push(PlaceholderIssue::Altered { id, found: text });
                deficit -= 1;
            }
            if deficit > 0 {
                issues.push(PlaceholderIssue::Missing { id });
            }
        }
    }

    for fragment in &fragments {
        if let Fragment::Bad { span, .. } = fragment {
            if !altered_spans.iter().any(|a| a.overlaps(span)) {
                issues.push(PlaceholderIssue::Malformed {
                    found: translated[span.start..span.end].to_owned(),
                });
            }
        }
    }

    // Stable sort keeps Malformed issues in order of appearance.
    issues.sort_by_key(|issue| (issue.id().is_none(), issue.id()));
    issues
}

/// Finds up to `limit` damaged copies of `id` in `text` that do not overlap `claimed`.
fn find_altered(
    text: &str,
    fragments: &[Fragment],
    id: PlaceholderId,
    limit: usize,
    claimed: &[Span],
) -> Vec<(Span, String)> {
    let mut hits: Vec<(Span, String)> = Vec::new();
    let free = |span: &Span, hits: &[(Span, String)]| {
        !claimed.iter().any(|c| c.overlaps(span)) && !hits.iter().any(|(h, _)| h.overlaps(span))
    };

    // 1. `⟦…⟧` whose content is the ID with changed case, spacing or leading zeros.
    for fragment in fragments {
        if hits.len() == limit {
            return hits;
        }
        if let Fragment::Bad {
            span,
            content: Some(content),
        } = fragment
        {
            if parse_id_lenient(content) == Some(id) && free(span, &hits) {
                hits.push((*span, text[span.start..span.end].to_owned()));
            }
        }
    }

    // 2. The exact ID inside other brackets.
    let id_text = id.to_string();
    for (open, close) in ALTERED_BRACKETS {
        let needle = format!("{open}{id_text}{close}");
        for (start, _) in text.match_indices(&needle) {
            if hits.len() == limit {
                return hits;
            }
            let span = Span {
                start,
                end: start + needle.len(),
            };
            if free(&span, &hits) {
                hits.push((span, needle.clone()));
            }
        }
    }

    // 3. The bare ID as a whole word.
    for (start, _) in text.match_indices(&id_text) {
        if hits.len() == limit {
            return hits;
        }
        let end = start + id_text.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let span = Span { start, end };
        if !is_word(before) && !is_word(after) && free(&span, &hits) {
            hits.push((span, id_text.clone()));
        }
    }
    hits
}

/// Replaces the IDs of well-formed tokens as `ids` says (`M1` → `M3`), all at
/// once, so swapped IDs do not collide. Everything else stays as it is.
pub(crate) fn renumber(text: &str, ids: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for fragment in scan(text) {
        if let Fragment::Valid { id, span } = fragment {
            if let Some(new) = ids.get(&id.to_string()) {
                out.push_str(&text[pos..span.start]);
                out.push_str(&format!("{OPEN}{new}{CLOSE}"));
                pos = span.end;
            }
        }
    }
    out.push_str(&text[pos..]);
    out
}

// ---------------------------------------------------------------------------
// Restoring
// ---------------------------------------------------------------------------

/// Error restoring placeholders.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RestoreError {
    #[error("placeholder {} is not in the placeholder table", .id.token())]
    UnknownPlaceholder { id: PlaceholderId },
    #[error("malformed placeholder text {found:?}")]
    Malformed { found: String },
}

/// Replaces every token in `text` with its original content from `placeholders`.
///
/// Fails on unknown IDs and on damaged tokens; run [`check`] on translations first.
pub fn restore(
    text: &str,
    placeholders: &BTreeMap<String, Placeholder>,
) -> Result<String, RestoreError> {
    restore_with(text, placeholders, str::to_owned, |p| p.value.clone())
}

/// Like [`restore`], but renders the text between tokens with `render_text` and
/// each placeholder with `render_placeholder`, e.g. to escape Markdown in the text
/// and wrap math in `$…$`.
pub fn restore_with(
    text: &str,
    placeholders: &BTreeMap<String, Placeholder>,
    mut render_text: impl FnMut(&str) -> String,
    mut render_placeholder: impl FnMut(&Placeholder) -> String,
) -> Result<String, RestoreError> {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for fragment in scan(text) {
        match fragment {
            Fragment::Valid { id, span } => {
                let placeholder = placeholders
                    .get(&id.to_string())
                    .ok_or(RestoreError::UnknownPlaceholder { id })?;
                out.push_str(&render_text(&text[pos..span.start]));
                out.push_str(&render_placeholder(placeholder));
                pos = span.end;
            }
            Fragment::Bad { span, .. } => {
                return Err(RestoreError::Malformed {
                    found: text[span.start..span.end].to_owned(),
                });
            }
        }
    }
    out.push_str(&render_text(&text[pos..]));
    Ok(out)
}
