use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;

use crate::{
    draft_models::{Draft, SaveDraft, SnapshotSummary},
    draft_store,
    error::AppError,
    state::AppState,
};

#[derive(Deserialize)]
pub struct CreateSnapshot {
    #[serde(default)]
    pub reason: Option<String>,
}

pub async fn get_draft(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<Draft>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    Ok(Json(draft_store::fetch_draft(&state, &document_id).await?))
}

pub async fn save_draft(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Json(body): Json<SaveDraft>,
) -> Result<Json<Draft>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    let draft = draft_store::replace_draft(&state, &document_id, &body.blocks).await?;
    Ok(Json(draft))
}

pub async fn create_snapshot(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Json(body): Json<CreateSnapshot>,
) -> Result<Json<SnapshotSummary>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    let reason = body
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty())
        .unwrap_or("manual snapshot");

    let snapshot = draft_store::create_snapshot(&state, &document_id, reason)
        .await?
        .ok_or_else(|| AppError::BadRequest("draft is empty; nothing to snapshot".to_string()))?;

    Ok(Json(snapshot))
}

pub async fn list_snapshots(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<Vec<SnapshotSummary>>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    Ok(Json(
        draft_store::list_snapshots(&state, &document_id).await?,
    ))
}

pub async fn restore_snapshot(
    State(state): State<AppState>,
    Path((document_id, snapshot_id)): Path<(String, String)>,
) -> Result<Json<Draft>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    let draft = draft_store::restore_snapshot(&state, &document_id, &snapshot_id).await?;
    Ok(Json(draft))
}
