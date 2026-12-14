-- no-transaction
-- Section headings become translatable units (architecture.md, section 9):
-- `blocks.block_type` gains 'heading', for the row `<section_id>.h` that holds
-- a section's heading. SQLite cannot change a CHECK constraint in place, so the
-- table is rebuilt following https://www.sqlite.org/lang_altertable.html#otheralter:
-- foreign keys are switched off first so that dropping the old table does not
-- cascade into `translations` and `revisions`. A PRAGMA cannot change
-- `foreign_keys` inside a transaction, hence `no-transaction` and the explicit
-- BEGIN/COMMIT.
--
-- Also: `parse_cache` keeps the parser's warnings next to the Document.

PRAGMA foreign_keys = OFF;

BEGIN;

CREATE TABLE blocks_new (
    doc_id      TEXT NOT NULL REFERENCES papers (doc_id) ON DELETE CASCADE,
    block_id    TEXT NOT NULL,
    section_id  TEXT NOT NULL,
    position    INTEGER NOT NULL,
    block_type  TEXT NOT NULL
                CHECK (block_type IN ('heading', 'paragraph', 'equation', 'figure', 'table', 'code')),
    -- Text sent for translation (heading, paragraph text or caption); NULL for equation/code.
    source_text TEXT,
    PRIMARY KEY (doc_id, block_id)
);
INSERT INTO blocks_new (doc_id, block_id, section_id, position, block_type, source_text)
    SELECT doc_id, block_id, section_id, position, block_type, source_text FROM blocks;
DROP TABLE blocks;
ALTER TABLE blocks_new RENAME TO blocks;
CREATE INDEX blocks_by_position ON blocks (doc_id, position);

ALTER TABLE parse_cache ADD COLUMN warnings_json TEXT NOT NULL DEFAULT '[]';

COMMIT;

PRAGMA foreign_keys = ON;
