//! Placeholders: protected spans of a paragraph (math, citations, refs, URLs,
//! inline code) replaced by tokens `⟦<KIND><n>⟧` before translation. Formatting
//! (bold, italic, underline) is a pair of marks around text that is translated,
//! `⟦F1⟧…⟦/F1⟧`; a translation must keep the pairs, each opened before it is closed
//! and nested as in the source.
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

/// Styles a formatting pair (`PlaceholderKind::Format`) can have, as stored in its value.
pub mod style {
    pub const BOLD: &str = "bold";
    pub const ITALIC: &str = "italic";
    pub const UNDERLINE: &str = "underline";
}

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
    /// The token written into text, e.g. `⟦M1⟧`, or the opening mark `⟦F1⟧`.
    pub fn token(&self) -> String {
        format!("{OPEN}{self}{CLOSE}")
    }

    /// The closing mark of a formatting pair, e.g. `⟦/F1⟧`.
    pub fn close_token(&self) -> String {
        format!("{OPEN}/{self}{CLOSE}")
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
        schemars::json_schema!({ "type": "string", "pattern": "^[MCRUKF][1-9][0-9]*$" })
    }
}

impl Serialize for PlaceholderId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Error parsing a [`PlaceholderId`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "invalid placeholder id {0:?}: expected one of M, C, R, U, K, F followed by a number from 1"
)]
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

/// One token as written in text: a placeholder or the opening mark of a pair
/// (`⟦M1⟧`, `⟦F1⟧`), or the closing mark of a pair (`⟦/F1⟧`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mark {
    pub id: PlaceholderId,
    pub closing: bool,
}

impl Mark {
    /// The token as written, e.g. `⟦M1⟧` or `⟦/F1⟧`.
    pub fn token(&self) -> String {
        if self.closing {
            self.id.close_token()
        } else {
            self.id.token()
        }
    }
}

impl From<PlaceholderId> for Mark {
    fn from(id: PlaceholderId) -> Self {
        Mark { id, closing: false }
    }
}

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.closing {
            f.write_str("/")?;
        }
        write!(f, "{}", self.id)
    }
}

/// Written as its text without brackets, e.g. `"M1"` or `"/F1"`.
impl JsonSchema for Mark {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "PlaceholderMark".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^/?[MCRUKF][1-9][0-9]*$" })
    }
}

impl Serialize for Mark {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl FromStr for Mark {
    type Err = ParseIdError;

    /// Strict, like [`PlaceholderId`]; a leading `/` only for the paired kind.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.strip_prefix('/') {
            Some(rest) => {
                let id: PlaceholderId = rest.parse()?;
                if !id.kind.is_paired() {
                    return Err(ParseIdError(s.to_owned()));
                }
                Ok(Mark { id, closing: true })
            }
            None => Ok(Mark {
                id: s.parse()?,
                closing: false,
            }),
        }
    }
}

/// Lenient parse for damaged tokens: ignores whitespace and case, and leading zeros.
fn parse_id_lenient(s: &str) -> Option<Mark> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    let (closing, cleaned) = match cleaned.strip_prefix('/') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, cleaned),
    };
    let mut chars = cleaned.chars();
    let kind = PlaceholderKind::from_prefix(chars.next()?)?;
    let digits = chars.as_str().trim_start_matches('0');
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = PlaceholderId {
        kind,
        n: digits.parse().ok()?,
    };
    (!closing || kind.is_paired()).then_some(Mark { id, closing })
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
    Valid { mark: Mark, span: Span },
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
                        out.push(match content.parse::<Mark>() {
                            Ok(mark) => Fragment::Valid { mark, span },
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
    marks(text).into_iter().map(|m| m.id).collect()
}

/// Every well-formed token of `text` in order, opening and closing marks apart.
pub fn marks(text: &str) -> Vec<Mark> {
    scan(text)
        .into_iter()
        .filter_map(|f| match f {
            Fragment::Valid { mark, .. } => Some(mark),
            Fragment::Bad { .. } => None,
        })
        .collect()
}

/// `text` without its formatting marks; other tokens stay.
pub fn without_format(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for fragment in scan(text) {
        if let Fragment::Valid { mark, span } = fragment {
            if mark.id.kind.is_paired() {
                out.push_str(&text[pos..span.start]);
                pos = span.end;
            }
        }
    }
    out.push_str(&text[pos..]);
    out
}

/// `text` with each placeholder token replaced by `with` and each formatting mark
/// removed, e.g. to look at the words alone. Damaged tokens are left as they are.
pub fn strip(text: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for fragment in scan(text) {
        if let Fragment::Valid { mark, span } = fragment {
            out.push_str(&text[pos..span.start]);
            if !mark.id.kind.is_paired() {
                out.push_str(with);
            }
            pos = span.end;
        }
    }
    out.push_str(&text[pos..]);
    out
}

fn count(ids: impl IntoIterator<Item = Mark>) -> BTreeMap<Mark, usize> {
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
    Missing { id: Mark },
    /// The translation has more copies than the source.
    Duplicated {
        id: Mark,
        expected: usize,
        found: usize,
    },
    /// The translation has a well-formed placeholder the source does not have.
    Unknown { id: Mark },
    /// A missing placeholder appears in damaged form: other brackets, changed case
    /// or spacing, or no brackets at all.
    Altered { id: Mark, found: String },
    /// Placeholder brackets with unrecognizable content (e.g. a translated ID) or a stray bracket.
    Malformed { found: String },
    /// A formatting mark closed before it was opened, or pairs that cross
    /// (`⟦F1⟧…⟦F2⟧…⟦/F1⟧…⟦/F2⟧`). `id` is the closing mark where it went wrong.
    Misnested { id: Mark },
}

impl PlaceholderIssue {
    fn id(&self) -> Option<Mark> {
        match self {
            PlaceholderIssue::Missing { id }
            | PlaceholderIssue::Duplicated { id, .. }
            | PlaceholderIssue::Unknown { id }
            | PlaceholderIssue::Altered { id, .. }
            | PlaceholderIssue::Misnested { id } => Some(*id),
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
            PlaceholderIssue::Misnested { id } => write!(
                f,
                "formatting mark {} does not close the pair opened last; keep each pair \
                 {}…{} around its words, nested as in the source",
                id.token(),
                id.id.token(),
                id.id.close_token()
            ),
        }
    }
}

/// Checks that `translated` keeps exactly the placeholders of `source`:
/// same IDs, same number of each, unmodified. Order may change.
///
/// Returns the issues sorted by placeholder ID, with [`PlaceholderIssue::Malformed`]
/// last in order of appearance. An empty list means the translation is valid.
pub fn check(source: &str, translated: &str) -> Vec<PlaceholderIssue> {
    let expected = count(marks(source));
    let fragments = scan(translated);

    let mut claimed: Vec<Span> = Vec::new();
    let mut found_ids = Vec::new();
    for fragment in &fragments {
        if let Fragment::Valid { mark, span } = fragment {
            found_ids.push(*mark);
            claimed.push(*span);
        }
    }
    let found = count(found_ids);

    let mut issues = Vec::new();
    let mut altered_spans: Vec<Span> = Vec::new();

    // Closing marks first, so that a damaged `/F1` is not taken for a bare `F1`.
    let mut all_ids: Vec<Mark> = expected
        .keys()
        .chain(found.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    all_ids.sort_by_key(|m| !m.closing);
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

    // Pairs are checked for order only when every mark is accounted for.
    if issues.is_empty() {
        if let Some(id) = misnested(&fragments) {
            issues.push(PlaceholderIssue::Misnested { id });
        }
    }

    // Stable sort keeps Malformed issues in order of appearance.
    issues.sort_by_key(|issue| (issue.id().is_none(), issue.id()));
    issues
}

/// The first closing mark that does not close the pair opened last, if any.
fn misnested(fragments: &[Fragment]) -> Option<Mark> {
    let mut open: Vec<PlaceholderId> = Vec::new();
    for fragment in fragments {
        let Fragment::Valid { mark, .. } = fragment else {
            continue;
        };
        if !mark.id.kind.is_paired() {
            continue;
        }
        if !mark.closing {
            open.push(mark.id);
        } else if open.last() == Some(&mark.id) {
            open.pop();
        } else {
            return Some(*mark);
        }
    }
    None
}

/// Finds up to `limit` damaged copies of `id` in `text` that do not overlap `claimed`.
fn find_altered(
    text: &str,
    fragments: &[Fragment],
    id: Mark,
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
        let slash = !id.closing && before == Some('/');
        if !is_word(before) && !is_word(after) && !slash && free(&span, &hits) {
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
        if let Fragment::Valid { mark, span } = fragment {
            if let Some(new) = ids.get(&mark.id.to_string()) {
                let slash = if mark.closing { "/" } else { "" };
                out.push_str(&text[pos..span.start]);
                out.push_str(&format!("{OPEN}{slash}{new}{CLOSE}"));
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
    restore_with(text, placeholders, str::to_owned, |p, _| {
        if p.kind.is_paired() {
            String::new()
        } else {
            p.value.clone()
        }
    })
}

/// Like [`restore`], but renders the text between tokens with `render_text` and
/// each placeholder with `render_placeholder`, e.g. to escape Markdown in the text
/// and wrap math in `$…$`.
pub fn restore_with(
    text: &str,
    placeholders: &BTreeMap<String, Placeholder>,
    mut render_text: impl FnMut(&str) -> String,
    mut render_placeholder: impl FnMut(&Placeholder, bool) -> String,
) -> Result<String, RestoreError> {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for fragment in scan(text) {
        match fragment {
            Fragment::Valid { mark, span } => {
                let id = mark.id;
                let placeholder = placeholders
                    .get(&id.to_string())
                    .ok_or(RestoreError::UnknownPlaceholder { id })?;
                out.push_str(&render_text(&text[pos..span.start]));
                out.push_str(&render_placeholder(placeholder, mark.closing));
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
