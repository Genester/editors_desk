use anyhow::{Context, Result};
use sqlx::FromRow;
use tokio::time::{Duration, sleep};

use crate::{
    audio, db,
    extract::{self, Extracted, SourceKind},
    providers,
    state::AppState,
};

#[derive(Debug, FromRow)]
struct Job {
    id: String,
    kind: String,
    source_id: Option<String>,
    document_id: Option<String>,
}

#[derive(Debug, FromRow)]
struct SourceRow {
    kind: String,
    storage_path: String,
    mime: String,
    original_name: String,
}

/// Jobs left `running` by a crash are safe to retry: extraction is idempotent.
pub async fn recover(pool: &sqlx::SqlitePool) -> Result<()> {
    sqlx::query("UPDATE jobs SET status = 'queued', started_at = NULL WHERE status = 'running'")
        .execute(pool)
        .await?;
    Ok(())
}

pub fn spawn_worker(state: AppState) {
    tokio::spawn(async move {
        loop {
            if let Err(error) = tick(&state).await {
                tracing::warn!(error = %error, "job worker tick failed");
            }
            sleep(Duration::from_millis(300)).await;
        }
    });
}

async fn tick(state: &AppState) -> Result<()> {
    let job: Option<Job> = sqlx::query_as(
        "UPDATE jobs
         SET status = 'running', started_at = ?1, attempts = attempts + 1
         WHERE id = (
             SELECT id FROM jobs WHERE status = 'queued' ORDER BY created_at LIMIT 1
         )
         RETURNING id, kind, source_id, document_id",
    )
    .bind(chrono::Utc::now().to_rfc3339())
    .fetch_optional(&state.pool)
    .await?;

    if let Some(job) = job {
        process(state, job).await?;
    }
    Ok(())
}

async fn process(state: &AppState, job: Job) -> Result<()> {
    let result = match job.kind.as_str() {
        "extract" => process_extract(state, &job).await,
        other => Err(anyhow::anyhow!("unknown job kind: {other}")),
    };

    if let Err(error) = result {
        let message = truncate(&format!("{error:#}"), 1000);
        tracing::warn!(job_id = %job.id, error = %message, "job failed");
        mark_failed(state, &job, &message).await?;
    }

    Ok(())
}

async fn process_extract(state: &AppState, job: &Job) -> Result<()> {
    let source_id = job
        .source_id
        .as_deref()
        .context("extract job has no source")?;

    let source: SourceRow = sqlx::query_as::<_, SourceRow>(
        "SELECT kind, storage_path, mime, original_name FROM sources WHERE id = ?1",
    )
    .bind(source_id)
    .fetch_one(&state.pool)
    .await?;

    let kind = SourceKind::from_storage_str(&source.kind)
        .with_context(|| format!("unknown source kind: {}", source.kind))?;

    let (extracted, warning) = run_extraction(state, kind, &source).await?;
    save_extraction(state, job, source_id, kind, &extracted, warning).await
}

/// Read the text of a source, with a warning if part of it is missing.
async fn run_extraction(
    state: &AppState,
    kind: SourceKind,
    source: &SourceRow,
) -> Result<(Extracted, Option<&'static str>)> {
    let path = state.storage.resolve(&source.storage_path);

    let mut warning = None;
    let extracted = match kind {
        SourceKind::Image => {
            let bytes = state.storage.read(&source.storage_path).await?;
            let config = providers::vision_config(state).await?;
            let reply = providers::ocr(&config, &bytes).await?;
            if reply.truncated {
                warning = Some(
                    "The image has more text than the model could return, so the end is missing. \
                     Split the image into smaller parts and upload those.",
                );
            }
            Extracted {
                text: reply.text,
                method: "ocr",
                model: Some(config.model),
                page_count: None,
                segments: Vec::new(),
            }
        }
        SourceKind::Audio => {
            if let Some(config) = providers::audio_remote_config(state).await? {
                let bytes = state.storage.read(&source.storage_path).await?;
                providers::transcribe_remote(&config, bytes, &source.original_name, &source.mime)
                    .await?
            } else {
                let worker_state = state.clone();
                let max_seconds = state.config.max_audio_seconds;
                tokio::task::spawn_blocking(move || {
                    audio::transcribe_local(&worker_state, &path, max_seconds)
                })
                .await
                .context("transcription task panicked")??
            }
        }
        _ => {
            let max_pdf_pages = state.config.max_pdf_pages;
            tokio::task::spawn_blocking(move || extract::extract(kind, &path, max_pdf_pages))
                .await
                .context("extraction task panicked")??
        }
    };

    Ok((extracted, warning))
}

async fn save_extraction(
    state: &AppState,
    job: &Job,
    source_id: &str,
    kind: SourceKind,
    extracted: &Extracted,
    warning: Option<&str>,
) -> Result<()> {
    let duration_ms = if kind == SourceKind::Audio {
        extracted.segments.last().and_then(|segment| segment.end_ms)
    } else {
        None
    };

    let now = chrono::Utc::now().to_rfc3339();
    let mut tx = db::begin_write(&state.pool).await?;

    sqlx::query(
        "INSERT INTO extractions (id, source_id, method, text, language, model, created_at)
         VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6)
         ON CONFLICT(source_id) DO UPDATE SET
             method = excluded.method,
             text = excluded.text,
             language = excluded.language,
             model = excluded.model,
             created_at = excluded.created_at",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(source_id)
    .bind(extracted.method)
    .bind(&extracted.text)
    .bind(&extracted.model)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM segments WHERE source_id = ?1")
        .bind(source_id)
        .execute(&mut *tx)
        .await?;

    for segment in &extracted.segments {
        sqlx::query(
            "INSERT INTO segments
                (id, source_id, seq, start_ms, end_ms, text, page_no, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(source_id)
        .bind(segment.seq)
        .bind(segment.start_ms)
        .bind(segment.end_ms)
        .bind(&segment.text)
        .bind(segment.page_no)
        .bind(segment.confidence)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE sources
         SET status = 'ready', error = ?1, duration_ms = COALESCE(?2, duration_ms),
             page_count = ?3, updated_at = ?4
         WHERE id = ?5",
    )
    // A ready source can still carry a warning.
    .bind(warning)
    .bind(duration_ms)
    .bind(extracted.page_count)
    .bind(&now)
    .bind(source_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE jobs SET status = 'done', error = NULL, finished_at = ?1 WHERE id = ?2")
        .bind(&now)
        .bind(&job.id)
        .execute(&mut *tx)
        .await?;

    if let Some(document_id) = &job.document_id {
        sqlx::query("UPDATE documents SET updated_at = ?1 WHERE id = ?2")
            .bind(&now)
            .bind(document_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(())
}

async fn mark_failed(state: &AppState, job: &Job, message: &str) -> Result<()> {
    let now = chrono::Utc::now().to_rfc3339();
    let mut tx = db::begin_write(&state.pool).await?;

    if let Some(source_id) = &job.source_id {
        sqlx::query(
            "UPDATE sources SET status = 'failed', error = ?1, updated_at = ?2 WHERE id = ?3",
        )
        .bind(message)
        .bind(&now)
        .bind(source_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query("UPDATE jobs SET status = 'failed', error = ?1, finished_at = ?2 WHERE id = ?3")
        .bind(message)
        .bind(&now)
        .bind(&job.id)
        .execute(&mut *tx)
        .await?;

    if let Some(document_id) = &job.document_id {
        sqlx::query("UPDATE documents SET updated_at = ?1 WHERE id = ?2")
            .bind(&now)
            .bind(document_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(())
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        let mut result: String = value.chars().take(max_chars).collect();
        result.push('…');
        result
    }
}
