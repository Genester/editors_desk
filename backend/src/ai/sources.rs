//! Collects the source text that is sent to the model.

use sqlx::FromRow;

use crate::{error::AppError, state::AppState};

const MAX_SOURCE_CHARS: usize = 8_000;
const MAX_TOTAL_CHARS: usize = 40_000;

#[derive(FromRow)]
struct SourceText {
    seq_no: i64,
    original_name: String,
    text: String,
}

pub(super) struct SourceContext {
    pub(super) text: String,
    pub(super) seqs: Vec<i64>,
    pub(super) warnings: Vec<String>,
}

pub(super) async fn collect_sources(
    state: &AppState,
    document_id: &str,
) -> Result<SourceContext, AppError> {
    let rows = sqlx::query_as::<_, SourceText>(
        "SELECT s.seq_no, s.original_name, e.text
         FROM sources s
         JOIN extractions e ON e.source_id = s.id
         WHERE s.document_id = ?1 AND s.include_in_ai = 1 AND s.status = 'ready'
         ORDER BY s.seq_no",
    )
    .bind(document_id)
    .fetch_all(&state.pool)
    .await?;

    if rows.is_empty() {
        return Err(AppError::BadRequest(
            "No ready sources are included for AI. Upload or enable a source first.".to_string(),
        ));
    }

    let mut warnings = Vec::new();
    let mut text = String::new();
    let mut seqs = Vec::new();

    for row in rows {
        let (source_text, truncated) = truncate_chars(&row.text, MAX_SOURCE_CHARS);
        if truncated {
            warnings.push(format!(
                "Source [{}] was truncated for the AI prompt.",
                row.seq_no
            ));
        }

        let entry = format!(
            "[{}] {}\n{}\n\n---\n\n",
            row.seq_no, row.original_name, source_text
        );
        if text.chars().count() + entry.chars().count() > MAX_TOTAL_CHARS {
            warnings.push("The source set was truncated to fit the model context.".to_string());
            break;
        }

        text.push_str(&entry);
        seqs.push(row.seq_no);
    }

    if seqs.is_empty() {
        return Err(AppError::BadRequest(
            "The included sources are too large for the model context.".to_string(),
        ));
    }

    Ok(SourceContext {
        text,
        seqs,
        warnings,
    })
}

fn truncate_chars(value: &str, max_chars: usize) -> (String, bool) {
    if value.chars().count() <= max_chars {
        (value.to_string(), false)
    } else {
        (value.chars().take(max_chars).collect(), true)
    }
}
