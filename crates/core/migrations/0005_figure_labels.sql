-- no-transaction
-- Text drawn inside figures becomes translatable units (Document schema version 3,
-- architecture.md, section 4): `blocks.block_type` gains 'figure_label', for the rows
-- `<figure_id>.l<n>` that follow their figure. The table is rebuilt as in 0002, with
-- foreign keys off so that dropping the old table does not cascade into
-- `translations` and `revisions`.

PRAGMA foreign_keys = OFF;

BEGIN;

CREATE TABLE blocks_new (
    doc_id      TEXT NOT NULL REFERENCES papers (doc_id) ON DELETE CASCADE,
    block_id    TEXT NOT NULL,
    section_id  TEXT NOT NULL,
    position    INTEGER NOT NULL,
    block_type  TEXT NOT NULL
                CHECK (block_type IN
                    ('heading', 'paragraph', 'equation', 'figure', 'figure_label', 'table', 'code')),
    -- Text sent for translation (heading, paragraph text, caption or figure label);
    -- NULL for equation/code.
    source_text TEXT,
    PRIMARY KEY (doc_id, block_id)
);
INSERT INTO blocks_new (doc_id, block_id, section_id, position, block_type, source_text)
    SELECT doc_id, block_id, section_id, position, block_type, source_text FROM blocks;
DROP TABLE blocks;
ALTER TABLE blocks_new RENAME TO blocks;
CREATE INDEX blocks_by_position ON blocks (doc_id, position);

COMMIT;

PRAGMA foreign_keys = ON;
