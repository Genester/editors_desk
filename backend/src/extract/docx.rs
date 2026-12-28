use std::{fs::File, io::Read, path::Path};

use anyhow::{Context, Result, bail};
use quick_xml::{Reader, events::Event};

use super::{Extracted, cleanup::normalize};

pub(super) fn extract_docx(path: &Path, max_unpacked: usize) -> Result<Extracted> {
    let file = File::open(path).context("failed to open DOCX")?;
    let mut archive = zip::ZipArchive::new(file).context("invalid DOCX archive")?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .context("DOCX is missing word/document.xml")?
        // Count the bytes: the size stated in the archive can be wrong.
        .take(max_unpacked as u64 + 1)
        .read_to_string(&mut xml)
        .context("failed to read DOCX document.xml")?;
    if xml.len() > max_unpacked {
        bail!("DOCX is too large once unpacked");
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{SourceKind, extract};
    use std::io::Write;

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

    #[test]
    fn docx_that_unpacks_too_far_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.docx");
        let mut archive = zip::ZipWriter::new(File::create(&path).unwrap());
        archive
            .start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
        let xml = format!("<w:p><w:t>{}</w:t></w:p>", "a".repeat(100_000));
        archive.write_all(xml.as_bytes()).unwrap();
        archive.finish().unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() < 2_000);

        assert!(extract_docx(&path, xml.len()).is_ok());
        let error = extract_docx(&path, xml.len() - 1).err().unwrap();
        assert!(error.to_string().contains("once unpacked"), "{error}");
    }
}
