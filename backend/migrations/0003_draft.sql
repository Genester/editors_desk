-- Phase 3: draft blocks with source provenance.

CREATE TABLE draft_versions (
    id          TEXT PRIMARY KEY,
    document_id TEXT NOT NULL UNIQUE REFERENCES documents (id) ON DELETE CASCADE,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE blocks (
    id         TEXT PRIMARY KEY,
    version_id TEXT NOT NULL REFERENCES draft_versions (id) ON DELETE CASCADE,
    position   INTEGER NOT NULL,
    block_type TEXT NOT NULL,
    content    TEXT NOT NULL,
    origin     TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (version_id, position)
);

CREATE INDEX idx_blocks_version ON blocks (version_id, position);

CREATE TABLE block_sources (
    id        TEXT PRIMARY KEY,
    block_id  TEXT NOT NULL REFERENCES blocks (id) ON DELETE CASCADE,
    source_id TEXT REFERENCES sources (id) ON DELETE SET NULL,
    seq_no    INTEGER NOT NULL,
    UNIQUE (block_id, seq_no)
);

CREATE INDEX idx_block_sources_block ON block_sources (block_id);
