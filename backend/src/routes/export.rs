use axum::{
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{docx_export, draft_store, error::AppError, markdown, pdf_export, state::AppState};

#[derive(Deserialize)]
pub struct ExportQuery {
    #[serde(default)]
    pub append_sources: Option<bool>,
}

pub async fn markdown_export(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let (title, sources) = document_and_sources(&state, &document_id).await?;
    let draft = draft_store::fetch_draft(&state, &document_id).await?;
    let blocks: Vec<serde_json::Value> = draft
        .blocks
        .into_iter()
        .map(|block| block.content)
        .collect();

    let mut body = markdown::to_markdown(&blocks);
    if query.append_sources == Some(true) && !sources.is_empty() {
        body.push_str("\n## Sources\n\n");
        for (seq_no, name) in &sources {
            body.push_str(&format!("- [{seq_no}] {name}\n"));
        }
    }

    binary_response(
        &format!("{}.md", sanitize(&title)),
        "text/markdown; charset=utf-8",
        body.into_bytes(),
    )
}

pub async fn docx_export(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let (title, sources) = document_and_sources(&state, &document_id).await?;
    let blocks = draft_blocks(&state, &document_id).await?;

    let body = docx_export::to_docx(
        &blocks,
        &if query.append_sources == Some(true) {
            sources
        } else {
            Vec::new()
        },
    )?;

    binary_response(
        &format!("{}.docx", sanitize(&title)),
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        body,
    )
}

pub async fn pdf_export(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let (title, sources) = document_and_sources(&state, &document_id).await?;
    let blocks = draft_blocks(&state, &document_id).await?;

    let body = pdf_export::to_pdf(
        &title,
        &blocks,
        &if query.append_sources == Some(true) {
            sources
        } else {
            Vec::new()
        },
    )?;

    binary_response(
        &format!("{}.pdf", sanitize(&title)),
        "application/pdf",
        body,
    )
}

async fn document_and_sources(
    state: &AppState,
    document_id: &str,
) -> Result<(String, Vec<(i64, String)>), AppError> {
    let title: Option<String> =
        sqlx::query_scalar("SELECT title FROM documents WHERE id = ?1 AND deleted_at IS NULL")
            .bind(document_id)
            .fetch_optional(&state.pool)
            .await?;
    let title = title.ok_or(AppError::NotFound("document"))?;

    let sources = sqlx::query_as::<_, (i64, String)>(
        "SELECT seq_no, original_name FROM sources WHERE document_id = ?1 ORDER BY seq_no",
    )
    .bind(document_id)
    .fetch_all(&state.pool)
    .await?;

    Ok((title, sources))
}

async fn draft_blocks(
    state: &AppState,
    document_id: &str,
) -> Result<Vec<serde_json::Value>, AppError> {
    let draft = draft_store::fetch_draft(state, document_id).await?;
    Ok(draft
        .blocks
        .into_iter()
        .map(|block| block.content)
        .collect())
}

fn sanitize(title: &str) -> String {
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

fn binary_response(
    filename: &str,
    content_type: &'static str,
    body: Vec<u8>,
) -> Result<Response, AppError> {
    let disposition: HeaderValue = format!("attachment; filename=\"{filename}\"")
        .parse()
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        body,
    )
        .into_response())
}
