use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
use url::Url;

use crate::{
    audio,
    db::{self, LOCAL_TENANT_ID},
    error::AppError,
    providers,
    state::AppState,
};

#[derive(FromRow)]
struct ProfileRow {
    id: String,
    capability: String,
    base_url: String,
    model: String,
}

#[derive(Deserialize)]
pub struct UpsertProvider {
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub consent: Option<bool>,
}

pub async fn list_providers(State(state): State<AppState>) -> Result<Json<Vec<Value>>, AppError> {
    let rows = sqlx::query_as::<_, ProfileRow>(
        "SELECT id, capability, base_url, model FROM provider_profiles
         WHERE tenant_id = ?1 ORDER BY capability",
    )
    .bind(LOCAL_TENANT_ID)
    .fetch_all(&state.pool)
    .await?;

    let mut providers = Vec::new();
    for row in rows {
        providers.push(provider_view(&state, row).await?);
    }

    Ok(Json(providers))
}

pub async fn upsert_provider(
    State(state): State<AppState>,
    Path(capability): Path<String>,
    Json(body): Json<UpsertProvider>,
) -> Result<Json<Value>, AppError> {
    let capability = validate_capability(&capability)?;
    let base_url = validate_base_url(&body.base_url)?;
    let model = body.model.trim().to_string();

    if model.is_empty() {
        return Err(AppError::BadRequest("model cannot be empty".to_string()));
    }

    let existing: Option<(String, String)> = sqlx::query_as(
        "SELECT id, base_url FROM provider_profiles WHERE tenant_id = ?1 AND capability = ?2",
    )
    .bind(LOCAL_TENANT_ID)
    .bind(capability)
    .fetch_optional(&state.pool)
    .await?;

    // The key and consent were given to one server; never carry them to another.
    let server_changed = existing
        .as_ref()
        .is_some_and(|(_, previous)| !same_server(previous, &base_url));

    let now = chrono::Utc::now().to_rfc3339();
    let id = existing
        .map(|(id, _)| id)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    // Before the new address is saved, so no request can pair it with the old key.
    if server_changed {
        state
            .secrets
            .set(&id, None)
            .await
            .map_err(|error| AppError::Internal(format!("failed to remove API key: {error}")))?;
    }

    let mut tx = db::begin_write(&state.pool).await?;

    sqlx::query(
        "INSERT INTO provider_profiles (id, tenant_id, capability, base_url, model, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT(tenant_id, capability) DO UPDATE SET
             base_url = excluded.base_url,
             model = excluded.model,
             updated_at = excluded.updated_at",
    )
    .bind(&id)
    .bind(LOCAL_TENANT_ID)
    .bind(capability)
    .bind(&base_url)
    .bind(&model)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let consent = body.consent.or(server_changed.then_some(false));
    if let Some(consent) = consent {
        if consent {
            sqlx::query(
                "UPDATE consents SET revoked_at = ?1
                 WHERE provider_profile_id = ?2 AND scope = 'cloud_content' AND revoked_at IS NULL",
            )
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                "INSERT INTO consents (id, provider_profile_id, scope, granted_at)
                 VALUES (?1, ?2, 'cloud_content', ?3)",
            )
            .bind(uuid::Uuid::new_v4().to_string())
            .bind(&id)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query(
                "UPDATE consents SET revoked_at = ?1
                 WHERE provider_profile_id = ?2 AND scope = 'cloud_content' AND revoked_at IS NULL",
            )
            .bind(&now)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;

    if let Some(api_key) = body.api_key.as_deref() {
        state
            .secrets
            .set(&id, Some(api_key))
            .await
            .map_err(|error| AppError::Internal(format!("failed to store API key: {error}")))?;
    }

    let row = sqlx::query_as::<_, ProfileRow>(
        "SELECT id, capability, base_url, model FROM provider_profiles WHERE id = ?1",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(provider_view(&state, row).await?))
}

pub async fn delete_provider(
    State(state): State<AppState>,
    Path(capability): Path<String>,
) -> Result<StatusCode, AppError> {
    let capability = validate_capability(&capability)?;

    let id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM provider_profiles WHERE tenant_id = ?1 AND capability = ?2",
    )
    .bind(LOCAL_TENANT_ID)
    .bind(capability)
    .fetch_optional(&state.pool)
    .await?;

    let Some(id) = id else {
        return Err(AppError::NotFound("provider"));
    };

    sqlx::query("DELETE FROM provider_profiles WHERE id = ?1")
        .bind(&id)
        .execute(&state.pool)
        .await?;

    state
        .secrets
        .set(&id, None)
        .await
        .map_err(|error| AppError::Internal(format!("failed to remove API key: {error}")))?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn test_provider(
    State(state): State<AppState>,
    Path(capability): Path<String>,
) -> Result<Json<Value>, AppError> {
    let capability = validate_capability(&capability)?;

    match capability {
        "vision" => {
            let config = providers::vision_config(&state)
                .await
                .map_err(|error| AppError::BadRequest(error.to_string()))?;
            match providers::test_vision(&config).await {
                Ok(reply) => Ok(Json(json!({
                    "ok": true,
                    "message": format!("Provider replied: {reply}")
                }))),
                Err(error) => Ok(Json(json!({
                    "ok": false,
                    "message": format!("Provider test failed: {error:#}")
                }))),
            }
        }
        "audio" => {
            let (available, binary, model) = audio::whisper_status(&state);
            Ok(Json(json!({
                "ok": available,
                "message": if available {
                    "Local Whisper is ready.".to_string()
                } else {
                    format!("Local Whisper is not ready. Run `make setup-whisper` or set WHISPER_BIN/WHISPER_MODEL. Looked for {binary} and {model}.")
                }
            })))
        }
        other => Ok(Json(json!({
            "ok": false,
            "message": format!("No test is available for '{other}'.")
        }))),
    }
}

pub async fn media_status(State(state): State<AppState>) -> Json<Value> {
    let (available, binary, model) = audio::whisper_status(&state);
    Json(json!({
        "whisper": {
            "available": available,
            "binary": binary,
            "model": model,
        }
    }))
}

async fn provider_view(state: &AppState, row: ProfileRow) -> Result<Value, AppError> {
    let has_key = state
        .secrets
        .get(&row.id)
        .await
        .map_err(|error| AppError::Internal(error.to_string()))?
        .is_some();

    let consent: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM consents
            WHERE provider_profile_id = ?1 AND scope = 'cloud_content' AND revoked_at IS NULL
        )",
    )
    .bind(&row.id)
    .fetch_one(&state.pool)
    .await?;

    Ok(json!({
        "capability": row.capability,
        "base_url": row.base_url,
        "model": row.model,
        "has_key": has_key,
        "local": providers::is_local(&row.base_url),
        "consent": consent,
    }))
}

fn validate_capability(capability: &str) -> Result<&str, AppError> {
    match capability {
        "vision" | "audio" | "chat" => Ok(capability),
        _ => Err(AppError::BadRequest(format!(
            "unknown capability '{capability}'; expected vision, audio, or chat"
        ))),
    }
}

fn same_server(left: &str, right: &str) -> bool {
    match (Url::parse(left), Url::parse(right)) {
        (Ok(left), Ok(right)) => left.origin() == right.origin(),
        _ => false,
    }
}

fn validate_base_url(value: &str) -> Result<String, AppError> {
    let trimmed = value.trim();
    let url = Url::parse(trimmed)
        .map_err(|_| AppError::BadRequest("base URL must be a valid URL".to_string()))?;

    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::BadRequest(
            "base URL must use http or https".to_string(),
        ));
    }

    Ok(trimmed.trim_end_matches('/').to_string())
}
