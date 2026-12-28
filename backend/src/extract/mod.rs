mod cleanup;
mod docx;
mod pdf;

use std::path::Path;

use anyhow::{Context, Result, bail};

use cleanup::normalize;
pub use cleanup::normalize_ocr;
use docx::extract_docx;
use pdf::extract_pdf;

/// How far one compressed part of an upload may expand. Real documents stay far
/// below this; a small crafted file could otherwise fill the memory.
const MAX_UNPACKED_BYTES: usize = 64 * 1024 * 1024;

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
        SourceKind::Docx => extract_docx(path, MAX_UNPACKED_BYTES),
        SourceKind::Pdf => extract_pdf(path, max_pdf_pages, MAX_UNPACKED_BYTES),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};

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
}
