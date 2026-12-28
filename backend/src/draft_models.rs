use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DraftBlockInput {
    pub id: String,
    pub block_type: String,
    pub content: Value,
    pub origin: String,
    #[serde(default)]
    pub sources: Vec<i64>,
    #[serde(default)]
    pub provenance_locked: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SaveDraft {
    #[serde(default)]
    pub blocks: Vec<DraftBlockInput>,
}

#[derive(Debug, Serialize)]
pub struct BlockSourceRef {
    pub seq_no: i64,
    pub resolved: bool,
    pub confidence: Option<f64>,
    pub source_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DraftBlock {
    pub id: String,
    pub position: i64,
    pub block_type: String,
    pub content: Value,
    pub origin: String,
    pub provenance_locked: bool,
    pub sources: Vec<BlockSourceRef>,
}

#[derive(Debug, Serialize)]
pub struct Draft {
    pub version_id: Option<String>,
    pub updated_at: Option<String>,
    pub blocks: Vec<DraftBlock>,
}

#[derive(Debug, Serialize)]
pub struct SnapshotSummary {
    pub id: String,
    pub reason: String,
    pub created_at: String,
    pub block_count: i64,
}

#[derive(Debug, Serialize)]
pub struct GeneratedDraft {
    pub draft: Draft,
    pub snapshot_id: Option<String>,
    pub warnings: Vec<String>,
}

/// The text of a draft node, with a line break for each hard break.
pub(crate) fn plain_text(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "text" => node["text"].as_str().unwrap_or_default().to_string(),
        "hardBreak" => "\n".to_string(),
        _ => node["content"]
            .as_array()
            .map(|children| children.iter().map(plain_text).collect())
            .unwrap_or_default(),
    }
}
