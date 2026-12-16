use std::collections::BTreeMap;

use paperz_core::placeholder::{
    Mark, PlaceholderAllocator, PlaceholderId, PlaceholderIssue, RestoreError, check, marks,
    restore, restore_with, strip, tokens,
};
use paperz_core::schema::{Placeholder, PlaceholderKind};

fn id(s: &str) -> PlaceholderId {
    s.parse().unwrap_or_else(|e| panic!("valid id {s}: {e}"))
}

fn mark(s: &str) -> Mark {
    s.parse().unwrap_or_else(|e| panic!("valid mark {s}: {e}"))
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
        vec![PlaceholderIssue::Missing { id: mark("C1") }]
    );
}

#[test]
fn check_reports_missing_when_one_of_two_repeats_is_dropped() {
    let src = "⟦M1⟧ then ⟦M1⟧";
    let dst = "⟦M1⟧ rồi";
    assert_eq!(
        check(src, dst),
        vec![PlaceholderIssue::Missing { id: mark("M1") }]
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
            id: mark("C1"),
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
        vec![PlaceholderIssue::Unknown { id: mark("M2") }]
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
            PlaceholderIssue::Missing { id: mark("M1") },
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
        vec![PlaceholderIssue::Missing { id: mark("C1") }]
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
                id: mark("M1"),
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
                id: mark("M1"),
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
            id: mark("M1"),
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
        vec![PlaceholderIssue::Missing { id: mark("M1") }]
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
            PlaceholderIssue::Missing { id: mark("C1") },
            PlaceholderIssue::Missing { id: mark("M1") },
            PlaceholderIssue::Duplicated {
                id: mark("R1"),
                expected: 1,
                found: 2
            },
            PlaceholderIssue::Unknown { id: mark("U1") },
        ]
    );
}

#[test]
fn issues_have_readable_messages() {
    let msg = PlaceholderIssue::Missing { id: mark("C1") }.to_string();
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

// ---------- formatting pairs ----------

const BOLD_SRC: &str = "We ⟦F1⟧propose⟦/F1⟧ a method with ⟦M1⟧.";

#[test]
fn format_marks_parse_and_print() {
    assert_eq!(mark("/F1").to_string(), "/F1");
    assert_eq!(mark("/F1").token(), "⟦/F1⟧");
    assert!(
        "/M1".parse::<Mark>().is_err(),
        "only formatting marks close"
    );
    assert_eq!(marks(BOLD_SRC), vec![mark("F1"), mark("/F1"), mark("M1")]);
    assert_eq!(tokens(BOLD_SRC), vec![id("F1"), id("F1"), id("M1")]);
}

#[test]
fn check_accepts_kept_and_moved_pairs() {
    assert_eq!(
        check(
            BOLD_SRC,
            "Chúng tôi ⟦F1⟧đề xuất⟦/F1⟧ một phương pháp với ⟦M1⟧."
        ),
        []
    );
    assert_eq!(
        check(
            BOLD_SRC,
            "Với ⟦M1⟧, chúng tôi ⟦F1⟧đề xuất⟦/F1⟧ phương pháp."
        ),
        []
    );
}

#[test]
fn check_reports_dropped_format_marks() {
    assert_eq!(
        check(BOLD_SRC, "Chúng tôi ⟦F1⟧đề xuất một phương pháp với ⟦M1⟧."),
        vec![PlaceholderIssue::Missing { id: mark("/F1") }]
    );
    assert_eq!(
        check(BOLD_SRC, "Chúng tôi đề xuất một phương pháp với ⟦M1⟧."),
        vec![
            PlaceholderIssue::Missing { id: mark("F1") },
            PlaceholderIssue::Missing { id: mark("/F1") },
        ]
    );
}

#[test]
fn check_reports_duplicated_format_marks() {
    assert_eq!(
        check(BOLD_SRC, "⟦F1⟧Chúng tôi⟦/F1⟧ ⟦F1⟧đề xuất⟦/F1⟧ với ⟦M1⟧."),
        vec![
            PlaceholderIssue::Duplicated {
                id: mark("F1"),
                expected: 1,
                found: 2
            },
            PlaceholderIssue::Duplicated {
                id: mark("/F1"),
                expected: 1,
                found: 2
            },
        ]
    );
}

#[test]
fn check_reports_translated_format_marks() {
    let issues = check(BOLD_SRC, "Chúng tôi ⟦Đậm1⟧đề xuất⟦/Đậm1⟧ với ⟦M1⟧.");
    assert!(
        issues.contains(&PlaceholderIssue::Missing { id: mark("F1") }),
        "{issues:?}"
    );
    assert!(
        issues.contains(&PlaceholderIssue::Missing { id: mark("/F1") }),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| matches!(i, PlaceholderIssue::Malformed { .. }))
    );
}

#[test]
fn check_reports_altered_format_marks() {
    assert_eq!(
        check(BOLD_SRC, "Chúng tôi [F1]đề xuất[/F1] với ⟦M1⟧."),
        vec![
            PlaceholderIssue::Altered {
                id: mark("F1"),
                found: "[F1]".into()
            },
            PlaceholderIssue::Altered {
                id: mark("/F1"),
                found: "[/F1]".into()
            },
        ]
    );
    assert_eq!(
        check(BOLD_SRC, "Chúng tôi ⟦F1⟧đề xuất⟦ /f1⟧ với ⟦M1⟧."),
        vec![PlaceholderIssue::Altered {
            id: mark("/F1"),
            found: "⟦ /f1⟧".into()
        }]
    );
}

#[test]
fn check_reports_pairs_in_the_wrong_order() {
    assert_eq!(
        check(BOLD_SRC, "Chúng tôi ⟦/F1⟧đề xuất⟦F1⟧ với ⟦M1⟧."),
        vec![PlaceholderIssue::Misnested { id: mark("/F1") }]
    );
}

#[test]
fn check_reports_crossed_pairs() {
    let source = "⟦F1⟧Bold ⟦F2⟧both⟦/F2⟧⟦/F1⟧ text.";
    assert_eq!(check(source, "⟦F1⟧Đậm ⟦F2⟧cả hai⟦/F2⟧⟦/F1⟧ chữ."), []);
    assert_eq!(
        check(source, "⟦F1⟧Đậm ⟦F2⟧cả hai⟦/F1⟧⟦/F2⟧ chữ."),
        vec![PlaceholderIssue::Misnested { id: mark("/F1") }]
    );
}

#[test]
fn a_mark_closing_an_unpaired_kind_is_malformed() {
    assert_eq!(
        check("See ⟦M1⟧.", "Xem ⟦M1⟧⟦/M1⟧."),
        vec![PlaceholderIssue::Malformed {
            found: "⟦/M1⟧".into()
        }]
    );
}

#[test]
fn restore_renders_pairs_and_strip_drops_them() {
    let mut alloc = PlaceholderAllocator::new();
    alloc.insert(PlaceholderKind::Format, "bold");
    alloc.insert(PlaceholderKind::MathInline, "x");
    let table = alloc.into_placeholders();
    let text = "Ta ⟦F1⟧đề xuất⟦/F1⟧ ⟦M1⟧.";
    assert_eq!(restore(text, &table).as_deref(), Ok("Ta đề xuất x."));
    let html = restore_with(text, &table, str::to_owned, |p, closing| {
        match (p.kind, closing) {
            (PlaceholderKind::Format, false) => "<b>".into(),
            (PlaceholderKind::Format, true) => "</b>".into(),
            _ => p.value.clone(),
        }
    });
    assert_eq!(html.as_deref(), Ok("Ta <b>đề xuất</b> x."));
    assert_eq!(strip(text, "·"), "Ta đề xuất ·.");
}
