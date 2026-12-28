use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::{Value, json};
use sqlx::FromRow;
use url::{Host, Url};

use crate::{
    db::LOCAL_TENANT_ID,
    extract::{Extracted, ExtractedSegment},
    state::AppState,
};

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

pub async fn test_vision(config: &VisionConfig) -> Result<String> {
    let messages = json!([
        { "role": "user", "content": "Reply with the single word OK." }
    ]);
    Ok(post_chat(config, messages, 8).await?.text)
}

/// Read the text in an image. `truncated` is set when the text stops part-way.
pub async fn ocr(config: &VisionConfig, image_bytes: &[u8]) -> Result<ChatReply> {
    let (jpeg, mime) = prepare_image(image_bytes)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&jpeg);
    let data_url = format!("data:{mime};base64,{encoded}");

    let messages = json!([
        {
            "role": "system",
            "content": "You are an OCR engine. Transcribe all text from the image exactly as written, preserving line breaks and paragraph structure. Do not summarize, explain, or add commentary. If the image has no legible text, return an empty string."
        },
        {
            "role": "user",
            "content": [
                { "type": "text", "text": "Transcribe the text in this image." },
                { "type": "image_url", "image_url": { "url": data_url } }
            ]
        }
    ]);

    let reply = post_chat(config, messages, 4096).await?;
    Ok(ChatReply {
        text: crate::extract::normalize_ocr(&reply.text),
        truncated: reply.truncated,
    })
}

pub async fn transcribe_remote(
    config: &AudioConfig,
    audio: Vec<u8>,
    filename: &str,
    mime: &str,
) -> Result<Extracted> {
    let part = reqwest::multipart::Part::bytes(audio)
        .file_name(filename.to_string())
        .mime_str(mime)?;
    let form = reqwest::multipart::Form::new()
        .text("model", config.model.clone())
        .text("response_format", "verbose_json")
        .part("file", part);

    let client = client()?;
    let mut request = client
        .post(endpoint(&config.base_url, "audio/transcriptions"))
        .multipart(form);
    if let Some(key) = &config.api_key {
        request = request.bearer_auth(key);
    }

    let response = request
        .send()
        .await
        .context("audio provider request failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("audio provider returned {status}: {}", truncate(&body, 300));
    }

    let value: Value = serde_json::from_str(&body).context("invalid audio provider response")?;
    let text = value["text"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .context("audio provider returned no transcript")?
        .to_string();

    let mut segments = Vec::new();
    if let Some(items) = value["segments"].as_array() {
        for (index, item) in items.iter().enumerate() {
            let segment_text = item["text"].as_str().unwrap_or("").trim();
            if segment_text.is_empty() {
                continue;
            }
            segments.push(ExtractedSegment {
                seq: index as i64 + 1,
                start_ms: item["start"].as_f64().map(|value| (value * 1000.0) as i64),
                end_ms: item["end"].as_f64().map(|value| (value * 1000.0) as i64),
                text: segment_text.to_string(),
                page_no: None,
                confidence: None,
            });
        }
    }

    Ok(Extracted {
        text,
        method: "asr",
        model: Some(config.model.clone()),
        page_count: None,
        segments,
    })
}

fn prepare_image(bytes: &[u8]) -> Result<(Vec<u8>, &'static str)> {
    let image = image::load_from_memory(bytes).context("invalid image file")?;
    let max_dimension = 2048;

    let image = if image.width().max(image.height()) > max_dimension {
        image.resize(
            max_dimension,
            max_dimension,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        image
    };

    let rgb = image::DynamicImage::ImageRgb8(image.to_rgb8());
    let mut jpeg = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut jpeg);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 85)
        .encode_image(&rgb)
        .context("failed to encode image")?;

    Ok((jpeg, "image/jpeg"))
}

async fn post_chat(config: &VisionConfig, messages: Value, max_tokens: u32) -> Result<ChatReply> {
    chat_reply(
        &ChatConfig {
            base_url: config.base_url.clone(),
            model: config.model.clone(),
            api_key: config.api_key.clone(),
        },
        messages,
        max_tokens,
        0.0,
    )
    .await
}

pub struct ChatReply {
    pub text: String,
    /// The model hit its output limit, so `text` stops part-way.
    pub truncated: bool,
}

pub async fn chat(
    config: &ChatConfig,
    messages: Value,
    max_tokens: u32,
    temperature: f32,
) -> Result<String> {
    Ok(chat_reply(config, messages, max_tokens, temperature)
        .await?
        .text)
}

pub async fn chat_reply(
    config: &ChatConfig,
    messages: Value,
    max_tokens: u32,
    temperature: f32,
) -> Result<ChatReply> {
    let client = client()?;
    let mut request = client
        .post(endpoint(&config.base_url, "chat/completions"))
        .json(&json!({
            "model": config.model,
            "messages": messages,
            "max_tokens": max_tokens,
            "temperature": temperature,
        }));

    if let Some(key) = &config.api_key {
        request = request.bearer_auth(key);
    }

    let response = request.send().await.context("provider request failed")?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        bail!("provider returned {status}: {}", truncate(&body, 300));
    }

    let value: Value = serde_json::from_str(&body).context("invalid provider response")?;
    let content = extract_content(&value).context("provider returned no message")?;
    let cleaned = strip_code_fences(content.trim());

    if cleaned.is_empty() {
        bail!("provider returned empty text");
    }
    Ok(ChatReply {
        text: cleaned.to_string(),
        truncated: value["choices"][0]["finish_reason"] == "length",
    })
}

fn extract_content(value: &Value) -> Option<String> {
    let content = &value["choices"][0]["message"]["content"];

    if let Some(text) = content.as_str() {
        return Some(text.to_string());
    }

    if let Some(parts) = content.as_array() {
        let mut text = String::new();
        for part in parts {
            if let Some(fragment) = part["text"].as_str() {
                text.push_str(fragment);
            }
        }
        if !text.is_empty() {
            return Some(text);
        }
    }

    None
}

/// Remove a code fence around the whole reply, but keep fences that belong to it.
fn strip_code_fences(text: &str) -> &str {
    let text = text.trim();
    let Some(rest) = text.strip_prefix("```") else {
        return text;
    };
    let Some((tag, inner)) = rest.split_once('\n') else {
        return rest.strip_suffix("```").unwrap_or(rest).trim();
    };

    let is_fence = |line: &str| line.trim_start().starts_with("```");
    let fences = inner.lines().filter(|line| is_fence(line)).count();
    let tag = tag.trim_matches(|character: char| character == '`' || character.is_whitespace());
    let is_markdown = tag.eq_ignore_ascii_case("markdown") || tag.eq_ignore_ascii_case("md");
    let last_is_fence = inner.lines().last().is_some_and(is_fence);

    // Without a Markdown tag, other fences mean the reply starts with a code block.
    // A reply that was cut off has no closing fence.
    if !(is_markdown || fences == 0 || (fences == 1 && last_is_fence)) {
        return text;
    }
    if fences % 2 == 1 && last_is_fence {
        return inner.rsplit_once('\n').map_or("", |(body, _)| body).trim();
    }
    inner.trim()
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

    #[test]
    fn unwraps_replies_without_breaking_code_blocks() {
        for (reply, expected) in [
            ("plain", "plain"),
            ("```\nplain\n```", "plain"),
            ("```text\nplain\n```", "plain"),
            ("```markdown\n# Title\n\nBody\n```", "# Title\n\nBody"),
            ("```md\nA\n```js\nx\n```\nB\n```", "A\n```js\nx\n```\nB"),
            // Cut off before the closing fence.
            ("```markdown\n# Title\n\nBo", "# Title\n\nBo"),
            // Starts with a code block of its own.
            ("```js\nx\n```\nText", "```js\nx\n```\nText"),
            (
                "```\nx\n```\nText\n```\ny\n```",
                "```\nx\n```\nText\n```\ny\n```",
            ),
        ] {
            assert_eq!(strip_code_fences(reply), expected, "{reply:?}");
        }
    }
}
