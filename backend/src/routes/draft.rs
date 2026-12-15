use std::collections::HashSet;

use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::FromRow;

use crate::{
    draft_models::{BlockSourceRef, Draft, DraftBlock},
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

#[derive(Deserialize)]
pub struct SaveDraft {
    #[serde(default)]
    pub blocks: Vec<DraftBlockInput>,
}

#[derive(Deserialize)]
pub struct DraftBlockInput {
    pub id: String,
    pub block_type: String,
    pub content: Value,
    pub origin: String,
    #[serde(default)]
    pub sources: Vec<i64>,
}

pub async fn get_draft(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<Draft>, AppError> {
    ensure_document(&state, &document_id).await?;
    Ok(Json(fetch_draft(&state, &document_id).await?))
}

pub async fn save_draft(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Json(body): Json<SaveDraft>,
) -> Result<Json<Draft>, AppError> {
    ensure_document(&state, &document_id).await?;
    validate(&body.blocks)?;

    let now = chrono::Utc::now().to_rfc3339();
    let mut tx = state.pool.begin().await?;

    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM draft_versions WHERE document_id = ?1")
            .bind(&document_id)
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
            .bind(&document_id)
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

    for (position, block) in body.blocks.iter().enumerate() {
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
                    .bind(&document_id)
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
        .bind(&document_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(Json(fetch_draft(&state, &document_id).await?))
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

fn validate(blocks: &[DraftBlockInput]) -> Result<(), AppError> {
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

async fn ensure_document(state: &AppState, id: &str) -> Result<(), AppError> {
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
