use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::{
    db::{LOCAL_TENANT_ID, LOCAL_USER_ID},
    error::AppError,
    models::{Document, DocumentDetail, Source},
    state::AppState,
};

#[derive(Deserialize)]
pub struct CreateDocument {
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateDocument {
    #[serde(default)]
    pub title: Option<String>,
}

pub async fn list(State(state): State<AppState>) -> Result<Json<Vec<Document>>, AppError> {
    let documents = sqlx::query_as::<_, Document>(
        "SELECT d.id, d.title, d.created_at, d.updated_at,
                (SELECT COUNT(*) FROM sources s WHERE s.document_id = d.id) AS source_count
         FROM documents d
         WHERE d.tenant_id = ?1 AND d.deleted_at IS NULL
         ORDER BY d.updated_at DESC",
    )
    .bind(LOCAL_TENANT_ID)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(documents))
}

pub async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateDocument>,
) -> Result<(StatusCode, Json<Document>), AppError> {
    let title = create_title(body.title)?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO documents (id, tenant_id, owner_id, title, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
    )
    .bind(&id)
    .bind(LOCAL_TENANT_ID)
    .bind(LOCAL_USER_ID)
    .bind(&title)
    .bind(&now)
    .execute(&state.pool)
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(Document {
            id,
            title,
            created_at: now.clone(),
            updated_at: now,
            source_count: 0,
        }),
    ))
}

pub async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<DocumentDetail>, AppError> {
    let document = fetch_document(&state, &id).await?;
    let sources = sqlx::query_as::<_, Source>(
        "SELECT id, document_id, seq_no, kind, original_name, storage_path, mime, size_bytes,
                sha256, status, error, include_in_ai, duration_ms, page_count, created_at, updated_at
         FROM sources WHERE document_id = ?1 ORDER BY seq_no",
    )
    .bind(&id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(DocumentDetail { document, sources }))
}

pub async fn rename(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateDocument>,
) -> Result<Json<Document>, AppError> {
    let title = body
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::BadRequest("title cannot be empty".to_string()))?;

    if title.chars().count() > 200 {
        return Err(AppError::BadRequest(
            "title must be 200 characters or fewer".to_string(),
        ));
    }

    let now = chrono::Utc::now().to_rfc3339();
    let result = sqlx::query(
        "UPDATE documents SET title = ?1, updated_at = ?2
         WHERE id = ?3 AND deleted_at IS NULL",
    )
    .bind(title)
    .bind(&now)
    .bind(&id)
    .execute(&state.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("document"));
    }

    Ok(Json(fetch_document(&state, &id).await?))
}

pub async fn delete_one(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    fetch_document(&state, &id).await?;

    sqlx::query("DELETE FROM documents WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    state
        .storage
        .remove_document_dir(LOCAL_TENANT_ID, &id)
        .await;

    Ok(StatusCode::NO_CONTENT)
}

async fn fetch_document(state: &AppState, id: &str) -> Result<Document, AppError> {
    sqlx::query_as::<_, Document>(
        "SELECT d.id, d.title, d.created_at, d.updated_at,
                (SELECT COUNT(*) FROM sources s WHERE s.document_id = d.id) AS source_count
         FROM documents d
         WHERE d.id = ?1 AND d.deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("document"))
}

fn create_title(title: Option<String>) -> Result<String, AppError> {
    let title = title.unwrap_or_default().trim().to_string();
    if title.is_empty() {
        return Ok("Untitled document".to_string());
    }
    if title.chars().count() > 200 {
        return Err(AppError::BadRequest(
            "title must be 200 characters or fewer".to_string(),
        ));
    }
    Ok(title)
}
