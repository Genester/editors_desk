-- Initial schema for Editors Desk v1.
-- Tenancy columns are present from day one; v1 seeds a single local tenant/user.

PRAGMA foreign_keys = ON;

CREATE TABLE tenants (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE users (
    id           TEXT PRIMARY KEY,
    tenant_id    TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    display_name TEXT NOT NULL,
    created_at   TEXT NOT NULL
);

CREATE TABLE documents (
    id         TEXT PRIMARY KEY,
    tenant_id  TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    owner_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
);

CREATE INDEX idx_documents_tenant_updated ON documents (tenant_id, updated_at DESC);

CREATE TABLE sources (
    id            TEXT PRIMARY KEY,
    document_id   TEXT NOT NULL REFERENCES documents (id) ON DELETE CASCADE,
    seq_no        INTEGER NOT NULL,
    kind          TEXT NOT NULL,
    original_name TEXT NOT NULL,
    storage_path  TEXT NOT NULL,
    mime          TEXT NOT NULL,
    size_bytes    INTEGER NOT NULL,
    sha256        TEXT NOT NULL,
    status        TEXT NOT NULL,
    error         TEXT,
    include_in_ai INTEGER NOT NULL DEFAULT 1,
    duration_ms   INTEGER,
    page_count    INTEGER,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    UNIQUE (document_id, seq_no)
);

CREATE INDEX idx_sources_document ON sources (document_id, seq_no);

CREATE TABLE extractions (
    id         TEXT PRIMARY KEY,
    source_id  TEXT NOT NULL UNIQUE REFERENCES sources (id) ON DELETE CASCADE,
    method     TEXT NOT NULL,
    text       TEXT NOT NULL,
    language   TEXT,
    model      TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE segments (
    id         TEXT PRIMARY KEY,
    source_id  TEXT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    seq        INTEGER NOT NULL,
    start_ms   INTEGER,
    end_ms     INTEGER,
    text       TEXT NOT NULL,
    page_no    INTEGER,
    confidence REAL,
    UNIQUE (source_id, seq)
);

CREATE TABLE jobs (
    id          TEXT PRIMARY KEY,
    document_id TEXT REFERENCES documents (id) ON DELETE CASCADE,
    source_id   TEXT REFERENCES sources (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL,
    status      TEXT NOT NULL,
    attempts    INTEGER NOT NULL DEFAULT 0,
    error       TEXT,
    created_at  TEXT NOT NULL,
    started_at  TEXT,
    finished_at TEXT
);

CREATE INDEX idx_jobs_status ON jobs (status, created_at);
