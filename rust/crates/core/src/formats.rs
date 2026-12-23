use std::path::Path;

pub const DOCUMENT_EXTENSIONS: &[&str] = &[
    // Documents
    "pdf", "docx", "doc", "pptx", "ppt", // Spreadsheets & data
    "xlsx", "xls", "csv", "json", "xml", // Web & text
    "html", "htm", "xhtml", "txt", "text", "ipynb", "epub", "zip",
];

pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "tiff", "webp"];

pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "pdf", "docx", "doc", "pptx", "ppt", "xlsx", "xls", "csv", "json", "xml", "html", "htm",
    "xhtml", "txt", "text", "ipynb", "epub", "zip", "jpg", "jpeg", "png", "bmp", "gif", "tiff",
    "webp",
];

/// Returns the lowercase file extension without the leading dot, if any.
pub fn extension_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.to_ascii_lowercase())
}

pub fn is_document_extension(path: &Path) -> bool {
    extension_lower(path)
        .map(|ext| DOCUMENT_EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or(false)
}

pub fn is_image_extension(path: &Path) -> bool {
    extension_lower(path)
        .map(|ext| IMAGE_EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or(false)
}

pub fn is_supported_extension(path: &Path) -> bool {
    extension_lower(path)
        .map(|ext| SUPPORTED_EXTENSIONS.contains(&ext.as_str()))
        .unwrap_or(false)
}
