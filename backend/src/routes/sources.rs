use axum::{
    Json,
    extract::{Multipart, Path, State, multipart::MultipartError},
    http::{HeaderValue, StatusCode, header},
    response::IntoResponse,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{
    db::{self, LOCAL_TENANT_ID},
    error::AppError,
    extract::SourceKind,
    models::{Extraction, Source},
    state::AppState,
    storage::Storage,
};

#[derive(Deserialize)]
pub struct UpdateSource {
    #[serde(default)]
    pub include_in_ai: Option<bool>,
}

pub async fn list(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<Vec<Source>>, AppError> {
    ensure_document(&state, &document_id).await?;

    let sources = sqlx::query_as::<_, Source>(
        "SELECT id, document_id, seq_no, kind, original_name, storage_path, mime, size_bytes,
                sha256, status, error, include_in_ai, duration_ms, page_count, created_at, updated_at
         FROM sources WHERE document_id = ?1 ORDER BY seq_no",
    )
    .bind(&document_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(sources))
}

pub async fn upload(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<Vec<Source>>), AppError> {
    ensure_document(&state, &document_id).await?;

    let mut uploaded = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| upload_error(&state, "invalid upload", &error))?
    {
        if field.name() != Some("file") {
            continue;
        }

        let filename = field.file_name().unwrap_or("upload").to_string();
        let bytes = field
            .bytes()
            .await
            .map_err(|error| upload_error(&state, "failed to read upload", &error))?;

        if bytes.is_empty() {
            return Err(AppError::BadRequest("file is empty".to_string()));
        }

        if bytes.len() as u64 > state.config.max_file_bytes {
            return Err(file_too_large(&state));
        }

        let kind = detect_kind(&filename, &bytes)?;

        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sources WHERE document_id = ?1")
            .bind(&document_id)
            .fetch_one(&state.pool)
            .await?;

        if count >= state.config.max_sources_per_document {
            return Err(AppError::BadRequest(format!(
                "document has reached the limit of {} sources",
                state.config.max_sources_per_document
            )));
        }

        let source = store_source(&state, &document_id, kind, &filename, &bytes).await?;
        uploaded.push(source);
    }

    if uploaded.is_empty() {
        return Err(AppError::BadRequest(
            "no file uploaded; send the file in the 'file' form field".to_string(),
        ));
    }

    Ok((StatusCode::ACCEPTED, Json(uploaded)))
}

pub async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Source>, AppError> {
    Ok(Json(fetch_source(&state, &id).await?))
}

pub async fn file(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let source = fetch_source(&state, &id).await?;
    let bytes = state.storage.read(&source.storage_path).await?;

    // Sniffed types are not trusted for text: HTML inside a .txt must not run.
    let mime = match SourceKind::from_storage_str(&source.kind) {
        Some(kind @ (SourceKind::Text | SourceKind::Markdown)) => {
            format!("{}; charset=utf-8", kind.default_mime())
        }
        _ => source.mime,
    };
    let content_type: HeaderValue = mime
        .parse()
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let disposition = super::content_disposition("inline", &source.original_name);

    Ok((
        [
            (header::CONTENT_TYPE, content_type),
            (header::CONTENT_DISPOSITION, disposition),
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
        ],
        bytes,
    ))
}

pub async fn extraction(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Extraction>, AppError> {
    fetch_source(&state, &id).await?;

    let extraction = sqlx::query_as::<_, Extraction>(
        "SELECT source_id, method, text, language, model, created_at
         FROM extractions WHERE source_id = ?1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("extraction"))?;

    Ok(Json(extraction))
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateSource>,
) -> Result<Json<Source>, AppError> {
    fetch_source(&state, &id).await?;

    if let Some(include_in_ai) = body.include_in_ai {
        sqlx::query("UPDATE sources SET include_in_ai = ?1, updated_at = ?2 WHERE id = ?3")
            .bind(include_in_ai)
            .bind(chrono::Utc::now().to_rfc3339())
            .bind(&id)
            .execute(&state.pool)
            .await?;
    }

    Ok(Json(fetch_source(&state, &id).await?))
}

pub async fn delete_one(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let source = fetch_source(&state, &id).await?;

    sqlx::query("DELETE FROM sources WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    state
        .storage
        .remove_source_dir(LOCAL_TENANT_ID, &source.document_id, &id)
        .await;

    touch_document(&state, &source.document_id).await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn retry(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Source>, AppError> {
    let source = fetch_source(&state, &id).await?;

    if source.status != "failed" {
        return Err(AppError::BadRequest(
            "only failed sources can be retried".to_string(),
        ));
    }

    let now = chrono::Utc::now().to_rfc3339();
    let mut tx = db::begin_write(&state.pool).await?;

    sqlx::query(
        "UPDATE sources SET status = 'processing', error = NULL, updated_at = ?1 WHERE id = ?2",
    )
    .bind(&now)
    .bind(&id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO jobs (id, document_id, source_id, kind, status, created_at)
         VALUES (?1, ?2, ?3, 'extract', 'queued', ?4)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(&source.document_id)
    .bind(&id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE documents SET updated_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(&source.document_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(Json(fetch_source(&state, &id).await?))
}

fn file_too_large(state: &AppState) -> AppError {
    AppError::BadRequest(format!(
        "file is larger than the {} MB limit",
        state.config.max_file_bytes / (1024 * 1024)
    ))
}

/// Well past the limit, the server stops reading before the file size is known.
fn upload_error(state: &AppState, context: &str, error: &MultipartError) -> AppError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        file_too_large(state)
    } else {
        AppError::BadRequest(format!("{context}: {error}"))
    }
}

async fn store_source(
    state: &AppState,
    document_id: &str,
    kind: SourceKind,
    filename: &str,
    bytes: &[u8],
) -> Result<Source, AppError> {
    let source_id = uuid::Uuid::new_v4().to_string();
    let relative_path =
        Storage::relative_source_path(LOCAL_TENANT_ID, document_id, &source_id, kind.extension());

    state.storage.write_atomic(&relative_path, bytes).await?;

    let result = insert_source(
        state,
        document_id,
        &source_id,
        kind,
        filename,
        &relative_path,
        bytes,
    )
    .await;

    if result.is_err() {
        state
            .storage
            .remove_source_dir(LOCAL_TENANT_ID, document_id, &source_id)
            .await;
    }

    result
}

async fn insert_source(
    state: &AppState,
    document_id: &str,
    source_id: &str,
    kind: SourceKind,
    filename: &str,
    relative_path: &str,
    bytes: &[u8],
) -> Result<Source, AppError> {
    let sha256 = hex::encode(Sha256::digest(bytes));
    let mime = match kind {
        SourceKind::Text | SourceKind::Markdown => None,
        _ => infer::get(bytes).map(|value| value.mime_type()),
    }
    .unwrap_or_else(|| kind.default_mime());
    let original_name: String = filename.chars().take(255).collect();
    let now = chrono::Utc::now().to_rfc3339();

    let mut tx = db::begin_write(&state.pool).await?;

    let seq_no: i64 = sqlx::query_scalar(
        "UPDATE documents SET last_source_seq = last_source_seq + 1, updated_at = ?1
         WHERE id = ?2
         RETURNING last_source_seq",
    )
    .bind(&now)
    .bind(document_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO sources
            (id, document_id, seq_no, kind, original_name, storage_path, mime, size_bytes,
             sha256, status, error, include_in_ai, duration_ms, page_count, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'processing', NULL, 1, NULL, NULL, ?10, ?10)",
    )
    .bind(source_id)
    .bind(document_id)
    .bind(seq_no)
    .bind(kind.as_str())
    .bind(&original_name)
    .bind(relative_path)
    .bind(mime)
    .bind(bytes.len() as i64)
    .bind(&sha256)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO jobs (id, document_id, source_id, kind, status, created_at)
         VALUES (?1, ?2, ?3, 'extract', 'queued', ?4)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(document_id)
    .bind(source_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    fetch_source(state, source_id).await
}

fn detect_kind(filename: &str, bytes: &[u8]) -> Result<SourceKind, AppError> {
    let kind = SourceKind::from_filename(filename)
        .ok_or_else(|| AppError::Unsupported(format!("unsupported file type: {filename}")))?;

    match kind {
        SourceKind::Pdf if !bytes.starts_with(b"%PDF") => Err(AppError::BadRequest(
            "file does not look like a PDF".to_string(),
        )),
        SourceKind::Docx if !bytes.starts_with(b"PK") => Err(AppError::BadRequest(
            "file does not look like a DOCX".to_string(),
        )),
        SourceKind::Text | SourceKind::Markdown if bytes.contains(&0) => Err(AppError::BadRequest(
            "file looks binary; only plain text is supported".to_string(),
        )),
        SourceKind::Image => {
            let looks_like_image = infer::get(bytes)
                .map(|kind| kind.mime_type().starts_with("image/"))
                .unwrap_or(false);
            if looks_like_image {
                Ok(kind)
            } else {
                Err(AppError::BadRequest(
                    "file does not look like a supported image".to_string(),
                ))
            }
        }
        SourceKind::Audio => {
            let detected = infer::get(bytes).map(|kind| kind.mime_type().to_string());
            let looks_like_audio = detected
                .as_deref()
                .map(|mime| {
                    mime.starts_with("audio/") || mime == "application/ogg" || mime == "video/mp4"
                })
                .unwrap_or(false);

            if looks_like_audio {
                Ok(kind)
            } else {
                Err(AppError::BadRequest(
                    "file does not look like a supported audio file".to_string(),
                ))
            }
        }
        _ => Ok(kind),
    }
}

async fn fetch_source(state: &AppState, id: &str) -> Result<Source, AppError> {
    sqlx::query_as::<_, Source>(
        "SELECT id, document_id, seq_no, kind, original_name, storage_path, mime, size_bytes,
                sha256, status, error, include_in_ai, duration_ms, page_count, created_at, updated_at
         FROM sources WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(AppError::NotFound("source"))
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

async fn touch_document(state: &AppState, document_id: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE documents SET updated_at = ?1 WHERE id = ?2")
        .bind(chrono::Utc::now().to_rfc3339())
        .bind(document_id)
        .execute(&state.pool)
        .await?;
    Ok(())
}
