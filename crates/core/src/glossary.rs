//! EN-VI glossary: term types and selection of the terms relevant to a block.
//!
//! Storage is in [`storage`]. Agents never write approved terms; they only
//! propose `pending` ones, which the user approves or rejects.

pub mod seed;
pub mod storage;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{cache, placeholder};

/// An approved glossary entry, as given to the Translator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryTerm {
    /// English term, matched case-insensitively as whole words.
    pub source_term: String,
    /// Vietnamese translation. `None` only when `keep_english` is set.
    pub target_term: Option<String>,
    /// Keep the English term untranslated.
    pub keep_english: bool,
}

impl GlossaryTerm {
    /// A term translated as `target`.
    pub fn translated(source: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            source_term: source.into(),
            target_term: Some(target.into()),
            keep_english: false,
        }
    }

    /// A term kept in English.
    pub fn keep_english(source: impl Into<String>) -> Self {
        Self {
            source_term: source.into(),
            target_term: None,
            keep_english: true,
        }
    }

    /// The lowercase key used to track which terms a paper has already introduced.
    pub fn key(&self) -> String {
        self.source_term.trim().to_lowercase()
    }
}

/// The terms of `terms` that occur in `text`, in glossary order.
///
/// Matching is case-insensitive and on whole words; placeholder tokens are ignored.
/// When one term contains another (`attention` and `self-attention`), both match.
pub fn relevant<'a>(terms: &'a [GlossaryTerm], text: &str) -> Vec<&'a GlossaryTerm> {
    let haystack = strip_placeholders(text).to_lowercase();
    terms
        .iter()
        .filter(|term| {
            let needle = term.key();
            !needle.is_empty() && contains_word(&haystack, &needle)
        })
        .collect()
}

/// Hash of the glossary entries sent with one block, for the translation cache key.
///
/// Covers exactly what the Translator sends: each term's source, target,
/// `keep_english`, and whether it is a first mention (not in `introduced`).
/// Unrelated glossary changes therefore do not invalidate cached translations.
pub fn snapshot_hash(terms: &[&GlossaryTerm], introduced: &BTreeSet<String>) -> String {
    let mut lines: Vec<String> = terms
        .iter()
        .map(|term| {
            format!(
                "{}\u{1f}{}\u{1f}{}\u{1f}{}",
                term.source_term.trim(),
                term.target_term.as_deref().unwrap_or(""),
                term.keep_english,
                !introduced.contains(&term.key()),
            )
        })
        .collect();
    lines.sort();
    let fields: Vec<&[u8]> = lines.iter().map(|l| l.as_bytes()).collect();
    cache::hash_fields(&fields)
}

fn strip_placeholders(text: &str) -> String {
    let mut out = text.to_owned();
    for id in placeholder::tokens(text) {
        out = out.replace(&id.token(), " ");
    }
    out
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    haystack.match_indices(needle).any(|(start, _)| {
        let before = haystack[..start].chars().next_back();
        let after = haystack[start + needle.len()..].chars().next();
        !is_word(before) && !is_word(after)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms() -> Vec<GlossaryTerm> {
        vec![
            GlossaryTerm::translated("attention", "cơ chế chú ý"),
            GlossaryTerm::translated("self-attention", "tự chú ý"),
            GlossaryTerm::keep_english("Transformer"),
            GlossaryTerm::translated("layer", "lớp"),
        ]
    }

    fn names(found: Vec<&GlossaryTerm>) -> Vec<&str> {
        found.iter().map(|t| t.source_term.as_str()).collect()
    }

    #[test]
    fn matches_whole_words_case_insensitively() {
        let terms = terms();
        let found = relevant(&terms, "The TRANSFORMER uses Attention in every layer.");
        assert_eq!(names(found), ["attention", "Transformer", "layer"]);
    }

    #[test]
    fn does_not_match_inside_words() {
        let terms = terms();
        assert!(relevant(&terms, "Multilayer perceptrons and layered models.").is_empty());
    }

    #[test]
    fn hyphenated_term_also_matches_its_parts() {
        let terms = terms();
        let found = relevant(&terms, "We use self-attention.");
        assert_eq!(names(found), ["attention", "self-attention"]);
    }

    #[test]
    fn snapshot_hash_tracks_what_is_sent() {
        let terms = terms();
        let none = BTreeSet::new();
        let attention = [&terms[0]];
        let base = snapshot_hash(&attention, &none);

        assert_eq!(base, snapshot_hash(&attention, &none));
        assert_ne!(base, snapshot_hash(&[], &none));
        // Introduced terms lose the first-mention form, so the hash changes.
        let introduced = BTreeSet::from(["attention".to_owned()]);
        assert_ne!(base, snapshot_hash(&attention, &introduced));
        // A changed target changes the hash.
        let changed = GlossaryTerm::translated("attention", "sự chú ý");
        assert_ne!(base, snapshot_hash(&[&changed], &none));
        // Order does not matter.
        assert_eq!(
            snapshot_hash(&[&terms[0], &terms[2]], &none),
            snapshot_hash(&[&terms[2], &terms[0]], &none)
        );
    }

    #[test]
    fn ignores_placeholder_tokens() {
        let terms = vec![GlossaryTerm::translated("M1", "x")];
        assert!(relevant(&terms, "See ⟦M1⟧.").is_empty());
    }
}
