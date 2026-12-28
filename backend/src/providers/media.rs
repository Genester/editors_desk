//! Reading images and transcribing audio with a provider.

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::{Value, json};

use super::{
    AudioConfig, ChatConfig, ChatReply, VisionConfig, chat_reply, client, endpoint, truncate,
};
use crate::extract::{Extracted, ExtractedSegment};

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
