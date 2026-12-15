use serde_json::Value;

/// Render a list of top-level ProseMirror/Tiptap nodes as Markdown.
pub fn to_markdown(blocks: &[Value]) -> String {
    let parts: Vec<String> = blocks
        .iter()
        .map(|block| render_block(block, ""))
        .filter(|part| !part.trim().is_empty())
        .collect();

    let mut output = parts.join("\n");
    output = output.trim_end().to_string();
    output.push('\n');
    output
}

fn render_block(node: &Value, indent: &str) -> String {
    let block_type = node["type"].as_str().unwrap_or_default();

    match block_type {
        "paragraph" => format!("{indent}{}\n", render_inline_children(node)),
        "heading" => {
            let level = node["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6) as usize;
            format!(
                "{indent}{} {}\n",
                "#".repeat(level),
                render_inline_children(node)
            )
        }
        "bulletList" => render_list(node, indent, false),
        "orderedList" => render_list(node, indent, true),
        "blockquote" => {
            let inner = render_blocks(node["content"].as_array(), indent);
            inner
                .lines()
                .map(|line| format!("{indent}> {line}\n"))
                .collect()
        }
        "codeBlock" => {
            let text = plain_text(node);
            format!("{indent}```\n{text}\n{indent}```\n")
        }
        "horizontalRule" => format!("{indent}---\n"),
        "listItem" => render_blocks(node["content"].as_array(), indent),
        _ => {
            let text = render_inline_children(node);
            if text.trim().is_empty() {
                String::new()
            } else {
                format!("{indent}{text}\n")
            }
        }
    }
}

fn render_list(node: &Value, indent: &str, ordered: bool) -> String {
    let Some(items) = node["content"].as_array() else {
        return String::new();
    };

    let child_indent = format!("{indent}  ");
    let mut output = String::new();

    for (index, item) in items.iter().enumerate() {
        let marker = if ordered {
            format!("{}. ", index + 1)
        } else {
            "- ".to_string()
        };

        let inner = render_blocks(item["content"].as_array(), &child_indent);
        let inner = inner.trim_end();

        let mut lines = inner.lines();
        if let Some(first) = lines.next() {
            let first = first.strip_prefix(&child_indent).unwrap_or(first);
            output.push_str(&format!("{indent}{marker}{first}\n"));
            for line in lines {
                output.push_str(line);
                output.push('\n');
            }
        }
    }

    output
}

fn render_blocks(blocks: Option<&Vec<Value>>, indent: &str) -> String {
    blocks
        .map(|blocks| {
            blocks
                .iter()
                .map(|block| render_block(block, indent))
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn render_inline_children(node: &Value) -> String {
    node["content"]
        .as_array()
        .map(|children| children.iter().map(render_inline).collect())
        .unwrap_or_default()
}

fn render_inline(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "text" => {
            let mut text = node["text"].as_str().unwrap_or_default().to_string();
            if let Some(marks) = node["marks"].as_array() {
                for mark in marks {
                    text = match mark["type"].as_str().unwrap_or_default() {
                        "bold" => format!("**{text}**"),
                        "italic" => format!("*{text}*"),
                        "strike" => format!("~~{text}~~"),
                        "code" => format!("`{text}`"),
                        "link" => {
                            let href = mark["attrs"]["href"].as_str().unwrap_or_default();
                            format!("[{text}]({href})")
                        }
                        _ => text,
                    };
                }
            }
            text
        }
        "hardBreak" => "  \n".to_string(),
        "image" => {
            let source = node["attrs"]["src"].as_str().unwrap_or_default();
            let alt = node["attrs"]["alt"].as_str().unwrap_or_default();
            format!("![{alt}]({source})")
        }
        _ => render_inline_children(node),
    }
}

fn plain_text(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "text" => node["text"].as_str().unwrap_or_default().to_string(),
        _ => node["content"]
            .as_array()
            .map(|children| children.iter().map(plain_text).collect())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renders_headings_paragraphs_and_marks() {
        let blocks = vec![
            json!({
                "type": "heading",
                "attrs": { "level": 2 },
                "content": [ { "type": "text", "text": "Title" } ]
            }),
            json!({
                "type": "paragraph",
                "content": [
                    { "type": "text", "text": "Hello " },
                    { "type": "text", "text": "world", "marks": [ { "type": "bold" } ] }
                ]
            }),
        ];

        let markdown = to_markdown(&blocks);
        assert_eq!(markdown, "## Title\n\nHello **world**\n");
    }

    #[test]
    fn renders_lists_and_quotes() {
        let blocks = vec![json!({
            "type": "bulletList",
            "content": [
                { "type": "listItem", "content": [
                    { "type": "paragraph", "content": [ { "type": "text", "text": "One" } ] }
                ]},
                { "type": "listItem", "content": [
                    { "type": "paragraph", "content": [ { "type": "text", "text": "Two" } ] }
                ]}
            ]
        })];

        assert_eq!(to_markdown(&blocks), "- One\n- Two\n");
    }

    #[test]
    fn renders_code_blocks() {
        let blocks = vec![json!({
            "type": "codeBlock",
            "content": [ { "type": "text", "text": "let x = 1;" } ]
        })];
        assert_eq!(to_markdown(&blocks), "```\nlet x = 1;\n```\n");
    }
}
