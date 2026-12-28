use std::path::PathBuf;

/// Runtime configuration, resolved from environment variables with local-first
/// defaults. Limits are deliberately small for v1 and can be raised per install.
#[derive(Clone, Debug)]
pub struct Config {
    pub data_dir: PathBuf,
    pub host: String,
    pub port: u16,
    /// Where Docker Compose publishes the port; unset outside a container.
    pub bind_address: Option<String>,
    /// Extra host names the app may be opened under, besides localhost and IPs.
    pub allowed_hosts: Vec<String>,
    pub max_file_bytes: u64,
    pub max_sources_per_document: i64,
    pub max_pdf_pages: u32,
    pub max_audio_seconds: u32,
    pub whisper_bin: Option<PathBuf>,
    pub whisper_model: Option<PathBuf>,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            data_dir: std::env::var("EDITORS_DESK_DATA_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| default_data_dir()),
            host: std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
            port: env_parse("PORT", 8080),
            bind_address: std::env::var("BIND_ADDRESS")
                .ok()
                .filter(|value| !value.is_empty()),
            allowed_hosts: parse_list(&std::env::var("ALLOWED_HOSTS").unwrap_or_default()),
            max_file_bytes: env_parse("MAX_FILE_BYTES", 20 * 1024 * 1024),
            max_sources_per_document: env_parse("MAX_SOURCES_PER_DOCUMENT", 50),
            max_pdf_pages: env_parse("MAX_PDF_PAGES", 300),
            max_audio_seconds: env_parse("MAX_AUDIO_SECONDS", 3600),
            whisper_bin: std::env::var("WHISPER_BIN").ok().map(PathBuf::from),
            whisper_model: std::env::var("WHISPER_MODEL").ok().map(PathBuf::from),
        }
    }

    /// Test helper: same defaults, but a caller-provided data directory.
    pub fn for_test(data_dir: PathBuf) -> Self {
        let mut config = Self::from_env();
        config.data_dir = data_dir;
        config
    }

    /// The address other devices could reach the app on, if any. In a container
    /// the app always listens on every interface, so the published address counts.
    pub fn exposed_on(&self) -> Option<&str> {
        let address = self.bind_address.as_deref().unwrap_or(&self.host);
        let host = address.trim_start_matches('[').trim_end_matches(']');
        let local = host.eq_ignore_ascii_case("localhost")
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback());
        (!local).then_some(address)
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("editors-desk.db")
    }
}

fn default_data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("editors-desk")
}

fn parse_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn env_parse<T>(key: &str, default: T) -> T
where
    T: std::str::FromStr,
{
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposure_follows_the_published_address() {
        let exposed = |host: &str, bind_address: Option<&str>| {
            let mut config = Config::for_test(PathBuf::new());
            config.host = host.to_string();
            config.bind_address = bind_address.map(str::to_string);
            config.exposed_on().map(str::to_string)
        };
        assert_eq!(exposed("127.0.0.1", None), None);
        assert_eq!(exposed("localhost", None), None);
        assert_eq!(exposed("::1", None), None);
        assert_eq!(exposed("0.0.0.0", None).as_deref(), Some("0.0.0.0"));
        assert_eq!(exposed("0.0.0.0", Some("127.0.0.1")), None);
        assert_eq!(
            exposed("0.0.0.0", Some("192.168.1.5")).as_deref(),
            Some("192.168.1.5")
        );
    }
}
