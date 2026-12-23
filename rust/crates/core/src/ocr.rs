use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{ConverterError, Result};

#[derive(Debug, Clone)]
pub struct OcrStatus {
    pub available: bool,
    pub message: String,
    pub languages: Vec<String>,
    pub executable: Option<PathBuf>,
}

fn tesseract_command(exe: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Find the path to the Tesseract executable.
pub fn find_tesseract_cmd(custom_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(custom) = custom_path {
        if custom.is_file() {
            return Some(custom.to_path_buf());
        }
    }

    if let Ok(found) = which::which("tesseract") {
        return Some(found);
    }

    #[cfg(windows)]
    {
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files\Tesseract-OCR\tesseract.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Tesseract-OCR\tesseract.exe"),
        ];
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(local_app_data)
                    .join("Programs")
                    .join("Tesseract-OCR")
                    .join("tesseract.exe"),
            );
        }
        for candidate in candidates {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(unix)]
    {
        let candidates = [
            "/usr/bin/tesseract",
            "/usr/local/bin/tesseract",
            "/snap/bin/tesseract",
        ];
        for candidate in candidates {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

/// Check if Tesseract OCR is installed and runnable, returning version and installed languages.
pub fn check_ocr_availability(custom_path: Option<&Path>) -> OcrStatus {
    let Some(exe) = find_tesseract_cmd(custom_path) else {
        return OcrStatus {
            available: false,
            message: "Exécutable Tesseract-OCR introuvable (installez-le ou spécifiez son chemin)"
                .to_string(),
            languages: Vec::new(),
            executable: None,
        };
    };

    let version_output = match tesseract_command(&exe).arg("--version").output() {
        Ok(out) => out,
        Err(e) => {
            return OcrStatus {
                available: false,
                message: format!("Erreur lors de l'appel à Tesseract: {e}"),
                languages: Vec::new(),
                executable: None,
            };
        }
    };

    if !version_output.status.success() {
        let stderr = String::from_utf8_lossy(&version_output.stderr);
        return OcrStatus {
            available: false,
            message: format!("Erreur lors de l'appel à Tesseract: {}", stderr.trim()),
            languages: Vec::new(),
            executable: None,
        };
    }

    let version_stdout = String::from_utf8_lossy(&version_output.stdout);
    let version_stderr = String::from_utf8_lossy(&version_output.stderr);
    let version_raw = if version_stdout.trim().is_empty() {
        version_stderr.trim()
    } else {
        version_stdout.trim()
    };
    let version_line = version_raw
        .lines()
        .next()
        .unwrap_or("Tesseract")
        .trim()
        .to_string();
    let version_label = version_line
        .strip_prefix("tesseract ")
        .unwrap_or(&version_line)
        .trim()
        .to_string();

    let langs_output = match tesseract_command(&exe).arg("--list-langs").output() {
        Ok(out) => out,
        Err(e) => {
            return OcrStatus {
                available: false,
                message: format!("Erreur lors de la liste des langues Tesseract: {e}"),
                languages: Vec::new(),
                executable: None,
            };
        }
    };

    let mut languages = Vec::new();
    let langs_combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&langs_output.stdout),
        String::from_utf8_lossy(&langs_output.stderr)
    );
    for line in langs_combined.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed
                .to_ascii_lowercase()
                .contains("list of available languages")
        {
            continue;
        }
        languages.push(trimmed.to_string());
    }

    let message = format!("Tesseract {version_label} détecté ({})", languages.join(", "));
    OcrStatus {
        available: true,
        message,
        languages,
        executable: Some(exe),
    }
}

/// Resolve the best Tesseract language string given user preference and installed languages.
pub fn resolve_ocr_language(requested_lang: Option<&str>, available_langs: &[String]) -> String {
    if let Some(req) = requested_lang.map(str::trim).filter(|s| !s.is_empty()) {
        return req.to_string();
    }
    let has = |code: &str| available_langs.iter().any(|l| l == code);
    if has("fra") && has("eng") {
        return "fra+eng".to_string();
    }
    if has("fra") {
        return "fra".to_string();
    }
    if has("eng") {
        return "eng".to_string();
    }
    if let Some(first) = available_langs
        .iter()
        .find(|l| !l.eq_ignore_ascii_case("osd"))
    {
        return first.clone();
    }
    if let Some(first) = available_langs.first() {
        return first.clone();
    }
    "eng".to_string()
}

fn run_tesseract(exe: &Path, image_path: &Path, lang: &str) -> std::result::Result<String, String> {
    let output = tesseract_command(exe)
        .arg(image_path)
        .arg("stdout")
        .arg("-l")
        .arg(lang)
        .output()
        .map_err(|e| format!("Impossible de lancer Tesseract: {e}"))?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            format!("code de sortie {:?}", output.status.code())
        } else {
            stderr
        };
        Err(detail)
    }
}

/// Extract text from an image using Tesseract OCR.
pub fn extract_image_ocr_text(
    file_path: &Path,
    ocr_lang: Option<&str>,
    custom_tesseract_cmd: Option<&Path>,
    cached_status: Option<&OcrStatus>,
) -> Result<String> {
    let owned_status;
    let status = match cached_status {
        Some(s) => s,
        None => {
            owned_status = check_ocr_availability(custom_tesseract_cmd);
            &owned_status
        }
    };

    if !status.available {
        return Err(ConverterError::OcrUnavailable(status.message.clone()));
    }

    let exe = status
        .executable
        .clone()
        .or_else(|| find_tesseract_cmd(custom_tesseract_cmd))
        .ok_or_else(|| {
            ConverterError::OcrUnavailable("Exécutable Tesseract-OCR introuvable".to_string())
        })?;

    let chosen_lang = resolve_ocr_language(ocr_lang, &status.languages);

    match run_tesseract(&exe, file_path, &chosen_lang) {
        Ok(text) => Ok(text),
        Err(first_err) => {
            // Fallback: normalize exotic image formats (e.g. WEBP/GIF) to RGB8 PNG and retry once
            if let Ok(img) = image::open(file_path) {
                if let Ok(tmp) = tempfile::Builder::new().suffix(".png").tempfile() {
                    if img.to_rgb8().save(tmp.path()).is_ok() {
                        if let Ok(text) = run_tesseract(&exe, tmp.path(), &chosen_lang) {
                            return Ok(text);
                        }
                    }
                }
            }
            Err(ConverterError::OcrFailed(first_err))
        }
    }
}
