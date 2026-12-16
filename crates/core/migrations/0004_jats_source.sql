-- no-transaction
-- Papers imported as full-text JATS XML (PubMed Central, Europe PMC) (architecture.md, section 5.1):
-- `papers.source_kind` gains 'jats'. SQLite cannot change a CHECK constraint in
-- place, so the table is rebuilt as in 0002, with foreign keys off so that dropping the
-- old table does not cascade into the tables that reference it.

PRAGMA foreign_keys = OFF;

BEGIN;

CREATE TABLE papers_new (
    doc_id          TEXT PRIMARY KEY NOT NULL,
    title           TEXT NOT NULL,
    authors_json    TEXT NOT NULL DEFAULT '[]',
    source_kind     TEXT NOT NULL
                    CHECK (source_kind IN ('arxiv_latex', 'pdf_basic', 'pdf_full', 'jats')),
    source_ref      TEXT NOT NULL,
    schema_version  INTEGER NOT NULL,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
INSERT INTO papers_new
    (doc_id, title, authors_json, source_kind, source_ref, schema_version, created_at, updated_at)
    SELECT doc_id, title, authors_json, source_kind, source_ref, schema_version, created_at, updated_at
    FROM papers;
DROP TABLE papers;
ALTER TABLE papers_new RENAME TO papers;

COMMIT;

PRAGMA foreign_keys = ON;
