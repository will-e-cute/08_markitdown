use std::path::PathBuf;

use directories::{ProjectDirs, UserDirs};
use markitdown_core::ConflictPolicy;
use serde::{Deserialize, Serialize};

pub fn default_output_dir() -> PathBuf {
    if let Some(user_dirs) = UserDirs::new() {
        if let Some(docs) = user_dirs.document_dir() {
            return docs.join("Markitdown");
        }
        return user_dirs.home_dir().join("Documents").join("Markitdown");
    }
    PathBuf::from("output")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub output_dir: PathBuf,
    pub recursive: bool,
    pub preserve_structure: bool,
    pub use_ocr: bool,
    pub ocr_lang: Option<String>,
    pub custom_tesseract_path: String,
    pub conflict_policy: ConflictPolicy,
    pub window_size: [f32; 2],
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            output_dir: default_output_dir(),
            recursive: true,
            preserve_structure: true,
            use_ocr: false,
            ocr_lang: None,
            custom_tesseract_path: String::new(),
            conflict_policy: ConflictPolicy::Rename,
            window_size: [760.0, 640.0],
        }
    }
}

impl AppSettings {
    fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("", "MarkItDownGUI", "ConverterApp")
            .map(|proj| proj.config_dir().join("settings.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = toml::to_string_pretty(self) {
            let _ = std::fs::write(path, serialized);
        }
    }
}
