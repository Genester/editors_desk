//! Checks and cleans up the JSON that the model returns.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::error::AppError;

const MAX_QUESTIONS: usize = 10;

pub(super) fn parse_json_object(raw: &str) -> Result<Value, AppError> {
    let raw = raw.trim();
    let raw = raw
        .strip_prefix("```json")
        .or_else(|| raw.strip_prefix("```"))
        .unwrap_or(raw);
    let raw = raw.strip_suffix("```").unwrap_or(raw).trim();

    let start = raw
        .find('{')
        .ok_or_else(|| AppError::Upstream("AI response did not contain JSON".to_string()))?;
    let end = raw
        .rfind('}')
        .ok_or_else(|| AppError::Upstream("AI response did not contain JSON".to_string()))?;

    serde_json::from_str(&raw[start..=end])
        .map_err(|error| AppError::Upstream(format!("AI returned invalid JSON: {error}")))
}

pub(super) fn normalize_organize(value: Value, valid: &[i64]) -> Result<Value, AppError> {
    let valid: HashSet<i64> = valid.iter().copied().collect();
    let sections = value["sections"]
        .as_array()
        .ok_or_else(|| AppError::Upstream("AI response is missing 'sections'".to_string()))?;

    let mut normalized_sections = Vec::new();
    for section in sections {
        let title = section["title"].as_str().unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let summary = section["summary"].as_str().unwrap_or("").trim();
        let numbers: Vec<i64> = section["source_numbers"]
            .as_array()
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_i64)
                    .filter(|number| valid.contains(number))
                    .collect()
            })
            .unwrap_or_default();

        normalized_sections.push(json!({
            "title": title,
            "summary": summary,
            "source_numbers": numbers,
        }));
    }

    if normalized_sections.is_empty() {
        return Err(AppError::Upstream(
            "AI response did not contain a usable outline.".to_string(),
        ));
    }

    let mut duplicates = Vec::new();
    if let Some(items) = value["duplicates"].as_array() {
        for item in items {
            let numbers: Vec<i64> = item["source_numbers"]
                .as_array()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_i64)
                        .filter(|number| valid.contains(number))
                        .collect()
                })
                .unwrap_or_default();
            if numbers.len() < 2 {
                continue;
            }
            duplicates.push(json!({
                "source_numbers": numbers,
                "reason": item["reason"].as_str().unwrap_or(""),
            }));
        }
    }

    Ok(json!({
        "sections": normalized_sections,
        "duplicates": duplicates,
        "notes": value["notes"].as_str().unwrap_or(""),
    }))
}

pub(super) fn normalize_questions(value: &[Value]) -> Vec<String> {
    value
        .iter()
        .filter_map(Value::as_str)
        .map(|question| strip_question_number(question.trim()))
        .filter(|question| !question.is_empty())
        .take(MAX_QUESTIONS)
        .collect()
}

fn strip_question_number(question: &str) -> String {
    let trimmed = question.trim_start();
    let digits = trimmed
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .count();
    if digits == 0 {
        return question.to_string();
    }
    let after_digits = &trimmed[digits..];
    if let Some(rest) = after_digits
        .strip_prefix(". ")
        .or_else(|| after_digits.strip_prefix(") "))
    {
        return rest.trim().to_string();
    }
    question.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_question_lists() {
        let value = json!([
            "What evidence supports the main claim?",
            "  2. Which examples would clarify the setup?  ",
            "",
            "Already answered?"
        ]);
        let questions = normalize_questions(value.as_array().unwrap());
        assert_eq!(
            questions,
            vec![
                "What evidence supports the main claim?".to_string(),
                "Which examples would clarify the setup?".to_string(),
                "Already answered?".to_string(),
            ]
        );
    }

    #[test]
    fn limits_question_lists_to_ten() {
        let value = Value::Array(
            (0..12)
                .map(|index| json!(format!("Question {index}?")))
                .collect(),
        );
        assert_eq!(
            normalize_questions(value.as_array().unwrap()).len(),
            MAX_QUESTIONS
        );
    }
}
