use std::collections::{BTreeMap, HashSet};

use serde_json::Value;
use sqlx::{FromRow, Sqlite, Transaction};

use crate::{
    db,
    draft_models::{BlockSourceRef, Draft, DraftBlock, DraftBlockInput, SnapshotSummary},
    error::AppError,
    provenance::{self, SourceIndex},
    state::AppState,
};

#[derive(FromRow)]
struct BlockRow {
    id: String,
    position: i64,
    block_type: String,
    content: String,
    origin: String,
    provenance_locked: i64,
}

#[derive(FromRow)]
struct SourceRefRow {
    seq_no: i64,
    source_id: Option<String>,
    confidence: Option<f64>,
}

#[derive(FromRow)]
struct SourceExtractionRow {
    seq_no: i64,
    text: String,
}

#[derive(FromRow)]
struct SnapshotRow {
    id: String,
    reason: String,
    created_at: String,
    blocks: String,
}

pub fn validate_blocks(blocks: &[DraftBlockInput]) -> Result<(), AppError> {
    if blocks.len() > 2000 {
        return Err(AppError::BadRequest(
            "draft has more than 2000 blocks".to_string(),
        ));
    }

    let mut ids = HashSet::new();
    for block in blocks {
        if block.id.trim().is_empty() || block.id.len() > 64 {
            return Err(AppError::BadRequest("invalid block id".to_string()));
        }
        if !ids.insert(block.id.as_str()) {
            return Err(AppError::BadRequest("duplicate block id".to_string()));
        }
        if !matches!(
            block.block_type.as_str(),
            "paragraph"
                | "heading"
                | "bulletList"
                | "orderedList"
                | "blockquote"
                | "codeBlock"
                | "horizontalRule"
        ) {
            return Err(AppError::BadRequest(format!(
                "unsupported block type '{}'",
                block.block_type
            )));
        }
        if !matches!(block.origin.as_str(), "new" | "source" | "ai") {
            return Err(AppError::BadRequest("invalid block origin".to_string()));
        }
        if !block.content.is_object() {
            return Err(AppError::BadRequest(
                "block content must be an object".to_string(),
            ));
        }
        if block.sources.len() > 50 {
            return Err(AppError::BadRequest(
                "a block cannot cite more than 50 sources".to_string(),
            ));
        }
    }

    Ok(())
}

async fn load_source_indexes(
    state: &AppState,
    document_id: &str,
) -> Result<Vec<SourceIndex>, AppError> {
    let rows = sqlx::query_as::<_, SourceExtractionRow>(
        "SELECT s.seq_no, e.text
         FROM sources s
         JOIN extractions e ON e.source_id = s.id
         WHERE s.document_id = ?1 AND s.status = 'ready'
         ORDER BY s.seq_no",
    )
    .bind(document_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| provenance::index_source(row.seq_no, &row.text))
        .collect())
}

pub async fn replace_draft(
    state: &AppState,
    document_id: &str,
    blocks: &[DraftBlockInput],
) -> Result<Draft, AppError> {
    validate_blocks(blocks)?;

    let source_indexes = load_source_indexes(state, document_id).await?;
    let mut blocks = blocks.to_vec();
    refresh_attribution_footers(&mut blocks, &source_indexes);
    let now = chrono::Utc::now().to_rfc3339();
    let mut tx = db::begin_write(&state.pool).await?;

    let version_id = clear_draft_version(&mut tx, document_id, &now).await?;
    for (position, block) in blocks.iter().enumerate() {
        insert_block(&mut tx, &version_id, position, block, &now).await?;
        let refs = block_source_refs(block, &source_indexes)?;
        insert_source_refs(&mut tx, document_id, &block.id, refs).await?;
    }

    sqlx::query("UPDATE documents SET updated_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(document_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    fetch_draft(state, document_id).await
}

/// Empty the document's draft, creating it first if needed, and return its id.
async fn clear_draft_version(
    tx: &mut Transaction<'_, Sqlite>,
    document_id: &str,
    now: &str,
) -> Result<String, AppError> {
    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM draft_versions WHERE document_id = ?1")
            .bind(document_id)
            .fetch_optional(&mut **tx)
            .await?;

    let version_id = match existing {
        Some(id) => {
            sqlx::query("UPDATE draft_versions SET updated_at = ?1 WHERE id = ?2")
                .bind(now)
                .bind(&id)
                .execute(&mut **tx)
                .await?;
            id
        }
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO draft_versions (id, document_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
            )
            .bind(&id)
            .bind(document_id)
            .bind(now)
            .execute(&mut **tx)
            .await?;
            id
        }
    };

    sqlx::query(
        "DELETE FROM block_sources
         WHERE block_id IN (SELECT id FROM blocks WHERE version_id = ?1)",
    )
    .bind(&version_id)
    .execute(&mut **tx)
    .await?;

    sqlx::query("DELETE FROM blocks WHERE version_id = ?1")
        .bind(&version_id)
        .execute(&mut **tx)
        .await?;

    Ok(version_id)
}

async fn insert_block(
    tx: &mut Transaction<'_, Sqlite>,
    version_id: &str,
    position: usize,
    block: &DraftBlockInput,
    now: &str,
) -> Result<(), AppError> {
    let content = serde_json::to_string(&block.content)
        .map_err(|error| AppError::BadRequest(format!("invalid block content: {error}")))?;

    sqlx::query(
        "INSERT INTO blocks
            (id, version_id, position, block_type, content, origin, provenance_locked, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
    )
    .bind(&block.id)
    .bind(version_id)
    .bind(position as i64)
    .bind(&block.block_type)
    .bind(content)
    .bind(&block.origin)
    .bind(if block.provenance_locked { 1_i64 } else { 0_i64 })
    .bind(now)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

/// The sources given for a block, plus likely matches unless they are locked.
fn block_source_refs(
    block: &DraftBlockInput,
    source_indexes: &[SourceIndex],
) -> Result<BTreeMap<i64, Option<f64>>, AppError> {
    let block_text = provenance::block_text(&block.content);
    let scores = provenance::score_block(&block_text, source_indexes);
    let confidence_by_seq: BTreeMap<i64, f64> = scores
        .iter()
        .map(|source| (source.seq_no, source.confidence))
        .collect();

    let mut final_refs: BTreeMap<i64, Option<f64>> = BTreeMap::new();
    for seq_no in &block.sources {
        if *seq_no < 1 {
            return Err(AppError::BadRequest(
                "source numbers must be positive".to_string(),
            ));
        }
        final_refs
            .entry(*seq_no)
            .or_insert_with(|| confidence_by_seq.get(seq_no).copied());
    }

    if !block.provenance_locked {
        for source in provenance::auto_matches(&block_text, source_indexes) {
            final_refs
                .entry(source.seq_no)
                .or_insert(Some(source.confidence));
        }
    }

    Ok(final_refs)
}

async fn insert_source_refs(
    tx: &mut Transaction<'_, Sqlite>,
    document_id: &str,
    block_id: &str,
    refs: BTreeMap<i64, Option<f64>>,
) -> Result<(), AppError> {
    for (seq_no, confidence) in refs {
        let source_id: Option<String> =
            sqlx::query_scalar("SELECT id FROM sources WHERE document_id = ?1 AND seq_no = ?2")
                .bind(document_id)
                .bind(seq_no)
                .fetch_optional(&mut **tx)
                .await?;

        sqlx::query(
            "INSERT INTO block_sources (id, block_id, source_id, seq_no, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(block_id)
        .bind(source_id)
        .bind(seq_no)
        .bind(confidence)
        .execute(&mut **tx)
        .await?;
    }

    Ok(())
}

fn refresh_attribution_footers(blocks: &mut [DraftBlockInput], source_indexes: &[SourceIndex]) {
    let footer_indices: Vec<usize> = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| provenance::is_attribution_footer(&block.content))
        .map(|(index, _)| index)
        .collect();
    if footer_indices.is_empty() {
        return;
    }

    let texts: Vec<(String, String)> = blocks
        .iter()
        .filter(|block| !provenance::is_attribution_footer(&block.content))
        .map(|block| (block.origin.clone(), provenance::block_text(&block.content)))
        .collect();
    let pairs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(origin, text)| (origin.as_str(), text.as_str()))
        .collect();
    let footer =
        provenance::attribution_footer(provenance::human_word_percent(&pairs, source_indexes));

    for index in footer_indices {
        if let Some(object) = blocks[index].content.as_object_mut() {
            object.insert(
                "content".to_string(),
                serde_json::json!([{ "type": "text", "text": footer.clone() }]),
            );
        }
    }
}

pub async fn fetch_draft(state: &AppState, document_id: &str) -> Result<Draft, AppError> {
    let version: Option<(String, String)> =
        sqlx::query_as("SELECT id, updated_at FROM draft_versions WHERE document_id = ?1")
            .bind(document_id)
            .fetch_optional(&state.pool)
            .await?;

    let Some((version_id, updated_at)) = version else {
        return Ok(Draft {
            version_id: None,
            updated_at: None,
            blocks: Vec::new(),
        });
    };

    let rows = sqlx::query_as::<_, BlockRow>(
        "SELECT id, position, block_type, content, origin, provenance_locked
         FROM blocks WHERE version_id = ?1 ORDER BY position",
    )
    .bind(&version_id)
    .fetch_all(&state.pool)
    .await?;

    let mut blocks = Vec::with_capacity(rows.len());
    for row in rows {
        let content: Value = serde_json::from_str(&row.content)
            .map_err(|error| AppError::Internal(format!("corrupt block content: {error}")))?;

        let refs = sqlx::query_as::<_, SourceRefRow>(
            "SELECT seq_no, source_id, confidence
             FROM block_sources WHERE block_id = ?1 ORDER BY seq_no",
        )
        .bind(&row.id)
        .fetch_all(&state.pool)
        .await?;

        blocks.push(DraftBlock {
            id: row.id,
            position: row.position,
            block_type: row.block_type,
            content,
            origin: row.origin,
            provenance_locked: row.provenance_locked != 0,
            sources: refs
                .into_iter()
                .map(|source| BlockSourceRef {
                    seq_no: source.seq_no,
                    resolved: source.source_id.is_some(),
                    confidence: source.confidence,
                    source_id: source.source_id,
                })
                .collect(),
        });
    }

    Ok(Draft {
        version_id: Some(version_id),
        updated_at: Some(updated_at),
        blocks,
    })
}

pub async fn create_snapshot(
    state: &AppState,
    document_id: &str,
    reason: &str,
) -> Result<Option<SnapshotSummary>, AppError> {
    let draft = fetch_draft(state, document_id).await?;
    if draft.blocks.is_empty() {
        return Ok(None);
    }

    let inputs: Vec<DraftBlockInput> = draft
        .blocks
        .into_iter()
        .map(|block| DraftBlockInput {
            id: block.id,
            block_type: block.block_type,
            content: block.content,
            origin: block.origin,
            provenance_locked: block.provenance_locked,
            sources: block
                .sources
                .into_iter()
                .map(|source| source.seq_no)
                .collect(),
        })
        .collect();

    let blocks = serde_json::to_string(&inputs)
        .map_err(|error| AppError::Internal(format!("failed to serialize snapshot: {error}")))?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO draft_snapshots (id, document_id, reason, blocks, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(&id)
    .bind(document_id)
    .bind(reason)
    .bind(blocks)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    Ok(Some(SnapshotSummary {
        id,
        reason: reason.to_string(),
        created_at: now,
        block_count: inputs.len() as i64,
    }))
}

pub async fn list_snapshots(
    state: &AppState,
    document_id: &str,
) -> Result<Vec<SnapshotSummary>, AppError> {
    let rows = sqlx::query_as::<_, SnapshotRow>(
        "SELECT id, reason, created_at, blocks FROM draft_snapshots
         WHERE document_id = ?1 ORDER BY created_at DESC",
    )
    .bind(document_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let block_count = serde_json::from_str::<Vec<DraftBlockInput>>(&row.blocks)
                .map(|blocks| blocks.len() as i64)
                .unwrap_or(0);
            SnapshotSummary {
                id: row.id,
                reason: row.reason,
                created_at: row.created_at,
                block_count,
            }
        })
        .collect())
}

pub async fn restore_snapshot(
    state: &AppState,
    document_id: &str,
    snapshot_id: &str,
) -> Result<Draft, AppError> {
    let blocks: Option<String> =
        sqlx::query_scalar("SELECT blocks FROM draft_snapshots WHERE id = ?1 AND document_id = ?2")
            .bind(snapshot_id)
            .bind(document_id)
            .fetch_optional(&state.pool)
            .await?;

    let blocks = blocks.ok_or(AppError::NotFound("snapshot"))?;
    let inputs: Vec<DraftBlockInput> = serde_json::from_str(&blocks)
        .map_err(|error| AppError::Internal(format!("corrupt snapshot: {error}")))?;

    create_snapshot(state, document_id, "before restore").await?;
    replace_draft(state, document_id, &inputs).await
}

pub async fn ensure_document(state: &AppState, id: &str) -> Result<(), AppError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM documents WHERE id = ?1 AND deleted_at IS NULL)",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;

    if exists {
        Ok(())
    } else {
        Err(AppError::NotFound("document"))
    }
}
