use std::path::Path;

use crate::error::{ConverterError, Result};

fn escape_cell(raw: &str) -> String {
    raw.replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .replace('|', "\\|")
        .trim()
        .to_string()
}

pub fn convert_csv(path: &Path) -> Result<String> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_path(path)
        .map_err(|e| ConverterError::ConversionFailed {
            format: "csv".to_string(),
            message: e.to_string(),
        })?;

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut max_cols = 0usize;

    for record in reader.records() {
        let rec = record.map_err(|e| ConverterError::ConversionFailed {
            format: "csv".to_string(),
            message: e.to_string(),
        })?;
        let row: Vec<String> = rec.iter().map(escape_cell).collect();
        max_cols = max_cols.max(row.len());
        rows.push(row);
    }

    if rows.is_empty() || max_cols == 0 {
        return Ok(String::new());
    }

    let mut out = String::new();

    let format_row = |cells: &[String], buf: &mut String| {
        buf.push('|');
        for i in 0..max_cols {
            let val = cells.get(i).map(String::as_str).unwrap_or("");
            buf.push(' ');
            buf.push_str(val);
            buf.push_str(" |");
        }
        buf.push('\n');
    };

    format_row(&rows[0], &mut out);
    out.push('|');
    for _ in 0..max_cols {
        out.push_str(" --- |");
    }
    out.push('\n');

    for row in &rows[1..] {
        format_row(row, &mut out);
    }

    Ok(out.trim_end().to_string())
}
