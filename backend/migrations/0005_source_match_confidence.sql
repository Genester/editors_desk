-- Automatic source tagging: confidence percentages and manual provenance locks.

ALTER TABLE block_sources ADD COLUMN confidence REAL;
ALTER TABLE blocks ADD COLUMN provenance_locked INTEGER NOT NULL DEFAULT 0;
