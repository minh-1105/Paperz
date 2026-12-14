use std::collections::BTreeMap;

use paperz_core::placeholder::{
    PlaceholderAllocator, PlaceholderId, PlaceholderIssue, RestoreError, check, restore, tokens,
};
use paperz_core::schema::{Placeholder, PlaceholderKind};

fn id(s: &str) -> PlaceholderId {
    s.parse().unwrap_or_else(|e| panic!("valid id {s}: {e}"))
}

fn table() -> BTreeMap<String, Placeholder> {
    let mut alloc = PlaceholderAllocator::new();
    alloc.insert(PlaceholderKind::MathInline, r"\mathcal{O}(n^2)");
    alloc.insert(PlaceholderKind::Citation, r"\cite{vaswani2017}");
    alloc.into_placeholders()
}

// ---------- ids ----------

#[test]
fn id_roundtrips_through_display_and_parse() {
    for s in ["M1", "C12", "R3", "U4", "K100"] {
        assert_eq!(id(s).to_string(), s);
    }
    assert_eq!(id("M1").token(), "⟦M1⟧");
    assert_eq!(id("C2").kind, PlaceholderKind::Citation);
}

#[test]
fn id_rejects_invalid_forms() {
    for s in ["", "M", "M0", "M01", "X1", "m1", "M1a", " M1", "MM1", "M-1"] {
        assert!(
            s.parse::<PlaceholderId>().is_err(),
            "{s:?} must be rejected"
        );
    }
}

// ---------- allocator ----------

#[test]
fn allocator_numbers_each_kind_separately() {
    let mut alloc = PlaceholderAllocator::new();
    assert_eq!(alloc.insert(PlaceholderKind::MathInline, "a"), "⟦M1⟧");
    assert_eq!(alloc.insert(PlaceholderKind::MathInline, "b"), "⟦M2⟧");
    assert_eq!(alloc.insert(PlaceholderKind::Citation, "c"), "⟦C1⟧");
    assert_eq!(alloc.insert(PlaceholderKind::Url, "d"), "⟦U1⟧");
    let map = alloc.into_placeholders();
    assert_eq!(map.len(), 4);
    assert_eq!(map["M2"].value, "b");
    assert_eq!(map["U1"].kind, PlaceholderKind::Url);
}

#[test]
fn allocator_reuses_id_for_identical_content() {
    let mut alloc = PlaceholderAllocator::new();
    let first = alloc.insert(PlaceholderKind::Citation, r"\cite{x}");
    let again = alloc.insert(PlaceholderKind::Citation, r"\cite{x}");
    let other_kind = alloc.insert(PlaceholderKind::CodeInline, r"\cite{x}");
    assert_eq!(first, again);
    assert_ne!(first, other_kind);
    assert_eq!(alloc.into_placeholders().len(), 2);
}

#[test]
fn allocator_continues_from_existing_table() {
    let mut alloc = PlaceholderAllocator::from_existing(&table())
        .unwrap_or_else(|e| panic!("existing table is valid: {e}"));
    assert_eq!(alloc.insert(PlaceholderKind::MathInline, "new"), "⟦M2⟧");
    assert_eq!(
        alloc.insert(PlaceholderKind::Citation, r"\cite{vaswani2017}"),
        "⟦C1⟧"
    );
}

#[test]
fn allocator_rejects_invalid_existing_keys() {
    let mut map = table();
    map.insert(
        "Z9".into(),
        Placeholder {
            kind: PlaceholderKind::Url,
            value: "x".into(),
        },
    );
    assert!(PlaceholderAllocator::from_existing(&map).is_err());

    let mut mismatched = table();
    mismatched.insert(
        "M7".into(),
        Placeholder {
            kind: PlaceholderKind::Citation,
            value: "x".into(),
        },
    );
    assert!(
        PlaceholderAllocator::from_existing(&mismatched).is_err(),
        "key prefix must match kind"
    );
}

// ---------- tokens ----------

#[test]
fn tokens_are_listed_in_order() {
    let found = tokens("a ⟦C1⟧ b ⟦M1⟧ c ⟦C1⟧");
    assert_eq!(found, vec![id("C1"), id("M1"), id("C1")]);
    assert!(tokens("no placeholders here").is_empty());
    assert!(tokens("broken ⟦M 1⟧").is_empty());
}

// ---------- check: valid translations ----------

#[test]
fn check_accepts_reordered_placeholders() {
    let src = "We propose ⟦M1⟧ with ⟦C1⟧.";
    let dst = "Với ⟦C1⟧, chúng tôi đề xuất ⟦M1⟧.";
    assert_eq!(check(src, dst), vec![]);
}

#[test]
fn check_accepts_repeated_placeholder_when_source_repeats_it() {
    let src = "⟦M1⟧ and again ⟦M1⟧";
    let dst = "⟦M1⟧ và lần nữa ⟦M1⟧";
    assert_eq!(check(src, dst), vec![]);
}

#[test]
fn check_accepts_text_without_placeholders() {
    assert_eq!(check("Hello world.", "Xin chào thế giới."), vec![]);
}

// ---------- check: placeholder dropped ----------

#[test]
fn check_reports_missing_placeholder() {
    let src = "We propose ⟦M1⟧ with ⟦C1⟧.";
    let dst = "Chúng tôi đề xuất ⟦M1⟧.";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Missing { id: id("C1") }]
    );
}

#[test]
fn check_reports_missing_when_one_of_two_repeats_is_dropped() {
    let src = "⟦M1⟧ then ⟦M1⟧";
    let dst = "⟦M1⟧ rồi";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Missing { id: id("M1") }]
    );
}

// ---------- check: placeholder duplicated ----------

#[test]
fn check_reports_duplicated_placeholder() {
    let src = "We cite ⟦C1⟧.";
    let dst = "Chúng tôi trích dẫn ⟦C1⟧ ⟦C1⟧.";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Duplicated {
            id: id("C1"),
            expected: 1,
            found: 2
        }]
    );
}

#[test]
fn check_reports_unknown_placeholder() {
    let src = "We propose ⟦M1⟧.";
    let dst = "Chúng tôi đề xuất ⟦M1⟧ và ⟦M2⟧.";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Unknown { id: id("M2") }]
    );
}

// ---------- check: placeholder translated ----------

#[test]
fn check_reports_placeholder_whose_id_was_translated() {
    let src = "We propose ⟦M1⟧.";
    let dst = "Chúng tôi đề xuất ⟦Toán1⟧.";
    assert_eq!(
        check(src, dst),
        vec![
            PlaceholderIssue::Missing { id: id("M1") },
            PlaceholderIssue::Malformed {
                found: "⟦Toán1⟧".into()
            },
        ]
    );
}

#[test]
fn check_reports_placeholder_replaced_by_translated_content() {
    let src = "As shown in ⟦C1⟧.";
    let dst = "Như trình bày trong (Vaswani và cộng sự, 2017).";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Missing { id: id("C1") }]
    );
}

// ---------- check: brackets changed ----------

#[test]
fn check_reports_changed_brackets_as_altered() {
    let src = "We propose ⟦M1⟧ here.";
    for variant in [
        "[[M1]]", "[M1]", "〚M1〛", "【M1】", "{M1}", "(M1)", "<M1>", "⟨M1⟩", "⟦M1]", "[M1⟧",
    ] {
        let dst = format!("Chúng tôi đề xuất {variant} ở đây.");
        assert_eq!(
            check(src, &dst),
            vec![PlaceholderIssue::Altered {
                id: id("M1"),
                found: variant.into()
            }],
            "variant {variant}"
        );
    }
}

#[test]
fn check_reports_edited_token_as_altered() {
    let src = "We propose ⟦M1⟧ here.";
    for variant in ["⟦ M1 ⟧", "⟦m1⟧", "⟦M01⟧", "⟦M 1⟧"] {
        let dst = format!("Chúng tôi đề xuất {variant} ở đây.");
        assert_eq!(
            check(src, &dst),
            vec![PlaceholderIssue::Altered {
                id: id("M1"),
                found: variant.into()
            }],
            "variant {variant}"
        );
    }
}

#[test]
fn check_reports_bare_id_as_altered() {
    let src = "We propose ⟦M1⟧ with ⟦C1⟧.";
    let dst = "Chúng tôi đề xuất M1 với ⟦C1⟧.";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Altered {
            id: id("M1"),
            found: "M1".into()
        }]
    );
}

#[test]
fn check_does_not_mistake_longer_ids_for_altered_ones() {
    let src = "We propose ⟦M1⟧.";
    let dst = "Chúng tôi đề xuất [M12].";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Missing { id: id("M1") }]
    );
}

#[test]
fn check_reports_stray_bracket() {
    let src = "We propose ⟦M1⟧.";
    let dst = "Chúng tôi đề xuất ⟦M1⟧ ⟧.";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Malformed {
            found: "⟧".into()
        }]
    );
}

#[test]
fn issues_are_sorted_and_deterministic() {
    let src = "⟦M1⟧ ⟦C1⟧ ⟦R1⟧";
    let dst = "⟦R1⟧ ⟦R1⟧ ⟦U1⟧";
    assert_eq!(
        check(src, dst),
        vec![
            PlaceholderIssue::Missing { id: id("C1") },
            PlaceholderIssue::Missing { id: id("M1") },
            PlaceholderIssue::Duplicated {
                id: id("R1"),
                expected: 1,
                found: 2
            },
            PlaceholderIssue::Unknown { id: id("U1") },
        ]
    );
}

#[test]
fn issues_have_readable_messages() {
    let msg = PlaceholderIssue::Missing { id: id("C1") }.to_string();
    assert!(msg.contains("⟦C1⟧"), "{msg}");
}

// ---------- restore ----------

#[test]
fn restore_replaces_tokens_with_original_content() {
    let text = "Độ phức tạp ⟦M1⟧ theo ⟦C1⟧, và lại ⟦M1⟧.";
    let restored = restore(text, &table()).unwrap_or_else(|e| panic!("restore: {e}"));
    assert_eq!(
        restored,
        r"Độ phức tạp \mathcal{O}(n^2) theo \cite{vaswani2017}, và lại \mathcal{O}(n^2)."
    );
}

#[test]
fn restore_leaves_plain_text_unchanged() {
    assert_eq!(
        restore("Không có gì.", &table()).unwrap_or_else(|e| panic!("restore: {e}")),
        "Không có gì."
    );
}

#[test]
fn restore_rejects_unknown_placeholder() {
    assert_eq!(
        restore("⟦U9⟧", &table()),
        Err(RestoreError::UnknownPlaceholder { id: id("U9") })
    );
}

#[test]
fn restore_rejects_malformed_placeholder() {
    assert!(matches!(
        restore("x ⟦M 1⟧ y", &table()),
        Err(RestoreError::Malformed { .. })
    ));
}

#[test]
fn allocate_then_restore_roundtrips() {
    let mut alloc = PlaceholderAllocator::new();
    let text = format!(
        "We propose {} with {}, see {}.",
        alloc.insert(PlaceholderKind::MathInline, "$x^2$"),
        alloc.insert(PlaceholderKind::Citation, r"\cite{a}"),
        alloc.insert(PlaceholderKind::Url, "https://arxiv.org"),
    );
    let restored =
        restore(&text, &alloc.into_placeholders()).unwrap_or_else(|e| panic!("restore: {e}"));
    assert_eq!(
        restored,
        r"We propose $x^2$ with \cite{a}, see https://arxiv.org."
    );
}
