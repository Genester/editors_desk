use axum::{
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::IntoResponse,
};

use crate::{draft_store, error::AppError, markdown, state::AppState};

pub async fn markdown_export(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let title: Option<String> =
        sqlx::query_scalar("SELECT title FROM documents WHERE id = ?1 AND deleted_at IS NULL")
            .bind(&document_id)
            .fetch_optional(&state.pool)
            .await?;

    let title = title.ok_or(AppError::NotFound("document"))?;

    let draft = draft_store::fetch_draft(&state, &document_id).await?;
    let blocks: Vec<serde_json::Value> = draft
        .blocks
        .into_iter()
        .map(|block| block.content)
        .collect();
    let body = markdown::to_markdown(&blocks);

    let filename = sanitize_filename(&title);
    let disposition: HeaderValue = format!("attachment; filename=\"{filename}.md\"")
        .parse()
        .unwrap_or_else(|_| HeaderValue::from_static("attachment; filename=\"document.md\""));

    Ok((
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/markdown; charset=utf-8"),
            ),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        body,
    ))
}

fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .take(80)
        .collect();

    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "document".to_string()
    } else {
        trimmed.to_string()
    }
}
