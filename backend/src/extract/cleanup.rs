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

pub(super) fn normalize(text: &str) -> String {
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
}
