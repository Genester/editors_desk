//! Which provider to use, and whether it may see the user's content.

use anyhow::{Result, bail};
use sqlx::FromRow;
use url::{Host, Url};

use crate::{db::LOCAL_TENANT_ID, state::AppState};

#[derive(Clone, Debug)]
pub struct VisionConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ChatConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AudioConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
}

#[derive(FromRow)]
struct ProfileRow {
    id: String,
    base_url: String,
    model: String,
}

pub async fn vision_config(state: &AppState) -> Result<VisionConfig> {
    if let Some(row) = profile(state, "vision").await? {
        ensure_consent(state, &row.id, &row.base_url).await?;
        let api_key = state.secrets.get(&row.id).await?;
        return Ok(VisionConfig {
            base_url: row.base_url,
            model: row.model,
            api_key,
        });
    }

    if let Some(config) = vision_from_env() {
        return Ok(config);
    }

    bail!("No vision provider is configured. Add one in Settings to process images.")
}

pub async fn audio_remote_config(state: &AppState) -> Result<Option<AudioConfig>> {
    if let Some(row) = profile(state, "audio").await? {
        ensure_consent(state, &row.id, &row.base_url).await?;
        let api_key = state.secrets.get(&row.id).await?;
        return Ok(Some(AudioConfig {
            base_url: row.base_url,
            model: row.model,
            api_key,
        }));
    }

    Ok(audio_from_env())
}

pub async fn chat_config(state: &AppState) -> Result<ChatConfig> {
    for capability in ["chat", "vision"] {
        if let Some(row) = profile(state, capability).await? {
            ensure_consent(state, &row.id, &row.base_url).await?;
            let api_key = state.secrets.get(&row.id).await?;
            return Ok(ChatConfig {
                base_url: row.base_url,
                model: row.model,
                api_key,
            });
        }
    }

    if let Some(config) = chat_from_env() {
        return Ok(config);
    }

    bail!("No text model is configured. Add a provider in Settings to use AI actions.")
}

async fn profile(state: &AppState, capability: &str) -> Result<Option<ProfileRow>> {
    Ok(sqlx::query_as::<_, ProfileRow>(
        "SELECT id, base_url, model FROM provider_profiles
         WHERE tenant_id = ?1 AND capability = ?2
         LIMIT 1",
    )
    .bind(LOCAL_TENANT_ID)
    .bind(capability)
    .fetch_optional(&state.pool)
    .await?)
}

async fn ensure_consent(state: &AppState, profile_id: &str, base_url: &str) -> Result<()> {
    if is_local(base_url) {
        return Ok(());
    }

    let consent: Option<String> = sqlx::query_scalar(
        "SELECT id FROM consents
         WHERE provider_profile_id = ?1 AND scope = 'cloud_content' AND revoked_at IS NULL
         ORDER BY granted_at DESC LIMIT 1",
    )
    .bind(profile_id)
    .fetch_optional(&state.pool)
    .await?;

    if consent.is_none() {
        bail!("Cloud processing consent has not been granted for this provider.");
    }
    Ok(())
}

pub fn is_local(base_url: &str) -> bool {
    let Ok(url) = Url::parse(base_url) else {
        return false;
    };
    // Compare parsed addresses: "127.evil.example" is an ordinary domain name.
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn vision_from_env() -> Option<VisionConfig> {
    let base_url = std::env::var("VISION_BASE_URL")
        .or_else(|_| std::env::var("OPENAI_BASE_URL"))
        .ok()?;
    let model = std::env::var("VISION_MODEL")
        .or_else(|_| std::env::var("OPENAI_MODEL"))
        .unwrap_or_else(|_| "gpt-4o-mini".to_string());
    let api_key = std::env::var("VISION_API_KEY")
        .or_else(|_| std::env::var("OPENAI_API_KEY"))
        .ok();

    Some(VisionConfig {
        base_url,
        model,
        api_key,
    })
}

fn chat_from_env() -> Option<ChatConfig> {
    let base_url = std::env::var("CHAT_BASE_URL")
        .or_else(|_| std::env::var("OPENAI_BASE_URL"))
        .ok()?;
    let model = std::env::var("CHAT_MODEL")
        .or_else(|_| std::env::var("OPENAI_MODEL"))
        .unwrap_or_else(|_| "gpt-4o-mini".to_string());
    let api_key = std::env::var("CHAT_API_KEY")
        .or_else(|_| std::env::var("OPENAI_API_KEY"))
        .ok();

    Some(ChatConfig {
        base_url,
        model,
        api_key,
    })
}

fn audio_from_env() -> Option<AudioConfig> {
    let base_url = std::env::var("AUDIO_BASE_URL").ok()?;
    let model = std::env::var("AUDIO_MODEL").unwrap_or_else(|_| "whisper-1".to_string());
    let api_key = std::env::var("AUDIO_API_KEY").ok();

    Some(AudioConfig {
        base_url,
        model,
        api_key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_addresses_are_local() {
        for url in [
            "http://localhost:1234/v1",
            "http://127.0.0.1:1234/v1",
            "http://127.1.2.3/v1",
            "http://[::1]:1234/v1",
            "http://0.0.0.0:1234/v1",
        ] {
            assert!(is_local(url), "{url}");
        }
        for url in [
            "https://127.evil.example/v1",
            "https://localhost.evil.example/v1",
            "https://api.example.com/v1",
            "http://192.168.1.5/v1",
            "not a url",
        ] {
            assert!(!is_local(url), "{url}");
        }
    }
}
