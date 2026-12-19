use std::collections::HashSet;

use serde_json::Value;

/// Minimum percentage of meaningful block words that must appear in a source
/// before the source is attached automatically.
pub const MIN_MATCH_PERCENT: f64 = 30.0;

/// Maximum number of automatically attached sources per block.
pub const MAX_AUTO_MATCHES: usize = 3;

#[derive(Debug, Clone)]
pub struct SourceIndex {
    pub seq_no: i64,
    pub words: HashSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceMatch {
    pub seq_no: i64,
    pub confidence: f64,
}

pub fn index_source(seq_no: i64, text: &str) -> SourceIndex {
    SourceIndex {
        seq_no,
        words: tokenize(text).into_iter().collect(),
    }
}

/// Extract plain text from a ProseMirror/Tiptap block JSON value.
pub fn block_text(content: &Value) -> String {
    let mut text = String::new();
    collect_text(content, &mut text);
    text
}

/// Score every source against a block, returning matches sorted from closest
/// to least close. Confidence is the rounded percentage of the block's
/// meaningful words that also occur in the source.
pub fn score_block(block_text: &str, sources: &[SourceIndex]) -> Vec<SourceMatch> {
    let words = tokenize(block_text);
    if words.is_empty() {
        return Vec::new();
    }

    let mut matches: Vec<SourceMatch> = sources
        .iter()
        .filter_map(|source| {
            if source.words.is_empty() {
                return None;
            }
            let matched = words
                .iter()
                .filter(|word| source.words.contains(word.as_str()))
                .count();
            if matched == 0 {
                return None;
            }
            let confidence = (matched as f64 / words.len() as f64 * 100.0).round();
            Some(SourceMatch {
                seq_no: source.seq_no,
                confidence,
            })
        })
        .collect();

    matches.sort_by(|left, right| {
        right
            .confidence
            .partial_cmp(&left.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.seq_no.cmp(&right.seq_no))
    });
    matches
}

/// Closest source matches that clear the automatic-tagging threshold.
pub fn auto_matches(block_text: &str, sources: &[SourceIndex]) -> Vec<SourceMatch> {
    score_block(block_text, sources)
        .into_iter()
        .filter(|source| source.confidence >= MIN_MATCH_PERCENT)
        .take(MAX_AUTO_MATCHES)
        .collect()
}

/// Percentage of meaningful words in the draft that come from the author's
/// notes (matching source text) or from user-authored blocks (`new`/`source`)
/// rather than AI-generated text. `blocks` contains `(origin, text)` pairs and
/// must not include the attribution footer itself.
pub fn human_word_percent(blocks: &[(&str, &str)], sources: &[SourceIndex]) -> u32 {
    let source_words: HashSet<&str> = sources
        .iter()
        .flat_map(|source| source.words.iter().map(String::as_str))
        .collect();

    let mut total = 0usize;
    let mut human = 0usize;
    for (origin, text) in blocks {
        let human_block = matches!(*origin, "source" | "new");
        for token in tokenize(text) {
            total += 1;
            if human_block || source_words.contains(token.as_str()) {
                human += 1;
            }
        }
    }

    if total == 0 {
        0
    } else {
        ((human as f64 / total as f64) * 100.0).round() as u32
    }
}

pub fn attribution_footer(percent: u32) -> String {
    let percent = percent.min(100);
    format!(
        "Drafted with Editors' Desk: {percent}% of words match your notes or edits; the rest were AI-generated."
    )
}

pub fn is_attribution_footer(content: &Value) -> bool {
    content["attrs"]["attributionFooter"] == Value::Bool(true)
}

fn collect_text(value: &Value, out: &mut String) {
    match value {
        Value::Object(object) => {
            if object.get("type").and_then(Value::as_str) == Some("text")
                && let Some(text) = object.get("text").and_then(Value::as_str)
            {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(text);
            }
            if let Some(children) = object.get("content").and_then(Value::as_array) {
                for child in children {
                    collect_text(child, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_text(item, out);
            }
        }
        _ => {}
    }
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();

    for character in text.chars() {
        if character.is_alphanumeric() {
            current.extend(character.to_lowercase());
        } else if !current.is_empty() {
            push_token(&mut tokens, std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        push_token(&mut tokens, current);
    }

    tokens
}

fn push_token(tokens: &mut Vec<String>, token: String) {
    if !is_stop_word(&token) {
        tokens.push(token);
    }
}

fn is_stop_word(word: &str) -> bool {
    matches!(
        word,
        "a" | "an"
            | "and"
            | "are"
            | "as"
            | "at"
            | "be"
            | "been"
            | "being"
            | "but"
            | "by"
            | "can"
            | "could"
            | "did"
            | "do"
            | "does"
            | "for"
            | "from"
            | "had"
            | "has"
            | "have"
            | "he"
            | "her"
            | "here"
            | "him"
            | "his"
            | "how"
            | "i"
            | "if"
            | "in"
            | "into"
            | "is"
            | "it"
            | "its"
            | "just"
            | "may"
            | "me"
            | "might"
            | "more"
            | "most"
            | "my"
            | "no"
            | "not"
            | "of"
            | "on"
            | "or"
            | "our"
            | "over"
            | "same"
            | "she"
            | "should"
            | "so"
            | "some"
            | "than"
            | "that"
            | "the"
            | "their"
            | "them"
            | "then"
            | "there"
            | "these"
            | "they"
            | "this"
            | "those"
            | "to"
            | "too"
            | "under"
            | "us"
            | "very"
            | "was"
            | "we"
            | "were"
            | "what"
            | "when"
            | "where"
            | "which"
            | "who"
            | "why"
            | "will"
            | "with"
            | "would"
            | "you"
            | "your"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_text_from_nested_blocks() {
        let content = json!({
            "type": "bulletList",
            "content": [
                { "type": "listItem", "content": [
                    { "type": "paragraph", "content": [
                        { "type": "text", "text": "Alpha" },
                        { "type": "text", "text": "beta" }
                    ]}
                ]}
            ]
        });
        assert_eq!(block_text(&content), "Alpha beta");
    }

    #[test]
    fn scores_word_overlap_as_percentage() {
        let sources = vec![
            index_source(1, "The quick brown fox jumps over the lazy dog"),
            index_source(2, "Completely unrelated material about cooking"),
        ];
        let matches = score_block("quick brown fox", &sources);
        assert_eq!(
            matches,
            vec![SourceMatch {
                seq_no: 1,
                confidence: 100.0
            }]
        );
    }

    #[test]
    fn auto_matches_filters_threshold_and_limits_results() {
        let sources = vec![
            index_source(1, "alpha beta gamma delta"),
            index_source(2, "alpha beta gamma"),
            index_source(3, "alpha beta"),
            index_source(4, "alpha"),
            index_source(5, "zeta"),
        ];
        let matches = auto_matches("alpha beta gamma delta", &sources);
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0].seq_no, 1);
        assert_eq!(matches[0].confidence, 100.0);
        assert!(matches.iter().all(|m| m.seq_no != 5));
    }

    #[test]
    fn computes_human_word_percentage_from_notes_and_edits() {
        let sources = vec![index_source(1, "alpha beta gamma")];
        let blocks = [
            ("ai", "alpha beta invented words"),
            ("new", "fresh original phrasing"),
            ("source", "alpha copied note"),
        ];
        // Meaningful words: alpha, beta, invented, words (2 match),
        // my, own, phrasing (3 human), alpha, copied, note (3 human).
        assert_eq!(human_word_percent(&blocks, &sources), 80);
    }

    #[test]
    fn builds_attribution_footer_line() {
        let line = attribution_footer(72);
        assert!(line.contains("Editors' Desk"));
        assert!(line.contains("72%"));
        assert!(line.contains("AI-generated"));
    }
}
