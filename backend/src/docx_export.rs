use std::io::Cursor;

use docx_rs::{BreakType, Docx, Paragraph, Run, RunFonts};
use serde_json::Value;

use crate::error::AppError;

/// Extra indent for each nested list, in twentieths of a point.
const LIST_INDENT: i32 = 360;

/// Render draft blocks as a DOCX document, optionally with a sources appendix.
pub fn to_docx(blocks: &[Value], sources: &[(i64, String)]) -> Result<Vec<u8>, AppError> {
    let mut document = Docx::new();

    let mut paragraphs = Vec::new();
    for block in blocks {
        collect_paragraphs(block, "", 0, &mut paragraphs);
    }
    for paragraph in paragraphs {
        document = document.add_paragraph(paragraph);
    }

    if !sources.is_empty() {
        document = document.add_paragraph(
            Paragraph::new()
                .style("Heading2")
                .add_run(Run::new().add_text("Sources").bold()),
        );
        for (seq_no, name) in sources {
            document = document.add_paragraph(
                Paragraph::new().add_run(Run::new().add_text(format!("[{seq_no}] {name}"))),
            );
        }
    }

    let mut cursor = Cursor::new(Vec::new());
    document
        .build()
        .pack(&mut cursor)
        .map_err(|error| AppError::Internal(format!("failed to build DOCX: {error}")))?;

    Ok(cursor.into_inner())
}

/// `marker` is the list marker that belongs in front of the node's first line.
fn collect_paragraphs(node: &Value, marker: &str, indent: i32, output: &mut Vec<Paragraph>) {
    let block_type = node["type"].as_str().unwrap_or_default();
    let mut paragraph = Paragraph::new();
    if indent > 0 {
        paragraph = paragraph.indent(Some(indent), None, None, None);
    }
    if !marker.is_empty() {
        paragraph = paragraph.add_run(Run::new().add_text(marker));
    }

    match block_type {
        "heading" => {
            let level = node["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6);
            output.push(add_inline(
                paragraph.style(&format!("Heading{level}")),
                node,
            ));
        }
        "bulletList" | "orderedList" => {
            let start = node["attrs"]["start"].as_u64().unwrap_or(1);
            for (number, item) in (start..).zip(node["content"].as_array().into_iter().flatten()) {
                let mut marker = if block_type == "orderedList" {
                    format!("{marker}{number}. ")
                } else {
                    format!("{marker}• ")
                };
                for child in item["content"].as_array().into_iter().flatten() {
                    let nested =
                        matches!(child["type"].as_str(), Some("bulletList" | "orderedList"));
                    let indent = if nested { indent + LIST_INDENT } else { indent };
                    collect_paragraphs(child, &marker, indent, output);
                    marker.clear();
                }
            }
        }
        "blockquote" => {
            let mut marker = marker;
            for child in node["content"].as_array().into_iter().flatten() {
                collect_paragraphs(child, marker, indent, output);
                marker = "";
            }
        }
        "codeBlock" => {
            let run = add_lines(Run::new(), &plain_text(node));
            output.push(paragraph.add_run(run.fonts(RunFonts::new().ascii("Courier New"))));
        }
        "horizontalRule" => output.push(paragraph.add_run(Run::new().add_text("———"))),
        _ => output.push(add_inline(paragraph, node)),
    }
}

/// Word ignores newlines inside text, so each one becomes a line break.
fn add_lines(mut run: Run, text: &str) -> Run {
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            run = run.add_break(BreakType::TextWrapping);
        }
        run = run.add_text(line);
    }
    run
}

fn add_inline(mut paragraph: Paragraph, node: &Value) -> Paragraph {
    for child in node["content"].as_array().into_iter().flatten() {
        match child["type"].as_str().unwrap_or_default() {
            "text" => {
                let mut run = Run::new().add_text(child["text"].as_str().unwrap_or_default());
                let mut link = None;
                for mark in child["marks"].as_array().into_iter().flatten() {
                    match mark["type"].as_str().unwrap_or_default() {
                        "bold" => run = run.bold(),
                        "italic" => run = run.italic(),
                        "strike" => run = run.strike(),
                        "code" => run = run.fonts(RunFonts::new().ascii("Courier New")),
                        "link" => link = mark["attrs"]["href"].as_str(),
                        _ => {}
                    }
                }
                paragraph = paragraph.add_run(run);
                if let Some(href) = link {
                    paragraph = paragraph.add_run(Run::new().add_text(format!(" ({href})")));
                }
            }
            "hardBreak" => {
                paragraph = paragraph.add_run(Run::new().add_break(BreakType::TextWrapping));
            }
            _ => paragraph = add_inline(paragraph, child),
        }
    }

    paragraph
}

/// Text of a node, with hard breaks as newlines.
fn plain_text(node: &Value) -> String {
    match node["type"].as_str().unwrap_or_default() {
        "text" => node["text"].as_str().unwrap_or_default().to_string(),
        "hardBreak" => "\n".to_string(),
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
    fn builds_a_docx_with_heading_and_paragraph() {
        let blocks = vec![
            json!({
                "type": "heading",
                "attrs": { "level": 1 },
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

        let bytes = to_docx(&blocks, &[]).unwrap();
        assert!(bytes.starts_with(b"PK"));

        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("word/document.xml").unwrap(), &mut xml)
            .unwrap();
        assert!(xml.contains("Title"));
        assert!(xml.contains("world"));
    }

    fn text(value: &str) -> Value {
        json!({ "type": "text", "text": value })
    }

    fn paragraph(value: &str) -> Value {
        json!({ "type": "paragraph", "content": [text(value)] })
    }

    fn exported_text(blocks: &[Value], sources: &[(i64, String)]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("draft.docx");
        std::fs::write(&path, to_docx(blocks, sources).unwrap()).unwrap();
        crate::extract::extract(crate::extract::SourceKind::Docx, &path, 1)
            .unwrap()
            .text
    }

    #[test]
    fn exports_every_block_type() {
        let item = |content: Value| json!({ "type": "listItem", "content": content });
        let exported = exported_text(
            &[
                json!({ "type": "bulletList", "content": [item(json!([paragraph("Bullet")]))] }),
                json!({ "type": "orderedList", "attrs": { "start": 3 }, "content": [
                    item(json!([paragraph("First")])),
                    item(json!([
                        paragraph("Second"),
                        paragraph("continued"),
                        { "type": "bulletList", "content": [item(json!([paragraph("Nested")]))] }
                    ]))
                ]}),
                json!({ "type": "blockquote", "content": [paragraph("Quoted")] }),
                json!({ "type": "codeBlock", "content": [text("if x:\n    y = 1")] }),
                json!({ "type": "horizontalRule" }),
                json!({ "type": "paragraph", "content": [
                    { "type": "text", "text": "link", "marks": [
                        { "type": "link", "attrs": { "href": "https://example.com" } }
                    ]},
                    { "type": "hardBreak" },
                    text("after")
                ]}),
            ],
            &[(1, "notes.txt".to_string())],
        );
        assert_eq!(
            exported,
            "• Bullet\n3. First\n4. Second\ncontinued\n• Nested\nQuoted\n\
             if x:\n    y = 1\n———\nlink (https://example.com)\nafter\nSources\n[1] notes.txt"
        );
    }
}
