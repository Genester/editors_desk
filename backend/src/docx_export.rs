use std::io::Cursor;

use docx_rs::{Docx, Paragraph, Run, RunFonts};
use serde_json::Value;

use crate::error::AppError;

/// Render draft blocks as a DOCX document, optionally with a sources appendix.
pub fn to_docx(blocks: &[Value], sources: &[(i64, String)]) -> Result<Vec<u8>, AppError> {
    let mut document = Docx::new();

    for block in blocks {
        document = add_block(document, block);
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

fn add_block(mut document: Docx, node: &Value) -> Docx {
    let block_type = node["type"].as_str().unwrap_or_default();

    match block_type {
        "heading" => {
            let level = node["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6);
            let paragraph = add_inline(Paragraph::new().style(&format!("Heading{level}")), node);
            document.add_paragraph(paragraph)
        }
        "bulletList" | "orderedList" => {
            let ordered = block_type == "orderedList";
            if let Some(items) = node["content"].as_array() {
                for (index, item) in items.iter().enumerate() {
                    let marker = if ordered {
                        format!("{}. ", index + 1)
                    } else {
                        "• ".to_string()
                    };
                    let paragraph = Paragraph::new().add_run(Run::new().add_text(marker));
                    document = document.add_paragraph(add_inline(paragraph, item));
                }
            }
            document
        }
        "blockquote" => {
            if let Some(children) = node["content"].as_array() {
                for child in children {
                    document = document.add_paragraph(add_inline(Paragraph::new(), child));
                }
            }
            document
        }
        "codeBlock" => {
            let text = plain_text(node);
            document.add_paragraph(
                Paragraph::new().add_run(
                    Run::new()
                        .add_text(text)
                        .fonts(RunFonts::new().ascii("Courier New")),
                ),
            )
        }
        "horizontalRule" => {
            document.add_paragraph(Paragraph::new().add_run(Run::new().add_text("———")))
        }
        _ => document.add_paragraph(add_inline(Paragraph::new(), node)),
    }
}

fn add_inline(mut paragraph: Paragraph, node: &Value) -> Paragraph {
    let Some(children) = node["content"].as_array() else {
        return paragraph;
    };

    for child in children {
        match child["type"].as_str().unwrap_or_default() {
            "text" => {
                let mut run = Run::new().add_text(child["text"].as_str().unwrap_or_default());
                if let Some(marks) = child["marks"].as_array() {
                    for mark in marks {
                        match mark["type"].as_str().unwrap_or_default() {
                            "bold" => run = run.bold(),
                            "italic" => run = run.italic(),
                            "strike" => run = run.strike(),
                            "code" => run = run.fonts(RunFonts::new().ascii("Courier New")),
                            "link" => {
                                let href = mark["attrs"]["href"].as_str().unwrap_or_default();
                                paragraph = paragraph.add_run(run);
                                run = Run::new().add_text(format!(" ({href})"));
                            }
                            _ => {}
                        }
                    }
                }
                paragraph = paragraph.add_run(run);
            }
            "hardBreak" => {
                paragraph = paragraph.add_run(Run::new().add_text(" "));
            }
            _ => paragraph = add_inline(paragraph, child),
        }
    }

    paragraph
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
}
