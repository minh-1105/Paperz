use paperz_core::glossary::GlossaryTerm;
use paperz_core::glossary::storage::{
    self, GlossaryError, ProposeOutcome, TermInput, TermStatus, USER,
};
use paperz_core::store::Store;

async fn open_temp() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let store = Store::open(&dir.path().join("library.db"))
        .await
        .unwrap_or_else(|e| panic!("open store: {e}"));
    (dir, store)
}

fn proposed_id(outcome: ProposeOutcome) -> i64 {
    match outcome {
        ProposeOutcome::Proposed { id } => id,
        other => panic!("expected Proposed, got {other:?}"),
    }
}

// ---------- user terms ----------

#[tokio::test]
async fn user_terms_are_approved_and_normalized() {
    let (_dir, store) = open_temp().await;
    let term = storage::add_term(
        &store,
        &TermInput {
            source_term: "  attention ".into(),
            target_term: Some(" cơ chế chú ý ".into()),
            keep_english: false,
            note: Some("   ".into()),
        },
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(term.source_term, "attention");
    assert_eq!(term.target_term.as_deref(), Some("cơ chế chú ý"));
    assert_eq!(term.note, None);
    assert_eq!(term.status, TermStatus::Approved);
    assert_eq!(term.proposed_by, USER);
}

#[tokio::test]
async fn invalid_terms_are_rejected() {
    let (_dir, store) = open_temp().await;
    for input in [
        TermInput::translated("  ", "x"),
        TermInput::translated("attention", "  "),
        TermInput {
            source_term: "attention".into(),
            ..TermInput::default()
        },
    ] {
        let result = storage::add_term(&store, &input).await;
        assert!(
            matches!(result, Err(GlossaryError::Invalid(_))),
            "{input:?}: {result:?}"
        );
    }
    // Kept in English needs no target.
    storage::add_term(&store, &TermInput::keep_english("Transformer"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test]
async fn one_approved_entry_per_term_case_insensitive() {
    let (_dir, store) = open_temp().await;
    let first = storage::add_term(&store, &TermInput::translated("Attention", "chú ý"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let second = storage::add_term(&store, &TermInput::translated("attention", "khác")).await;
    assert!(matches!(
        second,
        Err(GlossaryError::AlreadyApproved { existing_id, .. }) if existing_id == first.id
    ));
}

#[tokio::test]
async fn user_can_edit_and_delete() {
    let (_dir, store) = open_temp().await;
    let a = storage::add_term(&store, &TermInput::translated("attention", "chú ý"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let b = storage::add_term(&store, &TermInput::translated("layer", "lớp"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let edited = storage::update_term(
        &store,
        a.id,
        &TermInput::translated("attention", "cơ chế chú ý"),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(edited.target_term.as_deref(), Some("cơ chế chú ý"));
    assert_eq!(edited.status, TermStatus::Approved);

    // Renaming onto another approved term is refused.
    let clash = storage::update_term(&store, b.id, &TermInput::translated("ATTENTION", "x")).await;
    assert!(matches!(clash, Err(GlossaryError::AlreadyApproved { .. })));

    storage::delete_term(&store, b.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        storage::delete_term(&store, b.id).await,
        Err(GlossaryError::NotFound(_))
    ));
    assert!(matches!(
        storage::get_term(&store, b.id).await,
        Err(GlossaryError::NotFound(_))
    ));
}

// ---------- proposals ----------

#[tokio::test]
async fn proposals_are_pending_until_the_user_decides() {
    let (_dir, store) = open_temp().await;
    let id = proposed_id(
        storage::propose_term(
            &store,
            &TermInput::translated("dropout", "bỏ ngẫu nhiên"),
            "terminology-agent",
        )
        .await
        .unwrap_or_else(|e| panic!("{e}")),
    );
    let pending = storage::get_term(&store, id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.status, TermStatus::Pending);
    assert_eq!(pending.proposed_by, "terminology-agent");
    // Pending terms are not used for translation.
    assert!(
        storage::approved_terms(&store)
            .await
            .unwrap_or_else(|e| panic!("{e}"))
            .is_empty()
    );

    let approved = storage::approve_term(&store, id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(approved.status, TermStatus::Approved);
    assert_eq!(
        storage::approved_terms(&store)
            .await
            .unwrap_or_else(|e| panic!("{e}")),
        [GlossaryTerm::translated("dropout", "bỏ ngẫu nhiên")]
    );

    // Only pending terms can be approved or rejected.
    assert!(matches!(
        storage::reject_term(&store, id).await,
        Err(GlossaryError::NotPending {
            status: TermStatus::Approved,
            ..
        })
    ));
}

#[tokio::test]
async fn proposals_never_touch_existing_terms() {
    let (_dir, store) = open_temp().await;
    let approved = storage::add_term(&store, &TermInput::translated("attention", "cơ chế chú ý"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let outcome = storage::propose_term(
        &store,
        &TermInput::translated("Attention", "sự chú ý"),
        "mcp",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(outcome, ProposeOutcome::AlreadyApproved { id: approved.id });
    let unchanged = storage::get_term(&store, approved.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(unchanged, approved);

    let first = proposed_id(
        storage::propose_term(&store, &TermInput::keep_english("Transformer"), "mcp")
            .await
            .unwrap_or_else(|e| panic!("{e}")),
    );
    let again = storage::propose_term(&store, &TermInput::keep_english("transformer"), "agent")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(again, ProposeOutcome::AlreadyPending { id: first });

    // A different proposal for the same term is a separate pending row.
    proposed_id(
        storage::propose_term(
            &store,
            &TermInput::translated("Transformer", "bộ biến đổi"),
            "agent",
        )
        .await
        .unwrap_or_else(|e| panic!("{e}")),
    );
    let pending = storage::list_terms(&store, Some(TermStatus::Pending))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.len(), 2);
}

#[tokio::test]
async fn proposals_must_name_a_proposer_other_than_the_user() {
    let (_dir, store) = open_temp().await;
    for who in ["", "  ", "user", "USER"] {
        let result = storage::propose_term(&store, &TermInput::translated("a", "b"), who).await;
        assert!(matches!(result, Err(GlossaryError::Invalid(_))), "{who:?}");
    }
}

#[tokio::test]
async fn approving_conflicting_proposal_is_refused_and_rejecting_works() {
    let (_dir, store) = open_temp().await;
    let a = proposed_id(
        storage::propose_term(&store, &TermInput::translated("layer", "lớp"), "agent")
            .await
            .unwrap_or_else(|e| panic!("{e}")),
    );
    let b = proposed_id(
        storage::propose_term(&store, &TermInput::translated("layer", "tầng"), "agent")
            .await
            .unwrap_or_else(|e| panic!("{e}")),
    );
    storage::approve_term(&store, a)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        storage::approve_term(&store, b).await,
        Err(GlossaryError::AlreadyApproved { existing_id, .. }) if existing_id == a
    ));
    let rejected = storage::reject_term(&store, b)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(rejected.status, TermStatus::Rejected);
}

#[tokio::test]
async fn list_is_sorted_and_filterable() {
    let (_dir, store) = open_temp().await;
    for (s, t) in [("layer", "lớp"), ("Attention", "chú ý"), ("batch", "lô")] {
        storage::add_term(&store, &TermInput::translated(s, t))
            .await
            .unwrap_or_else(|e| panic!("{e}"));
    }
    storage::propose_term(
        &store,
        &TermInput::translated("epoch", "kỷ nguyên"),
        "agent",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let all: Vec<String> = storage::list_terms(&store, None)
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .map(|t| t.source_term)
        .collect();
    assert_eq!(all, ["Attention", "batch", "epoch", "layer"]);
    let approved = storage::list_terms(&store, Some(TermStatus::Approved))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(approved.len(), 3);
}

#[tokio::test]
async fn seed_terms_are_proposed_once_and_never_approved() {
    use paperz_core::glossary::seed::{SEED_PROPOSER, SEED_TERMS, seed_terms};
    let (_dir, store) = open_temp().await;
    // A term the user already approved is left as it is.
    storage::add_term(&store, &TermInput::translated("dataset", "bộ dữ liệu"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let first = seed_terms(&store).await.unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(first, SEED_TERMS.len() - 1);
    let pending = storage::list_terms(&store, Some(TermStatus::Pending))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pending.len(), SEED_TERMS.len() - 1);
    assert!(pending.iter().all(|t| t.proposed_by == SEED_PROPOSER));
    let approved = storage::approved_terms(&store)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        approved,
        [GlossaryTerm::translated("dataset", "bộ dữ liệu")]
    );

    // Rejected seeds do not come back.
    storage::reject_term(&store, pending[0].id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        seed_terms(&store).await.unwrap_or_else(|e| panic!("{e}")),
        0
    );
    let still = storage::list_terms(&store, Some(TermStatus::Pending))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(still.len(), SEED_TERMS.len() - 2);
}
