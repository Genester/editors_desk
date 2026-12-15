use serde::Serialize;
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub source_count: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct Source {
    pub id: String,
    pub document_id: String,
    pub seq_no: i64,
    pub kind: String,
    pub original_name: String,
    #[serde(skip_serializing)]
    pub storage_path: String,
    pub mime: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub status: String,
    pub error: Option<String>,
    pub include_in_ai: bool,
    pub duration_ms: Option<i64>,
    pub page_count: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct DocumentDetail {
    pub document: Document,
    pub sources: Vec<Source>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Extraction {
    pub source_id: String,
    pub method: String,
    pub text: String,
    pub language: Option<String>,
    pub model: Option<String>,
    pub created_at: String,
}
