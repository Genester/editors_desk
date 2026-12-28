use std::path::Path;

use anyhow::{Context, Result, bail};

use super::{Extracted, cleanup::normalize};

pub(super) fn extract_pdf(
    path: &Path,
    max_pdf_pages: u32,
    max_unpacked: usize,
) -> Result<Extracted> {
    let document = lopdf::Document::load(path).context("invalid PDF")?;
    let page_count = document.get_pages().len() as i64;

    if page_count > i64::from(max_pdf_pages) {
        bail!("PDF has {page_count} pages, limit is {max_pdf_pages}");
    }

    check_unpacked_size(&document, max_unpacked)?;
    drop(document);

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

/// `pdf_extract` unpacks pages, fonts and forms without a limit, so try them
/// here first. Other errors are left for it to report.
fn check_unpacked_size(document: &lopdf::Document, max_unpacked: usize) -> Result<()> {
    let too_large = |result: lopdf::Result<Vec<u8>>| {
        matches!(
            result,
            Err(lopdf::Error::Decompress(
                lopdf::DecompressError::MemoryLimitExceeded { .. }
                    | lopdf::DecompressError::TooManyFilters { .. }
            ))
        )
    };

    for object in document.objects.values() {
        // Images are never unpacked, and scans can be large.
        if let lopdf::Object::Stream(stream) = object
            && !stream
                .dict
                .get(b"Subtype")
                .and_then(lopdf::Object::as_name)
                .is_ok_and(|name| name == b"Image")
            && too_large(stream.decompressed_content_with_limit(max_unpacked))
        {
            bail!("PDF is too large once unpacked");
        }
    }
    // A page can be made of many streams, or repeat the same one.
    for page in document.page_iter() {
        if too_large(document.get_page_content_with_limit(page, max_unpacked)) {
            bail!("PDF is too large once unpacked");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{SourceKind, extract};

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

    #[test]
    fn pdf_that_unpacks_too_far_is_rejected() {
        use lopdf::{Document, Object, Stream, dictionary};

        // `repeat` lists the same page content several times.
        let write = |repeat: usize| {
            let mut document = Document::with_version("1.5");
            let mut stream = Stream::new(dictionary! {}, " ".repeat(100_000).into_bytes());
            stream.compress().unwrap();
            let content = document.add_object(stream);
            let pages = document.new_object_id();
            let page = document.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages,
                "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
                "Contents" => vec![Object::Reference(content); repeat],
            });
            document.set_object(
                pages,
                dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
            );
            let catalog =
                document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
            document.trailer.set("Root", catalog);
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("notes.pdf");
            document.save(&path).unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() < 2_000);
            (dir, path)
        };
        let error = |repeat: usize, limit: usize| {
            let (_dir, path) = write(repeat);
            extract_pdf(&path, 300, limit).err().unwrap().to_string()
        };

        assert!(error(1, 99_999).contains("once unpacked"));
        assert!(error(3, 200_000).contains("once unpacked"));
        // Within the limit it is read as usual; this page just has no text.
        assert!(error(3, 400_000).contains("need OCR"));
    }
}
