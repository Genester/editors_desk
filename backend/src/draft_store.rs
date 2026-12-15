use std::collections::HashSet;

use serde_json::Value;
use sqlx::FromRow;

use crate::{
    draft_models::{BlockSourceRef, Draft, DraftBlock, DraftBlockInput, SnapshotSummary},
    error::AppError,
    state::AppState,
};

#[derive(FromRow)]
struct BlockRow {
    id: String,
    position: i64,
    block_type: String,
    content: String,
    origin: String,
}

#[derive(FromRow)]
struct SourceRefRow {
    seq_no: i64,
    source_id: Option<String>,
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

pub async fn replace_draft(
    state: &AppState,
    document_id: &str,
    blocks: &[DraftBlockInput],
) -> Result<Draft, AppError> {
    validate_blocks(blocks)?;

    let now = chrono::Utc::now().to_rfc3339();
    let mut tx = state.pool.begin().await?;

    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM draft_versions WHERE document_id = ?1")
            .bind(document_id)
            .fetch_optional(&mut *tx)
            .await?;

    let version_id = match existing {
        Some(id) => {
            sqlx::query("UPDATE draft_versions SET updated_at = ?1 WHERE id = ?2")
                .bind(&now)
                .bind(&id)
                .execute(&mut *tx)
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
            .bind(&now)
            .execute(&mut *tx)
            .await?;
            id
        }
    };

    sqlx::query(
        "DELETE FROM block_sources
         WHERE block_id IN (SELECT id FROM blocks WHERE version_id = ?1)",
    )
    .bind(&version_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM blocks WHERE version_id = ?1")
        .bind(&version_id)
        .execute(&mut *tx)
        .await?;

    for (position, block) in blocks.iter().enumerate() {
        let content = serde_json::to_string(&block.content)
            .map_err(|error| AppError::BadRequest(format!("invalid block content: {error}")))?;

        sqlx::query(
            "INSERT INTO blocks
                (id, version_id, position, block_type, content, origin, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        )
        .bind(&block.id)
        .bind(&version_id)
        .bind(position as i64)
        .bind(&block.block_type)
        .bind(content)
        .bind(&block.origin)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        let mut seen = HashSet::new();
        for seq_no in &block.sources {
            if !seen.insert(*seq_no) {
                continue;
            }
            if *seq_no < 1 {
                return Err(AppError::BadRequest(
                    "source numbers must be positive".to_string(),
                ));
            }

            let source_id: Option<String> =
                sqlx::query_scalar("SELECT id FROM sources WHERE document_id = ?1 AND seq_no = ?2")
                    .bind(document_id)
                    .bind(seq_no)
                    .fetch_optional(&mut *tx)
                    .await?;

            sqlx::query(
                "INSERT INTO block_sources (id, block_id, source_id, seq_no)
                 VALUES (?1, ?2, ?3, ?4)",
            )
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(&block.id)
            .bind(source_id)
            .bind(seq_no)
            .execute(&mut *tx)
            .await?;
        }
    }

    sqlx::query("UPDATE documents SET updated_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(document_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    fetch_draft(state, document_id).await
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
        "SELECT id, position, block_type, content, origin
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
            "SELECT seq_no, source_id FROM block_sources WHERE block_id = ?1 ORDER BY seq_no",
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
            sources: refs
                .into_iter()
                .map(|source| BlockSourceRef {
                    seq_no: source.seq_no,
                    resolved: source.source_id.is_some(),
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
