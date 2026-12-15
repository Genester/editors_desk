use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ai, draft_models::GeneratedDraft, draft_store, error::AppError, state::AppState};

#[derive(Deserialize)]
pub struct GenerateRequest {
    #[serde(default)]
    pub outline: Option<Value>,
}

#[derive(Deserialize)]
pub struct RewriteRequest {
    pub block_id: String,
    pub text: String,
    pub mode: String,
    #[serde(default)]
    pub instruction: Option<String>,
}

pub async fn organize(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    Ok(Json(ai::organize(&state, &document_id).await?))
}

pub async fn generate(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Json(body): Json<GenerateRequest>,
) -> Result<Json<GeneratedDraft>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    Ok(Json(
        ai::generate(&state, &document_id, body.outline).await?,
    ))
}

pub async fn rewrite(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Json(body): Json<RewriteRequest>,
) -> Result<Json<Value>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;
    let rewritten = ai::rewrite(
        &state,
        &document_id,
        &body.block_id,
        &body.text,
        &body.mode,
        body.instruction.as_deref(),
    )
    .await?;

    Ok(Json(json!({ "rewritten": rewritten })))
}
