-- Initial library schema (architecture.md, section 9).
-- Timestamps are UTC ISO-8601 strings.

CREATE TABLE papers (
    doc_id          TEXT PRIMARY KEY NOT NULL,
    title           TEXT NOT NULL,
    authors_json    TEXT NOT NULL DEFAULT '[]',
    source_kind     TEXT NOT NULL CHECK (source_kind IN ('arxiv_latex', 'pdf_basic', 'pdf_full')),
    source_ref      TEXT NOT NULL,
    schema_version  INTEGER NOT NULL,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- One row per block of a paper's Document, in reading order.
CREATE TABLE blocks (
    doc_id      TEXT NOT NULL REFERENCES papers (doc_id) ON DELETE CASCADE,
    block_id    TEXT NOT NULL,
    section_id  TEXT NOT NULL,
    position    INTEGER NOT NULL,
    block_type  TEXT NOT NULL CHECK (block_type IN ('paragraph', 'equation', 'figure', 'table', 'code')),
    -- Text sent for translation (paragraph text or caption); NULL for equation/code.
    source_text TEXT,
    PRIMARY KEY (doc_id, block_id)
);
CREATE INDEX blocks_by_position ON blocks (doc_id, position);

-- The current translation of each block. History lives in `revisions`.
CREATE TABLE translations (
    doc_id          TEXT NOT NULL,
    block_id        TEXT NOT NULL,
    text            TEXT NOT NULL,
    -- 'human' translations are never overwritten without user confirmation.
    origin          TEXT NOT NULL CHECK (origin IN ('machine', 'human')),
    model           TEXT,
    prompt_version  TEXT,
    mode            TEXT CHECK (mode IN ('draft', 'careful')),
    status          TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok', 'needs_review')),
    updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (doc_id, block_id),
    FOREIGN KEY (doc_id, block_id) REFERENCES blocks (doc_id, block_id) ON DELETE CASCADE
);

-- Every change to a translation, for undo.
CREATE TABLE revisions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id      TEXT NOT NULL,
    block_id    TEXT NOT NULL,
    text        TEXT NOT NULL,
    origin      TEXT NOT NULL CHECK (origin IN ('machine', 'human')),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    FOREIGN KEY (doc_id, block_id) REFERENCES blocks (doc_id, block_id) ON DELETE CASCADE
);
CREATE INDEX revisions_by_block ON revisions (doc_id, block_id, id);

-- EN-VI glossary. Agents may only insert rows with status 'pending'.
CREATE TABLE glossary_terms (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    source_term   TEXT NOT NULL,
    target_term   TEXT,
    keep_english  INTEGER NOT NULL DEFAULT 0 CHECK (keep_english IN (0, 1)),
    status        TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('approved', 'pending', 'rejected')),
    note          TEXT,
    -- 'user', or the agent/tool that proposed the term.
    proposed_by   TEXT NOT NULL DEFAULT 'user',
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (keep_english = 1 OR target_term IS NOT NULL)
);
-- At most one approved entry per source term (case-insensitive).
CREATE UNIQUE INDEX glossary_approved_term ON glossary_terms (source_term COLLATE NOCASE)
    WHERE status = 'approved';

-- Parse results, keyed by sha256(file) + parser + parser_version.
CREATE TABLE parse_cache (
    file_sha256     TEXT NOT NULL,
    parser          TEXT NOT NULL,
    parser_version  TEXT NOT NULL,
    document_json   TEXT NOT NULL,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (file_sha256, parser, parser_version)
);

-- Translation results, keyed by
-- sha256(source_text + glossary_snapshot_hash + model_id + prompt_version + mode).
CREATE TABLE translation_cache (
    cache_key   TEXT PRIMARY KEY NOT NULL,
    text        TEXT NOT NULL,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- Token usage and cost per LLM request.
CREATE TABLE llm_usage (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    provider       TEXT NOT NULL,
    model          TEXT NOT NULL,
    input_tokens   INTEGER NOT NULL,
    output_tokens  INTEGER NOT NULL,
    cost_usd       REAL,
    doc_id         TEXT REFERENCES papers (doc_id) ON DELETE SET NULL,
    created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE settings (
    key    TEXT PRIMARY KEY NOT NULL,
    value  TEXT NOT NULL
);
