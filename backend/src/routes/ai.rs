use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ai, draft_models::GeneratedDraft, draft_store, error::AppError, provenance, state::AppState,
};

#[derive(Deserialize)]
pub struct GenerateRequest {
    #[serde(default)]
    pub outline: Option<Value>,
}

#[derive(Deserialize)]
pub struct QuestionsRequest {
    #[serde(default)]
    pub text: Option<String>,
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

pub async fn questions(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Json(body): Json<QuestionsRequest>,
) -> Result<Json<Value>, AppError> {
    draft_store::ensure_document(&state, &document_id).await?;

    let text = match body.text {
        Some(text) => text,
        None => {
            let draft = draft_store::fetch_draft(&state, &document_id).await?;
            draft
                .blocks
                .iter()
                .map(|block| provenance::block_text(&block.content))
                .filter(|text| !text.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n\n")
        }
    };

    Ok(Json(ai::questions(&state, &text).await?))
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
