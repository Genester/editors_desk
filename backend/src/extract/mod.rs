use std::fs::File;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};
use quick_xml::{Reader, events::Event};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Text,
    Markdown,
    Docx,
    Pdf,
    Image,
    Audio,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::Text => "text",
            SourceKind::Markdown => "markdown",
            SourceKind::Docx => "docx",
            SourceKind::Pdf => "pdf",
            SourceKind::Image => "image",
            SourceKind::Audio => "audio",
        }
    }

    pub fn from_storage_str(value: &str) -> Option<Self> {
        match value {
            "text" => Some(SourceKind::Text),
            "markdown" => Some(SourceKind::Markdown),
            "docx" => Some(SourceKind::Docx),
            "pdf" => Some(SourceKind::Pdf),
            "image" => Some(SourceKind::Image),
            "audio" => Some(SourceKind::Audio),
            _ => None,
        }
    }

    pub fn from_filename(name: &str) -> Option<Self> {
        let extension = Path::new(name)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())?;

        match extension.as_str() {
            "txt" => Some(SourceKind::Text),
            "md" | "markdown" => Some(SourceKind::Markdown),
            "docx" => Some(SourceKind::Docx),
            "pdf" => Some(SourceKind::Pdf),
            "png" | "jpg" | "jpeg" | "webp" => Some(SourceKind::Image),
            "mp3" | "m4a" | "wav" | "ogg" | "flac" => Some(SourceKind::Audio),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            SourceKind::Text => "txt",
            SourceKind::Markdown => "md",
            SourceKind::Docx => "docx",
            SourceKind::Pdf => "pdf",
            SourceKind::Image => "png",
            SourceKind::Audio => "mp3",
        }
    }

    pub fn default_mime(self) -> &'static str {
        match self {
            SourceKind::Text => "text/plain",
            SourceKind::Markdown => "text/markdown",
            SourceKind::Docx => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            }
            SourceKind::Pdf => "application/pdf",
            SourceKind::Image => "image/png",
            SourceKind::Audio => "audio/mpeg",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExtractedSegment {
    pub seq: i64,
    pub start_ms: Option<i64>,
    pub end_ms: Option<i64>,
    pub text: String,
    pub page_no: Option<i64>,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Extracted {
    pub text: String,
    pub method: &'static str,
    pub model: Option<String>,
    pub page_count: Option<i64>,
    pub segments: Vec<ExtractedSegment>,
}

/// Synchronous extraction; call from `spawn_blocking` for large files.
pub fn extract(kind: SourceKind, path: &Path, max_pdf_pages: u32) -> Result<Extracted> {
    match kind {
        SourceKind::Text | SourceKind::Markdown => extract_text(path, kind),
        SourceKind::Docx => extract_docx(path),
        SourceKind::Pdf => extract_pdf(path, max_pdf_pages),
        SourceKind::Image => bail!("image OCR is not implemented yet"),
        SourceKind::Audio => bail!("audio transcription is not implemented yet"),
    }
}

fn extract_text(path: &Path, kind: SourceKind) -> Result<Extracted> {
    let bytes = std::fs::read(path).context("failed to read text file")?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    let text = normalize(&text);
    if text.is_empty() {
        bail!("no text found in file");
    }
    Ok(Extracted {
        text,
        method: if kind == SourceKind::Markdown {
            "markdown"
        } else {
            "text"
        },
        model: None,
        page_count: None,
        segments: Vec::new(),
    })
}

fn extract_docx(path: &Path) -> Result<Extracted> {
    let file = File::open(path).context("failed to open DOCX")?;
    let mut archive = zip::ZipArchive::new(file).context("invalid DOCX archive")?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .context("DOCX is missing word/document.xml")?
        .read_to_string(&mut xml)
        .context("failed to read DOCX document.xml")?;

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);

    let mut text = String::new();
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                if event.name().as_ref() == "w:t" {
                    in_text = true;
                }
            }
            Ok(Event::End(event)) => match event.name().as_ref() {
                "w:t" => in_text = false,
                "w:p" => text.push('\n'),
                "w:tab" => text.push('\t'),
                "w:br" => text.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(event)) => match event.name().as_ref() {
                "w:tab" => text.push('\t'),
                "w:br" => text.push('\n'),
                _ => {}
            },
            Ok(Event::Text(event)) if in_text => {
                let value = quick_xml::escape::unescape(event.as_ref())
                    .map_err(|error| anyhow::anyhow!("invalid DOCX text encoding: {error}"))?;
                text.push_str(&value);
            }
            // The reader reports `&amp;` and `&#8364;` apart from the text around them.
            Ok(Event::GeneralRef(event)) if in_text => {
                let entity = format!("&{};", &*event);
                let value = quick_xml::escape::unescape(&entity)
                    .map_err(|error| anyhow::anyhow!("invalid DOCX text encoding: {error}"))?;
                text.push_str(&value);
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(anyhow::anyhow!("invalid DOCX XML: {error}")),
            _ => {}
        }
    }

    let text = normalize(&text);
    if text.is_empty() {
        bail!("no text found in DOCX");
    }

    Ok(Extracted {
        text,
        method: "docx",
        model: None,
        page_count: None,
        segments: Vec::new(),
    })
}

fn extract_pdf(path: &Path, max_pdf_pages: u32) -> Result<Extracted> {
    let document = lopdf::Document::load(path).context("invalid PDF")?;
    let page_count = document.get_pages().len() as i64;

    if page_count > i64::from(max_pdf_pages) {
        bail!("PDF has {page_count} pages, limit is {max_pdf_pages}");
    }

    let text = pdf_extract::extract_text(path).context("failed to extract PDF text")?;
    let text = normalize(&text);
    if text.is_empty() {
        bail!("no text layer found in PDF; scanned PDFs need OCR");
    }

    Ok(Extracted {
        text,
        method: "pdf",
        model: None,
        page_count: Some(page_count),
        segments: Vec::new(),
    })
}

/// Clean up common OCR artifacts such as spaces before punctuation and lines
/// that start with punctuation that belongs to the previous line.
pub fn normalize_ocr(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let line = remove_space_before_punctuation(raw_line.trim_end());
        let trimmed = line.trim_start();
        if trimmed
            .chars()
            .next()
            .is_some_and(|character| matches!(character, '.' | ',' | ';' | ':' | '!' | '?'))
            && let Some(previous) = lines.last_mut()
            && !previous.trim().is_empty()
        {
            previous.push_str(trimmed);
            continue;
        }
        lines.push(line);
    }

    normalize(&lines.join("\n"))
}

fn remove_space_before_punctuation(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    for character in line.chars() {
        if matches!(character, '.' | ',' | ';' | ':' | '!' | '?') {
            while result.ends_with(' ') || result.ends_with('\t') {
                result.pop();
            }
        }
        result.push(character);
    }
    result
}

fn normalize(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut result = String::with_capacity(text.len());
    let mut blank_lines = 0;

    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank_lines += 1;
            if blank_lines > 1 {
                continue;
            }
        } else {
            blank_lines = 0;
        }
        result.push_str(line);
        result.push('\n');
    }

    result.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn text_extraction_normalizes_blank_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        let mut file = File::create(&path).unwrap();
        write!(file, "first\r\n\r\n\r\nsecond\r\n").unwrap();

        let extracted = extract(SourceKind::Text, &path, 300).unwrap();
        assert_eq!(extracted.text, "first\n\nsecond");
        assert_eq!(extracted.method, "text");
    }

    #[test]
    fn rejects_empty_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.txt");
        std::fs::write(&path, "   \n\n").unwrap();

        assert!(extract(SourceKind::Text, &path, 300).is_err());
    }

    #[test]
    fn filename_detection() {
        assert_eq!(SourceKind::from_filename("a.TXT"), Some(SourceKind::Text));
        assert_eq!(SourceKind::from_filename("a.docx"), Some(SourceKind::Docx));
        assert_eq!(SourceKind::from_filename("a.exe"), None);
    }

    #[test]
    fn ocr_normalization_fixes_spaces_before_punctuation() {
        let text = "First line .\nSecond line!\n\n\nThird line ?";
        assert_eq!(
            normalize_ocr(text),
            "First line.\nSecond line!\n\nThird line?"
        );

        let wrapped = "First line\n.\nSecond line";
        assert_eq!(normalize_ocr(wrapped), "First line.\nSecond line");
    }

    #[test]
    fn docx_extraction_keeps_paragraphs() {
        use zip::write::SimpleFileOptions;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.docx");
        let file = File::create(&path).unwrap();
        let mut archive = zip::ZipWriter::new(file);

        archive
            .start_file("word/document.xml", SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(
                br#"<?xml version="1.0"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body>
                    <w:p><w:r><w:t>Hello</w:t></w:r></w:p>
                    <w:p><w:r><w:t>World</w:t></w:r></w:p>
                  </w:body>
                </w:document>"#,
            )
            .unwrap();
        archive.finish().unwrap();

        let extracted = extract(SourceKind::Docx, &path, 300).unwrap();
        assert_eq!(extracted.text, "Hello\nWorld");
        assert_eq!(extracted.method, "docx");
    }

    fn docx_text(body: &str) -> Result<Extracted> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.docx");
        let mut archive = zip::ZipWriter::new(File::create(&path).unwrap());
        archive
            .start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        write!(archive, "<w:document><w:body>{body}</w:body></w:document>").unwrap();
        archive.finish().unwrap();
        extract(SourceKind::Docx, &path, 300)
    }

    #[test]
    fn docx_extraction_keeps_special_characters_tabs_and_breaks() {
        let extracted = docx_text(
            "<w:p><w:r><w:t>R&amp;D &lt;5 &#8364; caf&#xE9;</w:t></w:r></w:p>\
             <w:p><w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/><w:t>c</w:t></w:r></w:p>",
        )
        .unwrap();
        assert_eq!(extracted.text, "R&D <5 € café\na\tb\nc");
    }

    #[test]
    fn docx_without_text_or_valid_contents_is_rejected() {
        assert!(docx_text("<w:p></w:p>").is_err());
        assert!(docx_text("<w:p><w:r></w:p>").is_err());

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fake.docx");
        std::fs::write(&path, "PK but not an archive").unwrap();
        assert!(extract(SourceKind::Docx, &path, 300).is_err());
    }

    fn pdf_file(blocks: &[serde_json::Value]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.pdf");
        std::fs::write(
            &path,
            crate::pdf_export::to_pdf("Test", blocks, &[]).unwrap(),
        )
        .unwrap();
        (dir, path)
    }

    #[test]
    fn pdf_extraction_reads_text_and_enforces_the_page_limit() {
        let blocks: Vec<_> = (0..120)
            .map(|index| {
                serde_json::json!({
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": format!("Paragraph {index}.") }]
                })
            })
            .collect();
        let (_dir, path) = pdf_file(&blocks);

        let extracted = extract(SourceKind::Pdf, &path, 300).unwrap();
        assert_eq!(extracted.method, "pdf");
        assert!(extracted.page_count.unwrap() > 1);
        assert!(extracted.text.contains("Paragraph 0."));
        assert!(extracted.text.contains("Paragraph 119."));

        let error = extract(SourceKind::Pdf, &path, 1).err().unwrap();
        assert!(error.to_string().contains("limit is 1"), "{error}");
    }

    #[test]
    fn pdf_without_text_or_valid_contents_is_rejected() {
        let (_dir, path) = pdf_file(&[]);
        let error = extract(SourceKind::Pdf, &path, 300).err().unwrap();
        assert!(error.to_string().contains("need OCR"), "{error}");

        std::fs::write(&path, "%PDF-1.7 truncated").unwrap();
        assert!(extract(SourceKind::Pdf, &path, 300).is_err());
    }
}
