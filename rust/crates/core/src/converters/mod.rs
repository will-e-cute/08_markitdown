mod csv;
mod epub;
mod image_meta;
mod ipynb;
mod zip_archive;

use std::path::Path;

use crate::error::{ConverterError, Result};
use crate::formats::{extension_lower, IMAGE_EXTENSIONS};
use crate::ocr::{extract_image_ocr_text, OcrStatus};

/// Convert a single file to Markdown text.
pub fn convert_file(
    file_path: &Path,
    use_ocr: bool,
    ocr_lang: Option<&str>,
    custom_tesseract_cmd: Option<&Path>,
    cached_ocr: Option<&OcrStatus>,
) -> Result<String> {
    convert_file_with_depth(
        file_path,
        use_ocr,
        ocr_lang,
        custom_tesseract_cmd,
        cached_ocr,
        0,
    )
}

pub(crate) fn convert_file_with_depth(
    file_path: &Path,
    use_ocr: bool,
    ocr_lang: Option<&str>,
    custom_tesseract_cmd: Option<&Path>,
    cached_ocr: Option<&OcrStatus>,
    depth: usize,
) -> Result<String> {
    let ext = extension_lower(file_path).ok_or_else(|| {
        ConverterError::UnsupportedFormat(file_path.display().to_string())
    })?;

    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        if use_ocr {
            let text_content = extract_image_ocr_text(
                file_path,
                ocr_lang,
                custom_tesseract_cmd,
                cached_ocr,
            )?;
            let fname = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image");
            return Ok(format!("# {fname}\n\n{text_content}"));
        }
        return image_meta::convert_image_metadata(file_path);
    }

    match ext.as_str() {
        "pdf" => {
            let doc =
                unpdf::parse_file(file_path).map_err(|e| ConverterError::ConversionFailed {
                    format: "pdf".to_string(),
                    message: e.to_string(),
                })?;
            let opts = unpdf::render::RenderOptions::default();
            unpdf::render::to_markdown(&doc, &opts).map_err(|e| ConverterError::ConversionFailed {
                format: "pdf".to_string(),
                message: e.to_string(),
            })
        }
        "docx" | "doc" | "xlsx" | "xls" | "pptx" | "ppt" => {
            undoc::to_markdown(file_path).map_err(|e| ConverterError::ConversionFailed {
                format: ext,
                message: e.to_string(),
            })
        }
        "html" | "htm" | "xhtml" => {
            let bytes = std::fs::read(file_path)?;
            let html = String::from_utf8_lossy(&bytes);
            htmd::convert(&html).map_err(|e| ConverterError::ConversionFailed {
                format: ext,
                message: e.to_string(),
            })
        }
        "csv" => csv::convert_csv(file_path),
        "json" => {
            let bytes = std::fs::read(file_path)?;
            let raw = String::from_utf8_lossy(&bytes);
            let body = match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(val) => serde_json::to_string_pretty(&val).unwrap_or_else(|_| raw.into_owned()),
                Err(_) => raw.into_owned(),
            };
            Ok(format!("```json\n{}\n```", body.trim_end()))
        }
        "xml" => {
            let bytes = std::fs::read(file_path)?;
            let raw = String::from_utf8_lossy(&bytes);
            Ok(format!("```xml\n{}\n```", raw.trim_end()))
        }
        "txt" | "text" => {
            let bytes = std::fs::read(file_path)?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
        "ipynb" => ipynb::convert_ipynb(file_path),
        "epub" => epub::convert_epub(file_path),
        "zip" => zip_archive::convert_zip(
            file_path,
            use_ocr,
            ocr_lang,
            custom_tesseract_cmd,
            cached_ocr,
            depth,
        ),
        other => Err(ConverterError::UnsupportedFormat(other.to_string())),
    }
}
