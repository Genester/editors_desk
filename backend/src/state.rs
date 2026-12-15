use std::sync::Arc;

use sqlx::SqlitePool;

use crate::{config::Config, secrets::SecretStore, storage::Storage};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub storage: Storage,
    pub secrets: SecretStore,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: Config) -> Self {
        let storage = Storage::new(config.data_dir.clone());
        let secrets = SecretStore::new(&config.data_dir);
        Self {
            pool,
            config: Arc::new(config),
            storage,
            secrets,
        }
    }
}
