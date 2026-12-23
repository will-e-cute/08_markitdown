use std::path::Path;

use epub::doc::EpubDoc;

use crate::error::{ConverterError, Result};

pub fn convert_epub(path: &Path) -> Result<String> {
    let mut doc = EpubDoc::new(path).map_err(|e| ConverterError::ConversionFailed {
        format: "epub".to_string(),
        message: e.to_string(),
    })?;

    let mut sections: Vec<String> = Vec::new();

    if let Some(title) = doc.get_title() {
        let title = title.trim();
        if !title.is_empty() {
            sections.push(format!("# {title}"));
        }
    }

    let spine_len = doc.get_num_chapters();
    for _ in 0..spine_len {
        if let Some((html, _mime)) = doc.get_current_str() {
            let md = htmd::convert(&html).map_err(|e| ConverterError::ConversionFailed {
                format: "epub".to_string(),
                message: e.to_string(),
            })?;
            let trimmed = md.trim();
            if !trimmed.is_empty() {
                sections.push(trimmed.to_string());
            }
        }
        if !doc.go_next() {
            break;
        }
    }

    Ok(sections.join("\n\n"))
}
