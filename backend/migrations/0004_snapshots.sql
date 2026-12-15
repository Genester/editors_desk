-- Phase 4: draft snapshots for AI actions and manual restores.

CREATE TABLE draft_snapshots (
    id          TEXT PRIMARY KEY,
    document_id TEXT NOT NULL REFERENCES documents (id) ON DELETE CASCADE,
    reason      TEXT NOT NULL,
    blocks      TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE INDEX idx_draft_snapshots_document ON draft_snapshots (document_id, created_at DESC);
