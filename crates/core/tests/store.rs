use paperz_core::store::Store;
use sqlx::Row;

async fn open_temp() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let store = Store::open(&dir.path().join("library.db"))
        .await
        .unwrap_or_else(|e| panic!("open store: {e}"));
    (dir, store)
}

async fn insert_paper(store: &Store) {
    sqlx::query(
        "INSERT INTO papers (doc_id, title, source_kind, source_ref, schema_version)
         VALUES ('d1', 'T', 'arxiv_latex', '2401.01234', 1)",
    )
    .execute(store.pool())
    .await
    .unwrap_or_else(|e| panic!("insert paper: {e}"));
    sqlx::query(
        "INSERT INTO blocks (doc_id, block_id, section_id, position, block_type, source_text)
         VALUES ('d1', 's1.b1', 's1', 0, 'paragraph', 'Hello')",
    )
    .execute(store.pool())
    .await
    .unwrap_or_else(|e| panic!("insert block: {e}"));
}

#[tokio::test]
async fn migrations_create_all_tables() {
    let (_dir, store) = open_temp().await;
    let rows = sqlx::query("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .fetch_all(store.pool())
        .await
        .unwrap_or_else(|e| panic!("list tables: {e}"));
    let names: Vec<String> = rows.iter().map(|r| r.get("name")).collect();
    for table in [
        "papers",
        "blocks",
        "translations",
        "revisions",
        "outdated_translations",
        "glossary_terms",
        "parse_cache",
        "translation_cache",
        "llm_usage",
        "settings",
    ] {
        assert!(names.iter().any(|n| n == table), "missing table {table}");
    }
    store.close().await;
}

#[tokio::test]
async fn opens_in_wal_mode_with_foreign_keys() {
    let (_dir, store) = open_temp().await;
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(store.pool())
        .await
        .unwrap_or_else(|e| panic!("journal_mode: {e}"));
    assert_eq!(mode.to_lowercase(), "wal");
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(store.pool())
        .await
        .unwrap_or_else(|e| panic!("foreign_keys: {e}"));
    assert_eq!(fk, 1);
    store.close().await;
}

#[tokio::test]
async fn reopening_is_idempotent() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("library.db");
    Store::open(&path)
        .await
        .unwrap_or_else(|e| panic!("first open: {e}"))
        .close()
        .await;
    Store::open(&path)
        .await
        .unwrap_or_else(|e| panic!("second open: {e}"))
        .close()
        .await;
}

#[tokio::test]
async fn translation_origin_is_constrained() {
    let (_dir, store) = open_temp().await;
    insert_paper(&store).await;
    let bad = sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin) VALUES ('d1', 's1.b1', 'x', 'robot')",
    )
    .execute(store.pool())
    .await;
    assert!(bad.is_err(), "origin must be 'machine' or 'human'");
    store.close().await;
}

#[tokio::test]
async fn translation_requires_existing_block() {
    let (_dir, store) = open_temp().await;
    insert_paper(&store).await;
    let orphan = sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin) VALUES ('d1', 's9.b9', 'x', 'machine')",
    )
    .execute(store.pool())
    .await;
    assert!(orphan.is_err(), "foreign key must reject unknown block");
    store.close().await;
}

#[tokio::test]
async fn deleting_paper_cascades() {
    let (_dir, store) = open_temp().await;
    insert_paper(&store).await;
    sqlx::query(
        "INSERT INTO translations (doc_id, block_id, text, origin) VALUES ('d1', 's1.b1', 'Xin chào', 'human')",
    )
    .execute(store.pool())
    .await
    .unwrap_or_else(|e| panic!("insert translation: {e}"));
    sqlx::query("DELETE FROM papers WHERE doc_id = 'd1'")
        .execute(store.pool())
        .await
        .unwrap_or_else(|e| panic!("delete: {e}"));
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM translations")
        .fetch_one(store.pool())
        .await
        .unwrap_or_else(|e| panic!("count: {e}"));
    assert_eq!(left, 0);
    store.close().await;
}

#[tokio::test]
async fn only_one_approved_glossary_entry_per_term() {
    let (_dir, store) = open_temp().await;
    let insert = |status: &'static str, target: &'static str| {
        sqlx::query(
            "INSERT INTO glossary_terms (source_term, target_term, status) VALUES ('Attention', ?, ?)",
        )
        .bind(target)
        .bind(status)
        .execute(store.pool())
    };
    insert("approved", "cơ chế chú ý")
        .await
        .unwrap_or_else(|e| panic!("first approved: {e}"));
    insert("pending", "sự chú ý")
        .await
        .unwrap_or_else(|e| panic!("pending alternative is allowed: {e}"));
    assert!(
        insert("approved", "chú ý").await.is_err(),
        "second approved entry for the same term must be rejected"
    );
    store.close().await;
}

#[tokio::test]
async fn glossary_term_needs_target_unless_kept_in_english() {
    let (_dir, store) = open_temp().await;
    let missing = sqlx::query("INSERT INTO glossary_terms (source_term) VALUES ('Transformer')")
        .execute(store.pool())
        .await;
    assert!(missing.is_err());
    sqlx::query("INSERT INTO glossary_terms (source_term, keep_english) VALUES ('Transformer', 1)")
        .execute(store.pool())
        .await
        .unwrap_or_else(|e| panic!("keep_english without target is allowed: {e}"));
    store.close().await;
}

/// Migration 0002 rebuilds `blocks`: existing rows, translations and revisions
/// survive, foreign keys stay on, and the new `heading` type is accepted.
#[tokio::test]
async fn heading_migration_keeps_existing_data() {
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let path = dir.path().join("library.db");
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .connect_with(options)
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"));
    let mut first = sqlx::migrate!("./migrations");
    first.migrations = first.migrations[..1].to_vec().into();
    first
        .run(&pool)
        .await
        .unwrap_or_else(|e| panic!("migration 1: {e}"));
    for sql in [
        "INSERT INTO papers (doc_id, title, source_kind, source_ref, schema_version)
         VALUES ('d1', 'T', 'arxiv_latex', 'x', 1)",
        "INSERT INTO blocks (doc_id, block_id, section_id, position, block_type, source_text)
         VALUES ('d1', 's1.b1', 's1', 0, 'paragraph', 'Hello')",
        "INSERT INTO translations (doc_id, block_id, text, origin) VALUES ('d1', 's1.b1', 'Chào', 'human')",
        "INSERT INTO revisions (doc_id, block_id, text, origin) VALUES ('d1', 's1.b1', 'Chào', 'human')",
    ] {
        sqlx::query(sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    pool.close().await;

    let store = Store::open(&path)
        .await
        .unwrap_or_else(|e| panic!("open: {e}"));
    let text: String = sqlx::query_scalar("SELECT text FROM translations WHERE block_id = 's1.b1'")
        .fetch_one(store.pool())
        .await
        .unwrap_or_else(|e| panic!("translation: {e}"));
    assert_eq!(text, "Chào");
    let revisions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM revisions")
        .fetch_one(store.pool())
        .await
        .unwrap_or_else(|e| panic!("revisions: {e}"));
    assert_eq!(revisions, 1);
    sqlx::query(
        "INSERT INTO blocks (doc_id, block_id, section_id, position, block_type, source_text)
         VALUES ('d1', 's1.h', 's1', 0, 'heading', 'Intro')",
    )
    .execute(store.pool())
    .await
    .unwrap_or_else(|e| panic!("heading row: {e}"));
    let warnings: String = sqlx::query_scalar(
        "INSERT INTO parse_cache (file_sha256, parser, parser_version, document_json)
         VALUES ('a', 'latex', '1', '{}') RETURNING warnings_json",
    )
    .fetch_one(store.pool())
    .await
    .unwrap_or_else(|e| panic!("parse_cache: {e}"));
    assert_eq!(warnings, "[]");

    // Foreign keys still cascade through the rebuilt table.
    sqlx::query("DELETE FROM papers WHERE doc_id = 'd1'")
        .execute(store.pool())
        .await
        .unwrap_or_else(|e| panic!("delete: {e}"));
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM blocks) + (SELECT COUNT(*) FROM translations)
              + (SELECT COUNT(*) FROM revisions)",
    )
    .fetch_one(store.pool())
    .await
    .unwrap_or_else(|e| panic!("count: {e}"));
    assert_eq!(left, 0);
    let fk_errors: Vec<(String,)> =
        sqlx::query_as("SELECT \"table\" FROM pragma_foreign_key_check")
            .fetch_all(store.pool())
            .await
            .unwrap_or_else(|e| panic!("fk check: {e}"));
    assert!(fk_errors.is_empty());
    store.close().await;
}

#[tokio::test]
async fn settings_are_replaced_not_duplicated() {
    use paperz_core::settings;
    let (_dir, store) = open_temp().await;
    let get = || settings::get(&store, "k");
    assert_eq!(get().await.ok(), Some(None));
    for value in ["a", "b"] {
        settings::set(&store, "k", value)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(get().await.ok(), Some(Some(value.to_owned())));
    }
}
