use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConverterError {
    #[error("Erreur d'E/S: {0}")]
    Io(#[from] std::io::Error),

    #[error("Format non supporté: {0}")]
    UnsupportedFormat(String),

    #[error("Politique de conflit invalide '{0}'. Valeurs acceptées: rename, overwrite, skip.")]
    InvalidConflictPolicy(String),

    #[error("OCR non disponible: {0}")]
    OcrUnavailable(String),

    #[error("Erreur OCR: {0}")]
    OcrFailed(String),

    #[error("Erreur de conversion ({format}): {message}")]
    ConversionFailed { format: String, message: String },
}

pub type Result<T> = std::result::Result<T, ConverterError>;
