use serde_json::Value;

/// Render a list of top-level ProseMirror/Tiptap nodes as Markdown.
pub fn to_markdown(blocks: &[Value]) -> String {
    let mut output = render_blocks(blocks).trim_end().to_string();
    output.push('\n');
    output
}

/// Render blocks separated by blank lines, leaving out empty ones.
fn render_blocks(blocks: &[Value]) -> String {
    blocks
        .iter()
        .map(render_block)
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn render_block(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "heading" => {
            let level = node["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6) as usize;
            format!("{} {}", "#".repeat(level), render_inline_children(node))
        }
        "bulletList" => render_list(node, false),
        "orderedList" => render_list(node, true),
        "blockquote" => prefix_lines(&render_blocks(children(node)), "> ", "> "),
        "codeBlock" => {
            let text = plain_text(node);
            // The fence must be longer than any run of backticks in the code.
            let longest = text
                .split(|character| character != '`')
                .map(str::len)
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(3.max(longest + 1));
            format!("{fence}\n{text}\n{fence}")
        }
        "horizontalRule" => "---".to_string(),
        _ => render_inline_children(node),
    }
}

fn render_list(node: &Value, ordered: bool) -> String {
    let start = node["attrs"]["start"].as_u64().unwrap_or(1);
    let mut output = Vec::new();

    for (number, item) in (start..).zip(children(node)) {
        let marker = if ordered {
            format!("{number}. ")
        } else {
            "- ".to_string()
        };

        // "Text" followed by a nested list reads as one item without a blank line.
        let inner = match children(item) {
            [first, list]
                if first["type"] == "paragraph"
                    && matches!(list["type"].as_str(), Some("bulletList" | "orderedList"))
                    && list["attrs"]["start"].as_u64().unwrap_or(1) == 1 =>
            {
                format!("{}\n{}", render_block(first), render_block(list))
            }
            blocks => render_blocks(blocks),
        };

        if !inner.trim().is_empty() {
            let indent = " ".repeat(marker.len());
            output.push(prefix_lines(inner.trim_end(), &marker, &indent));
        }
    }

    output.join("\n")
}

/// Put `first` before the first line and `rest` before the others, without
/// leaving trailing spaces on blank lines.
fn prefix_lines(text: &str, first: &str, rest: &str) -> String {
    text.split('\n')
        .enumerate()
        .map(|(index, line)| {
            let prefix = if index == 0 { first } else { rest };
            if line.is_empty() {
                prefix.trim_end().to_string()
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn children(node: &Value) -> &[Value] {
    node["content"].as_array().map_or(&[], Vec::as_slice)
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

    fn text(value: &str) -> Value {
        json!({ "type": "text", "text": value })
    }

    fn paragraph(value: &str) -> Value {
        json!({ "type": "paragraph", "content": [text(value)] })
    }

    #[test]
    fn keeps_paragraphs_apart_inside_lists_and_quotes() {
        let blocks = [
            json!({ "type": "blockquote", "content": [paragraph("One"), paragraph("Two")] }),
            json!({ "type": "orderedList", "content": [
                { "type": "listItem", "content": [
                    paragraph("First"),
                    paragraph("continued"),
                    { "type": "bulletList", "content": [
                        { "type": "listItem", "content": [paragraph("Nested")] }
                    ]}
                ]}
            ]}),
        ];
        assert_eq!(
            to_markdown(&blocks),
            "> One\n>\n> Two\n\n1. First\n\n   continued\n\n   - Nested\n"
        );
    }

    #[test]
    fn keeps_code_inside_its_block() {
        let code = |value: &str| json!({ "type": "codeBlock", "content": [text(value)] });
        assert_eq!(to_markdown(&[code("a\n```\nb")]), "````\na\n```\nb\n````\n");
        let list = json!({ "type": "bulletList", "content": [
            { "type": "listItem", "content": [paragraph("Run"), code("x\n  y")] }
        ]});
        assert_eq!(to_markdown(&[list]), "- Run\n\n  ```\n  x\n    y\n  ```\n");
    }

    #[test]
    fn renders_inline_marks_breaks_and_rules() {
        let marked =
            |kind: &str| json!({ "type": "text", "text": kind, "marks": [{ "type": kind }] });
        let blocks = [
            json!({ "type": "paragraph", "content": [
                marked("italic"), text(" "), marked("strike"), text(" "), marked("code"),
                { "type": "hardBreak" },
                { "type": "text", "text": "site", "marks": [
                    { "type": "link", "attrs": { "href": "https://example.com" } }
                ]}
            ]}),
            json!({ "type": "horizontalRule" }),
        ];
        assert_eq!(
            to_markdown(&blocks),
            "*italic* ~~strike~~ `code`  \n[site](https://example.com)\n\n---\n"
        );
    }

    #[test]
    fn keeps_nested_lists_attached_and_the_first_number() {
        let item = |content: Value| json!({ "type": "listItem", "content": content });
        let nested = json!({ "type": "bulletList", "content": [item(json!([paragraph("Sub")]))] });
        let list = json!({
            "type": "orderedList",
            "attrs": { "start": 9 },
            "content": [item(json!([paragraph("Nine"), nested])), item(json!([paragraph("Ten")]))]
        });
        assert_eq!(to_markdown(&[list]), "9. Nine\n   - Sub\n10. Ten\n");
    }
}
