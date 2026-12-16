//! Checks on a translation that need no LLM: numbers kept, text left untranslated, approved
//! glossary terms used, a plausible length, and Vietnamese typography.
//!
//! They run when a section is shown ([`crate::library::Library::section_view`]), so they
//! always see the current text and glossary; nothing is stored. Each finding is a hint for
//! the reader, never a reason to reject a translation. A source text that changed since it
//! was translated is reported elsewhere (outdated translations).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use crate::glossary::{self, GlossaryTerm};

/// Source texts shorter than this (in characters) are not checked for length.
const MIN_LENGTH_CHECKED: usize = 40;
/// Translation length as a share of the source's, in percent, outside of which it is flagged.
const LENGTH_RANGE: (u32, u32) = (80, 160);
/// Untranslated: at least this many English function words…
const MIN_ENGLISH_WORDS: usize = 3;
/// …making up more than this share of the words, in percent.
const ENGLISH_SHARE: usize = 15;

/// Common English words that a Vietnamese translation should not contain.
const FUNCTION_WORDS: &[&str] = &[
    "the", "of", "and", "to", "in", "is", "are", "that", "for", "with", "as", "on", "by", "this",
    "be", "we", "it", "from", "which", "an", "or", "at", "can", "not", "our", "these", "has",
    "have", "was", "were", "their", "its", "than", "also", "such", "into", "between", "while",
    "when", "where", "how", "what", "both", "each", "only", "more", "most", "other", "using",
    "used", "based", "however", "there", "they", "been", "will", "would", "should", "may",
];

/// Words of spoken Vietnamese, out of place in a paper.
const COLLOQUIAL: &[&str] = &["nhé", "nhỉ", "ạ", "nha", "đấy"];

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CheckIssue {
    /// Numbers of the source not in the translation, or the other way round (as written in
    /// the source; the translation may write `0,5` for `0.5` and `1.000` for `1,000`).
    Numbers {
        missing: Vec<String>,
        added: Vec<String>,
    },
    /// Digits of another script (`٣`, `３`).
    ForeignDigits,
    /// Much of the text is still English.
    Untranslated,
    /// An approved glossary term of the source is not written as the glossary says.
    TermNotUsed {
        source_term: String,
        /// `None` when the term is to be kept in English.
        target_term: Option<String>,
    },
    /// The translation is much shorter or longer than the source.
    Length { percent: u32 },
    /// A space before `, . ; : ? !`.
    SpaceBeforePunctuation,
    /// A space just inside parentheses: `( x )`.
    SpaceInParentheses,
    /// Spoken Vietnamese (`nhé`, `ạ`…).
    Colloquial { word: String },
    /// A heading that ends with a period.
    HeadingPeriod,
}

/// Every finding for `translation` of `source`. `heading` for section headings; `terms`
/// are the approved glossary terms.
pub fn check(
    source: &str,
    translation: &str,
    heading: bool,
    terms: &[GlossaryTerm],
) -> Vec<CheckIssue> {
    let src = without_placeholders(source, " ");
    // A letter, so lint rules see a word where a token was (`⟦M1⟧ .` stays a space).
    let tr = without_placeholders(translation, "X");
    let mut issues = Vec::new();
    if tr.trim().is_empty() {
        return issues;
    }

    if let Some(issue) = numbers(&src, &tr) {
        issues.push(issue);
    }
    if tr.chars().any(|c| is_decimal_digit(c) && !src.contains(c)) {
        issues.push(CheckIssue::ForeignDigits);
    }
    if untranslated(&tr) {
        issues.push(CheckIssue::Untranslated);
    }
    let lower = tr.to_lowercase();
    for term in glossary::relevant(terms, source) {
        let wanted = if term.keep_english {
            Some(term.source_term.to_lowercase())
        } else {
            term.target_term.as_ref().map(|t| t.to_lowercase())
        };
        if let Some(wanted) = wanted.filter(|w| !w.trim().is_empty())
            && !lower.contains(wanted.trim())
        {
            issues.push(CheckIssue::TermNotUsed {
                source_term: term.source_term.clone(),
                target_term: term.target_term.clone(),
            });
        }
    }
    let (src_len, tr_len) = (src.trim().chars().count(), tr.trim().chars().count());
    if !heading && src_len >= MIN_LENGTH_CHECKED {
        let percent = u32::try_from(tr_len * 100 / src_len).unwrap_or(u32::MAX);
        if percent < LENGTH_RANGE.0 || percent > LENGTH_RANGE.1 {
            issues.push(CheckIssue::Length { percent });
        }
    }
    if space_before_punctuation(&tr) {
        issues.push(CheckIssue::SpaceBeforePunctuation);
    }
    if tr.contains("( ") || tr.contains(" )") {
        issues.push(CheckIssue::SpaceInParentheses);
    }
    if let Some(word) = words(&lower).find(|w| COLLOQUIAL.contains(w)) {
        issues.push(CheckIssue::Colloquial {
            word: word.to_owned(),
        });
    }
    let trimmed = tr.trim_end();
    if heading && trimmed.ends_with('.') && !trimmed.ends_with("...") {
        issues.push(CheckIssue::HeadingPeriod);
    }
    issues
}

/// A decimal digit of another script than ASCII (Arabic, Devanagari, full-width…).
fn is_decimal_digit(c: char) -> bool {
    const ZEROS: [u32; 8] = [0x660, 0x6F0, 0x966, 0x9E6, 0xE50, 0xFF10, 0x1D7CE, 0x1040];
    let code = u32::from(c);
    ZEROS.iter().any(|zero| (*zero..zero + 10).contains(&code))
}

/// `text` with every placeholder token replaced by `with`, and formatting marks
/// (`⟦F1⟧`, `⟦/F1⟧`) removed, as they sit inside words' text.
fn without_placeholders(text: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('⟦') {
        out.push_str(&rest[..open]);
        match rest[open..].find('⟧') {
            Some(close) => {
                let inner = &rest[open + '⟦'.len_utf8()..open + close];
                if !inner.trim_start_matches('/').starts_with('F') {
                    out.push_str(with);
                }
                rest = &rest[open + close + '⟧'.len_utf8()..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn untranslated(translation: &str) -> bool {
    let lower = translation.to_lowercase();
    let all: Vec<&str> = words(&lower)
        .filter(|w| w.chars().any(char::is_alphabetic))
        .collect();
    let english = all.iter().filter(|w| FUNCTION_WORDS.contains(w)).count();
    english >= MIN_ENGLISH_WORDS && english * 100 > ENGLISH_SHARE * all.len()
}

fn space_before_punctuation(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(3).enumerate().any(|(i, w)| {
        let next = chars.get(i + 3).copied();
        let after_word = w[1] == ' ' && !w[0].is_whitespace() && w[0] != '.';
        after_word
            && match w[2] {
                ',' | ';' | ':' | '?' | '!' => true,
                // ` .5` is a number and ` ...` an ellipsis.
                '.' => !next.is_some_and(|c| c.is_ascii_digit() || c == '.'),
                _ => false,
            }
    })
}

/// The numbers of `text`, read as English writes them: `1,000` is one thousand, `0.5` a half.
fn numbers_english(text: &str) -> Vec<String> {
    read_numbers(text, ',', '.')
}

/// The numbers of `text`, read as Vietnamese writes them: `1.000` is one thousand, `0,5` a
/// half. Written back in the English form, to compare.
fn numbers_vietnamese(text: &str) -> Vec<String> {
    read_numbers(text, '.', ',')
}

/// Numbers with `thousands` between groups of three digits and `decimal` before decimals,
/// normalized to plain digits with `.` for decimals.
fn read_numbers(text: &str, thousands: char, decimal: char) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        let mut number = String::new();
        let mut seen_decimal = false;
        while i < chars.len() {
            let c = chars[i];
            if c.is_ascii_digit() {
                number.push(c);
                i += 1;
                continue;
            }
            let digits_after = chars[i + 1..]
                .iter()
                .take_while(|d| d.is_ascii_digit())
                .count();
            if c == thousands && !seen_decimal && digits_after == 3 {
                i += 1;
            } else if c == decimal && !seen_decimal && digits_after > 0 {
                number.push('.');
                seen_decimal = true;
                i += 1;
            } else {
                break;
            }
        }
        out.push(number);
    }
    out
}

fn multiset(items: &[String]) -> BTreeMap<&str, usize> {
    let mut map = BTreeMap::new();
    for item in items {
        *map.entry(item.as_str()).or_insert(0) += 1;
    }
    map
}

/// What `a` has more of than `b`.
fn minus(a: &[String], b: &[String]) -> Vec<String> {
    let mut have = multiset(b);
    let mut out = Vec::new();
    for item in a {
        match have.get_mut(item.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => out.push(item.clone()),
        }
    }
    out
}

fn numbers(source: &str, translation: &str) -> Option<CheckIssue> {
    let src = numbers_english(source);
    // The translation may keep the English form or use the Vietnamese one: take the
    // reading that fits best.
    let (missing, added) = [
        numbers_english(translation),
        numbers_vietnamese(translation),
    ]
    .into_iter()
    .map(|tr| (minus(&src, &tr), minus(&tr, &src)))
    .min_by_key(|(m, a)| m.len() + a.len())?;
    (!missing.is_empty() || !added.is_empty()).then_some(CheckIssue::Numbers { missing, added })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str, translation: &str) -> Vec<CheckIssue> {
        check(source, translation, false, &[])
    }

    #[test]
    fn a_good_translation_passes() {
        assert_eq!(
            kinds(
                "We train ⟦M1⟧ models on 1,000 images with a rate of 0.5 for 3 epochs.",
                "Chúng tôi huấn luyện ⟦M1⟧ mô hình trên 1.000 ảnh với tốc độ 0,5 trong 3 epoch."
            ),
            []
        );
    }

    #[test]
    fn numbers_may_keep_the_english_form() {
        assert_eq!(
            kinds(
                "Accuracy rose from 71.2 to 75.4 on 1,000 images.",
                "Độ chính xác tăng từ 71.2 lên 75.4 trên 1,000 ảnh."
            ),
            []
        );
    }

    #[test]
    fn dropped_and_changed_numbers_are_found() {
        assert_eq!(
            kinds(
                "Accuracy rose from 71.2 to 75.4 in 2019.",
                "Độ chính xác tăng từ 71,2 lên 75,8 trong năm."
            ),
            [CheckIssue::Numbers {
                missing: vec!["75.4".into(), "2019".into()],
                added: vec!["75.8".into()],
            }]
        );
    }

    #[test]
    fn numbers_inside_placeholders_do_not_count() {
        assert_eq!(kinds("See ⟦C12⟧ and ⟦M3⟧.", "Xem ⟦C12⟧ và ⟦M3⟧."), []);
    }

    #[test]
    fn foreign_digits_are_found() {
        assert!(kinds("In 3 steps.", "Trong ３ bước.").contains(&CheckIssue::ForeignDigits));
    }

    #[test]
    fn english_left_in_the_translation() {
        assert!(
            kinds(
                "We show that the method works for all of the tasks.",
                "We show that the method works for all of the tasks."
            )
            .contains(&CheckIssue::Untranslated)
        );
        // A few English names are fine.
        assert!(
            !kinds(
                "The model of the Transformer.",
                "Mô hình Transformer của Vaswani và cộng sự."
            )
            .contains(&CheckIssue::Untranslated)
        );
    }

    #[test]
    fn glossary_terms_must_be_used() {
        let terms = [
            GlossaryTerm::translated("dataset", "tập dữ liệu"),
            GlossaryTerm::keep_english("Transformer"),
        ];
        let issues = check(
            "The dataset trains a Transformer.",
            "Bộ dữ liệu huấn luyện một bộ biến đổi.",
            false,
            &terms,
        );
        assert_eq!(
            issues,
            [
                CheckIssue::TermNotUsed {
                    source_term: "dataset".into(),
                    target_term: Some("tập dữ liệu".into())
                },
                CheckIssue::TermNotUsed {
                    source_term: "Transformer".into(),
                    target_term: None
                },
            ]
        );
        assert_eq!(
            check(
                "The dataset trains a Transformer.",
                "Tập dữ liệu huấn luyện một Transformer.",
                false,
                &terms
            ),
            []
        );
    }

    #[test]
    fn length_far_from_the_source() {
        let source = "This is a fairly long sentence about the results of our experiments.";
        assert_eq!(
            kinds(source, "Kết quả."),
            [CheckIssue::Length { percent: 11 }]
        );
        assert_eq!(kinds("Short.", "Một câu dài hơn nhiều so với câu gốc."), []);
    }

    #[test]
    fn vietnamese_typography() {
        let issues = kinds(
            "It works, as shown (see below).",
            "Nó chạy , như thấy ( xem dưới ) nhé.",
        );
        assert!(
            issues.contains(&CheckIssue::SpaceBeforePunctuation),
            "{issues:?}"
        );
        assert!(
            issues.contains(&CheckIssue::SpaceInParentheses),
            "{issues:?}"
        );
        assert!(issues.contains(&CheckIssue::Colloquial {
            word: "nhé".into()
        }));
        // A token before punctuation is a word, and ` .5` is a number.
        assert_eq!(kinds("It is ⟦M1⟧.", "Nó là ⟦M1⟧."), []);
        assert_eq!(kinds("A rate of .5 is used.", "Dùng tốc độ .5 ở đây."), []);
    }

    #[test]
    fn headings_end_without_a_period() {
        assert_eq!(
            check("Related work", "Các công trình liên quan.", true, &[]),
            [CheckIssue::HeadingPeriod]
        );
        assert_eq!(
            check("Related work", "Các công trình liên quan", true, &[]),
            []
        );
    }
}
