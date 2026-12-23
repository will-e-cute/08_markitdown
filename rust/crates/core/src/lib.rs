pub mod conflict;
pub mod converters;
pub mod engine;
pub mod error;
pub mod formats;
pub mod ocr;
pub mod scanner;

pub use conflict::{
    get_unique_output_path, resolve_output_path, ConflictPolicy, OutputPathAllocator,
};
pub use converters::convert_file;
pub use engine::{run_batch_conversion, BatchResult, ConversionEvent, ConversionOptions};
pub use error::{ConverterError, Result};
pub use formats::{
    extension_lower, is_document_extension, is_image_extension, is_supported_extension,
    DOCUMENT_EXTENSIONS, IMAGE_EXTENSIONS, SUPPORTED_EXTENSIONS,
};
pub use ocr::{
    check_ocr_availability, extract_image_ocr_text, find_tesseract_cmd, resolve_ocr_language,
    OcrStatus,
};
pub use scanner::{scan_files_to_convert, ScannedFile};
