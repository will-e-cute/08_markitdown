use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use crate::error::Result;

pub fn convert_image_metadata(path: &Path) -> Result<String> {
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image");

    let mut lines = vec![format!("# {fname}")];

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        lines.push(format!("- **Format** : {}", ext.to_ascii_uppercase()));
    }

    if let Ok((w, h)) = image::image_dimensions(path) {
        lines.push(format!("- **Dimensions** : {w} × {h} px"));
    }

    if let Ok(meta) = std::fs::metadata(path) {
        lines.push(format!("- **Taille** : {} octets", meta.len()));
    }

    if let Ok(file) = File::open(path) {
        let mut reader = BufReader::new(file);
        if let Ok(exif_data) = exif::Reader::new().read_from_container(&mut reader) {
            let mut exif_lines = Vec::new();
            for field in exif_data.fields() {
                if field.ifd_num == exif::In::PRIMARY {
                    let val = field.display_value().with_unit(&exif_data).to_string();
                    let val = val.trim();
                    if !val.is_empty() && val.len() <= 200 {
                        exif_lines.push(format!("- **{}** : {val}", field.tag));
                    }
                }
            }
            if !exif_lines.is_empty() {
                lines.push(String::new());
                lines.push("## Métadonnées EXIF".to_string());
                lines.extend(exif_lines);
            }
        }
    }

    Ok(lines.join("\n"))
}
