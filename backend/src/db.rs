use std::str::FromStr;

use sqlx::{
    Sqlite, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::config::Config;

pub const LOCAL_TENANT_ID: &str = "local";
pub const LOCAL_USER_ID: &str = "local-user";

pub async fn connect(config: &Config) -> anyhow::Result<SqlitePool> {
    tokio::fs::create_dir_all(&config.data_dir).await?;

    let url = format!("sqlite://{}", config.db_path().display());
    let options = SqliteConnectOptions::from_str(&url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    seed(&pool).await?;
    Ok(pool)
}

/// Start a transaction that will write. Taking the write lock up front makes
/// concurrent writers wait; a transaction that reads first and upgrades later
/// fails straight away with "database is locked".
pub async fn begin_write(pool: &SqlitePool) -> sqlx::Result<Transaction<'static, Sqlite>> {
    pool.begin_with("BEGIN IMMEDIATE").await
}

async fn seed(pool: &SqlitePool) -> anyhow::Result<()> {
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query("INSERT OR IGNORE INTO tenants (id, name, created_at) VALUES (?1, ?2, ?3)")
        .bind(LOCAL_TENANT_ID)
        .bind("Local")
        .bind(&now)
        .execute(pool)
        .await?;

    sqlx::query(
        "INSERT OR IGNORE INTO users (id, tenant_id, display_name, created_at) VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(LOCAL_USER_ID)
    .bind(LOCAL_TENANT_ID)
    .bind("Local user")
    .bind(&now)
    .execute(pool)
    .await?;

    Ok(())
}
