use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Secrets {
    #[serde(default)]
    pub api_keys: HashMap<String, String>,
}

/// API keys live outside SQLite in a `0600` JSON file, keyed by provider profile.
#[derive(Clone, Debug)]
pub struct SecretStore {
    path: PathBuf,
}

impl SecretStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("secrets.json"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn get(&self, profile_id: &str) -> Result<Option<String>> {
        Ok(self.load().await?.api_keys.get(profile_id).cloned())
    }

    pub async fn set(&self, profile_id: &str, api_key: Option<&str>) -> Result<()> {
        let mut secrets = self.load().await?;
        match api_key {
            Some(key) if !key.trim().is_empty() => {
                secrets
                    .api_keys
                    .insert(profile_id.to_string(), key.trim().to_string());
            }
            _ => {
                secrets.api_keys.remove(profile_id);
            }
        }
        self.save(&secrets).await
    }

    async fn load(&self) -> Result<Secrets> {
        match tokio::fs::read(&self.path).await {
            Ok(bytes) => serde_json::from_slice(&bytes).context("invalid secrets file"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Secrets::default()),
            Err(error) => Err(error.into()),
        }
    }

    async fn save(&self, secrets: &Secrets) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let temp = self.path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(secrets)?;
        tokio::fs::write(&temp, bytes).await?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o600)).await?;
        }

        tokio::fs::rename(&temp, &self.path).await?;
        Ok(())
    }
}
