-- Translations whose source text disappeared or changed when a paper was
-- imported again. They no longer belong to any block, but may hold the user's work.
CREATE TABLE outdated_translations (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id             TEXT NOT NULL REFERENCES papers (doc_id) ON DELETE CASCADE,
    -- The block the translation was attached to; the ID may hold another text now.
    block_id           TEXT NOT NULL,
    source_text        TEXT NOT NULL,
    -- The placeholders used in the texts, as they were then.
    placeholders_json  TEXT NOT NULL,
    text               TEXT NOT NULL,
    origin             TEXT NOT NULL CHECK (origin IN ('machine', 'human')),
    model              TEXT,
    prompt_version     TEXT,
    mode               TEXT CHECK (mode IN ('draft', 'careful')),
    status             TEXT NOT NULL CHECK (status IN ('ok', 'needs_review')),
    -- The block's revisions, oldest first: [{"text", "origin", "created_at"}].
    revisions_json     TEXT NOT NULL,
    created_at         TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX outdated_translations_by_paper ON outdated_translations (doc_id, id);
