pub mod ai;
pub mod audio;
pub mod config;
pub mod db;
pub mod docx_export;
pub mod draft_models;
pub mod draft_store;
pub mod error;
pub mod extract;
pub mod jobs;
pub mod markdown;
pub mod models;
pub mod pdf_export;
pub mod provenance;
pub mod providers;
pub mod routes;
pub mod secrets;
pub mod state;
pub mod storage;

use axum::Router;

use crate::{config::Config, state::AppState};

/// Connect the database, run migrations, ensure storage, and recover jobs.
pub async fn init_state(config: Config) -> anyhow::Result<AppState> {
    let pool = db::connect(&config).await?;
    let state = AppState::new(pool, config);
    state.storage.ensure().await?;
    jobs::recover(&state.pool).await?;
    Ok(state)
}

pub fn router(state: AppState) -> Router {
    routes::router(state)
}
