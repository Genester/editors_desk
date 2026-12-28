-- Source numbers are never reused, so citations of a deleted source cannot
-- attach themselves to the next upload. Start above every number still in use,
-- including citations in drafts and snapshots of sources already deleted.

ALTER TABLE documents ADD COLUMN last_source_seq INTEGER NOT NULL DEFAULT 0;

UPDATE documents SET last_source_seq = MAX(
    COALESCE((SELECT MAX(s.seq_no) FROM sources s WHERE s.document_id = documents.id), 0),
    COALESCE((
        SELECT MAX(bs.seq_no)
        FROM block_sources bs
        JOIN blocks b ON b.id = bs.block_id
        JOIN draft_versions v ON v.id = b.version_id
        WHERE v.document_id = documents.id
    ), 0),
    COALESCE((
        SELECT MAX(cited.value)
        FROM draft_snapshots d,
             json_each(CASE WHEN json_valid(d.blocks) THEN d.blocks ELSE '[]' END) block,
             json_each(block.value, '$.sources') cited
        WHERE d.document_id = documents.id
    ), 0)
);
