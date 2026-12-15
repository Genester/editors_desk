-- Phase 2: AI provider profiles and cloud-processing consent.

CREATE TABLE provider_profiles (
    id         TEXT PRIMARY KEY,
    tenant_id  TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    capability TEXT NOT NULL,
    base_url   TEXT NOT NULL,
    model      TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (tenant_id, capability)
);

CREATE TABLE consents (
    id                  TEXT PRIMARY KEY,
    provider_profile_id TEXT NOT NULL REFERENCES provider_profiles (id) ON DELETE CASCADE,
    scope               TEXT NOT NULL,
    granted_at          TEXT NOT NULL,
    revoked_at          TEXT
);

CREATE INDEX idx_consents_profile ON consents (provider_profile_id, scope);
