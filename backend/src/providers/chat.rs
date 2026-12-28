//! Text requests to a chat model.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::{ChatConfig, client, endpoint, truncate};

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

#[cfg(test)]
mod tests {
    use super::*;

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
