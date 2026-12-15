use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub struct BlockSourceRef {
    pub seq_no: i64,
    pub resolved: bool,
}

#[derive(Debug, Serialize)]
pub struct DraftBlock {
    pub id: String,
    pub position: i64,
    pub block_type: String,
    pub content: Value,
    pub origin: String,
    pub sources: Vec<BlockSourceRef>,
}

#[derive(Debug, Serialize)]
pub struct Draft {
    pub version_id: Option<String>,
    pub updated_at: Option<String>,
    pub blocks: Vec<DraftBlock>,
}
