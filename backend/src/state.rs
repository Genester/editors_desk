use std::sync::Arc;

use sqlx::SqlitePool;

use crate::{config::Config, storage::Storage};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub storage: Storage,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: Config) -> Self {
        let storage = Storage::new(config.data_dir.clone());
        Self {
            pool,
            config: Arc::new(config),
            storage,
        }
    }
}
