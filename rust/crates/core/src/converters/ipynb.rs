use std::path::Path;

use serde_json::Value;

use crate::error::{ConverterError, Result};

fn json_text_field(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

pub fn convert_ipynb(path: &Path) -> Result<String> {
    let raw = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&raw);
    let doc: Value = serde_json::from_str(&text).map_err(|e| ConverterError::ConversionFailed {
        format: "ipynb".to_string(),
        message: format!("JSON invalide: {e}"),
    })?;

    let lang = doc
        .pointer("/metadata/kernelspec/language")
        .or_else(|| doc.pointer("/metadata/language_info/name"))
        .and_then(Value::as_str)
        .unwrap_or("python");

    let Some(cells) = doc.get("cells").and_then(Value::as_array) else {
        return Ok(String::new());
    };

    let mut sections: Vec<String> = Vec::new();

    for cell in cells {
        let cell_type = cell.get("cell_type").and_then(Value::as_str).unwrap_or("");
        let source = cell.get("source").map(json_text_field).unwrap_or_default();

        match cell_type {
            "markdown" => {
                let trimmed = source.trim_end();
                if !trimmed.is_empty() {
                    sections.push(trimmed.to_string());
                }
            }
            "code" => {
                let mut block = format!("```{lang}\n{}\n```", source.trim_end());
                if let Some(outputs) = cell.get("outputs").and_then(Value::as_array) {
                    let mut out_texts: Vec<String> = Vec::new();
                    for output in outputs {
                        let otype = output
                            .get("output_type")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        match otype {
                            "stream" => {
                                if let Some(t) = output.get("text").map(json_text_field) {
                                    let t = t.trim_end();
                                    if !t.is_empty() {
                                        out_texts.push(t.to_string());
                                    }
                                }
                            }
                            "execute_result" | "display_data" => {
                                if let Some(t) =
                                    output.pointer("/data/text/plain").map(json_text_field)
                                {
                                    let t = t.trim_end();
                                    if !t.is_empty() {
                                        out_texts.push(t.to_string());
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if !out_texts.is_empty() {
                        block.push_str(&format!("\n\n```\n{}\n```", out_texts.join("\n")));
                    }
                }
                sections.push(block);
            }
            "raw" => {
                let trimmed = source.trim_end();
                if !trimmed.is_empty() {
                    sections.push(format!("```\n{trimmed}\n```"));
                }
            }
            _ => {}
        }
    }

    Ok(sections.join("\n\n"))
}
