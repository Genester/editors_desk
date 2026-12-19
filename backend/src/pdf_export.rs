use printpdf::{
    BuiltinFont, Color, Mm, Op, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions, Pt, Rgb,
    TextItem, TextMatrix,
};
use serde_json::Value;

use crate::error::AppError;

const PAGE_WIDTH: f32 = 210.0;
const PAGE_HEIGHT: f32 = 297.0;
const MARGIN: f32 = 20.0;
const PT_TO_MM: f32 = 0.352778;

#[derive(Clone)]
struct Line {
    text: String,
    size: f32,
    bold: bool,
    mono: bool,
    indent: f32,
    space_before: f32,
}

/// Render draft blocks as a paginated PDF using built-in Helvetica/Courier fonts.
pub fn to_pdf(
    title: &str,
    blocks: &[Value],
    sources: &[(i64, String)],
) -> Result<Vec<u8>, AppError> {
    let mut lines = Vec::new();
    for block in blocks {
        collect_lines(block, &mut lines);
    }

    if !sources.is_empty() {
        lines.push(Line {
            text: "Sources".to_string(),
            size: 14.0,
            bold: true,
            mono: false,
            indent: 0.0,
            space_before: 12.0,
        });
        for (seq_no, name) in sources {
            lines.push(Line {
                text: format!("[{seq_no}] {name}"),
                size: 10.5,
                bold: false,
                mono: false,
                indent: 0.0,
                space_before: 2.0,
            });
        }
    }

    let wrapped: Vec<Line> = lines.iter().flat_map(wrap).collect();

    let mut pages = Vec::new();
    let mut ops = Vec::new();
    let mut y = PAGE_HEIGHT - MARGIN;
    start_page(&mut ops);

    for line in wrapped {
        let line_height = line.size * 1.35 * PT_TO_MM;
        y -= line.space_before;

        if y - line_height < MARGIN {
            ops.push(Op::EndTextSection);
            ops.push(Op::RestoreGraphicsState);
            pages.push(PdfPage::new(Mm(PAGE_WIDTH), Mm(PAGE_HEIGHT), ops));
            ops = Vec::new();
            start_page(&mut ops);
            y = PAGE_HEIGHT - MARGIN;
        }

        let font = if line.mono {
            BuiltinFont::Courier
        } else if line.bold {
            BuiltinFont::HelveticaBold
        } else {
            BuiltinFont::Helvetica
        };

        ops.push(Op::SetFont {
            font: PdfFontHandle::Builtin(font),
            size: Pt(line.size),
        });
        ops.push(Op::SetTextMatrix {
            matrix: TextMatrix::Translate(Mm(MARGIN + line.indent).into(), Mm(y).into()),
        });
        ops.push(Op::ShowText {
            items: vec![TextItem::Text(sanitize(&line.text))],
        });

        y -= line_height;
    }

    ops.push(Op::EndTextSection);
    ops.push(Op::RestoreGraphicsState);
    pages.push(PdfPage::new(Mm(PAGE_WIDTH), Mm(PAGE_HEIGHT), ops));

    let mut document = PdfDocument::new(title);
    Ok(document
        .with_pages(pages)
        .save(&PdfSaveOptions::default(), &mut Vec::new()))
}

fn start_page(ops: &mut Vec<Op>) {
    ops.push(Op::SaveGraphicsState);
    ops.push(Op::StartTextSection);
    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            icc_profile: None,
        }),
    });
}

fn collect_lines(node: &Value, lines: &mut Vec<Line>) {
    let block_type = node["type"].as_str().unwrap_or_default();

    match block_type {
        "heading" => {
            let level = node["attrs"]["level"].as_u64().unwrap_or(1);
            let size = match level {
                1 => 18.0,
                2 => 15.0,
                _ => 12.5,
            };
            lines.push(Line {
                text: plain_text(node),
                size,
                bold: true,
                mono: false,
                indent: 0.0,
                space_before: 8.0,
            });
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
                    lines.push(Line {
                        text: format!("{marker}{}", plain_text(item)),
                        size: 10.5,
                        bold: false,
                        mono: false,
                        indent: 4.0,
                        space_before: 2.0,
                    });
                }
            }
        }
        "blockquote" => {
            if let Some(children) = node["content"].as_array() {
                for child in children {
                    lines.push(Line {
                        text: plain_text(child),
                        size: 10.5,
                        bold: false,
                        mono: false,
                        indent: 6.0,
                        space_before: 4.0,
                    });
                }
            }
        }
        "codeBlock" => {
            lines.push(Line {
                text: plain_text(node),
                size: 9.0,
                bold: false,
                mono: true,
                indent: 0.0,
                space_before: 4.0,
            });
        }
        "horizontalRule" => {
            lines.push(Line {
                text: "———".to_string(),
                size: 10.5,
                bold: false,
                mono: false,
                indent: 0.0,
                space_before: 4.0,
            });
        }
        _ => {
            lines.push(Line {
                text: plain_text(node),
                size: 10.5,
                bold: false,
                mono: false,
                indent: 0.0,
                space_before: 4.0,
            });
        }
    }
}

fn wrap(line: &Line) -> Vec<Line> {
    let available_mm = PAGE_WIDTH - 2.0 * MARGIN - line.indent;
    let max_chars = (available_mm / (0.5 * line.size * PT_TO_MM))
        .floor()
        .max(20.0) as usize;

    let mut texts = Vec::new();
    let mut current = String::new();

    for word in line.text.split_whitespace() {
        if current.is_empty() {
            current = word.to_string();
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            texts.push(std::mem::take(&mut current));
            current = word.to_string();
        }

        while current.chars().count() > max_chars {
            let head: String = current.chars().take(max_chars).collect();
            texts.push(head);
            current = current.chars().skip(max_chars).collect();
        }
    }

    if !current.is_empty() {
        texts.push(current);
    }
    if texts.is_empty() {
        texts.push(String::new());
    }

    let mut first = true;
    texts
        .into_iter()
        .map(|text| {
            let space_before = if first {
                first = false;
                line.space_before
            } else {
                0.0
            };
            Line {
                text,
                space_before,
                ..line.clone()
            }
        })
        .collect()
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2026}' => '.',
            '\u{2022}' => '-',
            '\u{00A0}' => ' ',
            '\n' | '\r' => ' ',
            other if (other as u32) <= 0xFF => other,
            _ => '?',
        })
        .collect()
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
    fn builds_a_pdf() {
        let blocks = vec![
            json!({
                "type": "heading",
                "attrs": { "level": 1 },
                "content": [ { "type": "text", "text": "Title" } ]
            }),
            json!({
                "type": "paragraph",
                "content": [ { "type": "text", "text": "Hello world." } ]
            }),
        ];

        let bytes = to_pdf("Test", &blocks, &[(1, "notes.txt".to_string())]).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        assert!(bytes.len() > 500);

        let text = pdf_extract::extract_text_from_mem(&bytes).unwrap();
        assert!(text.contains("Title"));
        assert!(text.contains("Hello world."));
        assert!(text.contains("[1] notes.txt"));
    }
}
