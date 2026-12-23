use std::fs::File;
use std::io;
use std::path::Path;

use tempfile::TempDir;
use zip::ZipArchive;

use crate::converters::convert_file_with_depth;
use crate::error::{ConverterError, Result};
use crate::formats::is_supported_extension;
use crate::ocr::OcrStatus;

pub const MAX_ZIP_DEPTH: usize = 3;

pub fn convert_zip(
    path: &Path,
    use_ocr: bool,
    ocr_lang: Option<&str>,
    custom_tesseract_cmd: Option<&Path>,
    cached_ocr: Option<&OcrStatus>,
    depth: usize,
) -> Result<String> {
    if depth >= MAX_ZIP_DEPTH {
        return Err(ConverterError::ConversionFailed {
            format: "zip".to_string(),
            message: format!("Profondeur maximale d'archives imbriquées atteinte ({MAX_ZIP_DEPTH})"),
        });
    }

    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| ConverterError::ConversionFailed {
        format: "zip".to_string(),
        message: e.to_string(),
    })?;

    let temp_dir = TempDir::new()?;
    let mut sections: Vec<String> = Vec::new();

    let zip_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archive.zip");
    sections.push(format!("# Content from the zip file {zip_name}"));

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| ConverterError::ConversionFailed {
                format: "zip".to_string(),
                message: e.to_string(),
            })?;

        if entry.is_dir() {
            continue;
        }

        // Guard against path traversal entries ("../...")
        let Some(safe_rel_path) = entry.enclosed_name() else {
            continue;
        };
        if !is_supported_extension(&safe_rel_path) {
            continue;
        }

        let display_name = entry
            .name()
            .map(|s| s.into_owned())
            .unwrap_or_else(|_| safe_rel_path.to_string_lossy().into_owned());
        let extracted_path = temp_dir.path().join(&safe_rel_path);
        if let Some(parent) = extracted_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut out_file = File::create(&extracted_path)?;
        io::copy(&mut entry, &mut out_file)?;
        drop(out_file);

        match convert_file_with_depth(
            &extracted_path,
            use_ocr,
            ocr_lang,
            custom_tesseract_cmd,
            cached_ocr,
            depth + 1,
        ) {
            Ok(md) => {
                sections.push(format!("## File: {display_name}\n\n{}", md.trim()));
            }
            Err(err) => {
                sections.push(format!(
                    "## File: {display_name}\n\n*Erreur de conversion : {err}*"
                ));
            }
        }
    }

    Ok(sections.join("\n\n"))
}
