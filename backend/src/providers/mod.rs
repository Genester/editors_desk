mod chat;
mod config;
mod media;

use std::time::Duration;

use anyhow::Result;

pub use chat::{ChatReply, chat, chat_reply};
pub use config::{
    AudioConfig, ChatConfig, VisionConfig, audio_remote_config, chat_config, is_local,
    vision_config,
};
pub use media::{ocr, test_vision, transcribe_remote};

fn endpoint(base_url: &str, path: &str) -> String {
    format!("{}/{}", base_url.trim_end_matches('/'), path)
}

fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()?)
}

fn truncate(value: &str, max_chars: usize) -> String {
    let value = value.replace('\n', " ");
    if value.chars().count() <= max_chars {
        value
    } else {
        let mut result: String = value.chars().take(max_chars).collect();
        result.push('…');
        result
    }
}
