//! Turns the model's Markdown into draft blocks with source citations.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::{draft_models::DraftBlockInput, provenance};

pub(super) fn markdown_to_blocks(
    markdown: &str,
    valid: &HashSet<i64>,
) -> (Vec<DraftBlockInput>, Vec<i64>) {
    let mut blocks = Vec::new();
    let mut unknown = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let normalized = markdown.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();

        if trimmed.starts_with("```") {
            flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
            let mut code = Vec::new();
            index += 1;
            while index < lines.len() && !lines[index].trim().starts_with("```") {
                code.push(lines[index]);
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            if !code.is_empty() {
                blocks.push(DraftBlockInput {
                    id: uuid::Uuid::new_v4().to_string(),
                    block_type: "codeBlock".to_string(),
                    content: json!({
                        "type": "codeBlock",
                        "attrs": block_attrs(&[]),
                        "content": [ { "type": "text", "text": code.join("\n") } ]
                    }),
                    origin: "ai".to_string(),
                    provenance_locked: false,
                    sources: Vec::new(),
                });
            }
            continue;
        }

        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
            index += 1;
            continue;
        }

        if let Some((level, heading)) = parse_heading(trimmed) {
            flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
            let mut sources = Vec::new();
            let content = parse_inline(heading, valid, &mut sources, &mut unknown);
            blocks.push(DraftBlockInput {
                id: uuid::Uuid::new_v4().to_string(),
                block_type: "heading".to_string(),
                content: json!({
                    "type": "heading",
                    "attrs": { "level": level, "blockId": uuid::Uuid::new_v4().to_string(), "origin": "ai", "sources": sources },
                    "content": content
                }),
                origin: "ai".to_string(),
                provenance_locked: false,
                sources,
            });
            index += 1;
            continue;
        }

        if trimmed == "---" || trimmed == "***" {
            flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
            blocks.push(DraftBlockInput {
                id: uuid::Uuid::new_v4().to_string(),
                block_type: "horizontalRule".to_string(),
                content: json!({
                    "type": "horizontalRule",
                    "attrs": { "blockId": uuid::Uuid::new_v4().to_string(), "origin": "ai", "sources": [] }
                }),
                origin: "ai".to_string(),
                provenance_locked: false,
                sources: Vec::new(),
            });
            index += 1;
            continue;
        }

        if let Some(item) = parse_list_item(trimmed) {
            flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
            let ordered = item.ordered;
            let mut items = Vec::new();
            let mut list_sources = Vec::new();

            while index < lines.len() {
                let candidate = lines[index].trim();
                let Some(next) = parse_list_item(candidate) else {
                    break;
                };
                if next.ordered != ordered {
                    break;
                }

                let mut sources = Vec::new();
                let content = parse_inline(next.text, valid, &mut sources, &mut unknown);
                for source in &sources {
                    if !list_sources.contains(source) {
                        list_sources.push(*source);
                    }
                }

                items.push(json!({
                    "type": "listItem",
                    "attrs": { "blockId": uuid::Uuid::new_v4().to_string(), "origin": "ai", "sources": sources },
                    "content": [ { "type": "paragraph", "content": content } ]
                }));
                index += 1;
            }

            if !items.is_empty() {
                let block_type = if ordered { "orderedList" } else { "bulletList" };
                blocks.push(DraftBlockInput {
                    id: uuid::Uuid::new_v4().to_string(),
                    block_type: block_type.to_string(),
                    content: json!({
                        "type": block_type,
                        "attrs": { "blockId": uuid::Uuid::new_v4().to_string(), "origin": "ai", "sources": list_sources },
                        "content": items
                    }),
                    origin: "ai".to_string(),
                    provenance_locked: false,
                    sources: list_sources,
                });
            }
            continue;
        }

        if let Some(quote) = trimmed.strip_prefix('>') {
            flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
            let mut quote_lines = vec![quote.trim().to_string()];
            index += 1;
            while index < lines.len() {
                let next = lines[index].trim();
                if let Some(next_quote) = next.strip_prefix('>') {
                    quote_lines.push(next_quote.trim().to_string());
                    index += 1;
                } else {
                    break;
                }
            }

            let mut sources = Vec::new();
            let content = parse_inline(&quote_lines.join(" "), valid, &mut sources, &mut unknown);
            blocks.push(DraftBlockInput {
                id: uuid::Uuid::new_v4().to_string(),
                block_type: "blockquote".to_string(),
                content: json!({
                    "type": "blockquote",
                    "attrs": { "blockId": uuid::Uuid::new_v4().to_string(), "origin": "ai", "sources": sources },
                    "content": [ { "type": "paragraph", "content": content } ]
                }),
                origin: "ai".to_string(),
                provenance_locked: false,
                sources,
            });
            continue;
        }

        paragraph.push(trimmed.to_string());
        index += 1;
    }

    flush_paragraph(&mut paragraph, &mut blocks, valid, &mut unknown);
    (blocks, unknown)
}

fn flush_paragraph(
    paragraph: &mut Vec<String>,
    blocks: &mut Vec<DraftBlockInput>,
    valid: &HashSet<i64>,
    unknown: &mut Vec<i64>,
) {
    if paragraph.is_empty() {
        return;
    }

    let text = paragraph.join(" ");
    paragraph.clear();
    let mut sources = Vec::new();
    let content = parse_inline(&text, valid, &mut sources, unknown);
    if content.is_empty() {
        return;
    }

    blocks.push(DraftBlockInput {
        id: uuid::Uuid::new_v4().to_string(),
        block_type: "paragraph".to_string(),
        content: json!({
            "type": "paragraph",
            "attrs": { "blockId": uuid::Uuid::new_v4().to_string(), "origin": "ai", "sources": sources },
            "content": content
        }),
        origin: "ai".to_string(),
        provenance_locked: false,
        sources,
    });
}

fn parse_heading(line: &str) -> Option<(u32, &str)> {
    let hashes = line
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = line[hashes..].trim();
    if rest.is_empty() {
        return None;
    }
    Some((hashes as u32, rest))
}

struct ListItemText<'a> {
    ordered: bool,
    text: &'a str,
}

fn parse_list_item(line: &str) -> Option<ListItemText<'_>> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(ListItemText {
            ordered: false,
            text: rest.trim(),
        });
    }

    let dot = line.find(". ")?;
    let number = &line[..dot];
    if !number.is_empty() && number.chars().all(|character| character.is_ascii_digit()) {
        return Some(ListItemText {
            ordered: true,
            text: line[dot + 2..].trim(),
        });
    }

    None
}

fn parse_inline(
    text: &str,
    valid: &HashSet<i64>,
    sources: &mut Vec<i64>,
    unknown: &mut Vec<i64>,
) -> Vec<Value> {
    let mut nodes = Vec::new();
    let mut plain = String::new();
    let mut index = 0;

    while index < text.len() {
        let rest = &text[index..];

        if let Some(after_open) = rest.strip_prefix("**")
            && let Some(end) = after_open.find("**")
        {
            push_plain(&mut nodes, &mut plain);
            let inner = &after_open[..end];
            if !inner.is_empty() {
                nodes.push(json!({
                    "type": "text",
                    "text": inner,
                    "marks": [ { "type": "bold" } ]
                }));
            }
            index += 2 + end + 2;
            continue;
        }

        if !rest.starts_with("**")
            && let Some(after_open) = rest.strip_prefix('*')
            && let Some(end) = after_open.find('*')
        {
            push_plain(&mut nodes, &mut plain);
            let inner = &after_open[..end];
            if !inner.is_empty() {
                nodes.push(json!({
                    "type": "text",
                    "text": inner,
                    "marks": [ { "type": "italic" } ]
                }));
            }
            index += 1 + end + 1;
            continue;
        }

        if let Some(after_open) = rest.strip_prefix('`')
            && let Some(end) = after_open.find('`')
        {
            push_plain(&mut nodes, &mut plain);
            let inner = &after_open[..end];
            if !inner.is_empty() {
                nodes.push(json!({
                    "type": "text",
                    "text": inner,
                    "marks": [ { "type": "code" } ]
                }));
            }
            index += 1 + end + 1;
            continue;
        }

        if let Some(after_open) = rest.strip_prefix('[')
            && let Some(close) = after_open.find(']')
        {
            let inner = &after_open[..close];
            let after = &after_open[close + 1..];

            if inner.chars().all(|character| character.is_ascii_digit())
                && !inner.is_empty()
                && !after.starts_with('(')
            {
                if let Ok(seq_no) = inner.parse::<i64>() {
                    if valid.contains(&seq_no) {
                        if !sources.contains(&seq_no) {
                            sources.push(seq_no);
                        }
                    } else if !unknown.contains(&seq_no) {
                        unknown.push(seq_no);
                    }
                }
                let next = after.chars().next();
                if next.is_none_or(|character| {
                    character.is_whitespace()
                        || matches!(
                            character,
                            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}'
                        )
                }) {
                    trim_trailing_whitespace(&mut nodes, &mut plain);
                }
                index += close + 2;
                continue;
            }

            if let Some(link_body) = after.strip_prefix('(')
                && let Some(link_end) = link_body.find(')')
            {
                push_plain(&mut nodes, &mut plain);
                let href = &link_body[..link_end];
                if !inner.is_empty() {
                    nodes.push(json!({
                        "type": "text",
                        "text": inner,
                        "marks": [ { "type": "link", "attrs": { "href": href } } ]
                    }));
                }
                index += close + link_end + 4;
                continue;
            }
        }

        let character = rest.chars().next().expect("non-empty rest");
        plain.push(character);
        index += character.len_utf8();
    }

    push_plain(&mut nodes, &mut plain);
    nodes
}

fn push_plain(nodes: &mut Vec<Value>, plain: &mut String) {
    if plain.is_empty() {
        return;
    }
    nodes.push(json!({ "type": "text", "text": plain.clone() }));
    plain.clear();
}

fn trim_trailing_whitespace(nodes: &mut [Value], plain: &mut String) {
    let trimmed = plain.trim_end_matches([' ', '\t']).len();
    plain.truncate(trimmed);
    if !plain.is_empty() {
        return;
    }
    if let Some(node) = nodes.last_mut()
        && node["type"] == "text"
        && let Some(text) = node["text"].as_str()
    {
        let trimmed = text.trim_end_matches([' ', '\t']).to_string();
        node["text"] = json!(trimmed);
    }
}

pub(super) fn attribution_footer_block() -> DraftBlockInput {
    let id = uuid::Uuid::new_v4().to_string();
    DraftBlockInput {
        id: id.clone(),
        block_type: "paragraph".to_string(),
        content: json!({
            "type": "paragraph",
            "attrs": {
                "blockId": id,
                "origin": "ai",
                "sources": [],
                "provenanceLocked": true,
                "attributionFooter": true
            },
            "content": [ { "type": "text", "text": provenance::attribution_footer(0) } ]
        }),
        origin: "ai".to_string(),
        provenance_locked: true,
        sources: Vec::new(),
    }
}

fn block_attrs(sources: &[i64]) -> Value {
    json!({
        "blockId": uuid::Uuid::new_v4().to_string(),
        "origin": "ai",
        "sources": sources
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> HashSet<i64> {
        [1, 2].into_iter().collect()
    }

    #[test]
    fn parses_markdown_with_citations_and_marks() {
        let markdown = "# Title\n\nFirst **bold** claim [1].\n\n- One [2]\n- Two\n\n> Quote [1]\n\n```\ncode\n```";
        let (blocks, unknown) = markdown_to_blocks(markdown, &valid());

        assert!(unknown.is_empty());
        assert_eq!(blocks[0].block_type, "heading");
        assert_eq!(blocks[1].block_type, "paragraph");
        assert_eq!(blocks[1].sources, vec![1]);

        let paragraph = serde_json::to_string(&blocks[1].content).unwrap();
        assert!(paragraph.contains("\"bold\""));
        assert!(!paragraph.contains("**"));

        let list = blocks
            .iter()
            .find(|block| block.block_type == "bulletList")
            .expect("list block");
        assert_eq!(list.sources, vec![2]);
        assert_eq!(list.content["content"].as_array().unwrap().len(), 2);

        assert!(blocks.iter().any(|block| block.block_type == "blockquote"));
        assert!(blocks.iter().any(|block| block.block_type == "codeBlock"));
    }

    #[test]
    fn drops_unknown_citations() {
        let (blocks, unknown) = markdown_to_blocks("A claim [9].", &valid());
        assert_eq!(unknown, vec![9]);
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].sources.is_empty());
    }

    #[test]
    fn citations_do_not_leave_spaces_before_punctuation() {
        let (blocks, unknown) = markdown_to_blocks(
            "First sentence [1]. Second claim [2], and **third** [1]!",
            &valid(),
        );
        assert!(unknown.is_empty());
        let text: String = blocks[0].content["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|node| node["text"].as_str())
            .collect();
        assert_eq!(text, "First sentence. Second claim, and third!");
        assert_eq!(blocks[0].sources, vec![1, 2]);
    }

    #[test]
    fn citations_keep_word_spacing_mid_sentence() {
        let (blocks, _) = markdown_to_blocks("A claim [1] is true.", &valid());
        let text: String = blocks[0].content["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|node| node["text"].as_str())
            .collect();
        assert_eq!(text, "A claim is true.");
    }

    #[test]
    fn parses_links() {
        let (blocks, _) = markdown_to_blocks("[site](https://example.com)", &valid());
        let content = serde_json::to_string(&blocks[0].content).unwrap();
        assert!(content.contains("https://example.com"));
    }
}
