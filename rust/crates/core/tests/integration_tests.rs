use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread;

use markitdown_core::{
    check_ocr_availability, convert_file, find_tesseract_cmd, get_unique_output_path,
    is_supported_extension, resolve_ocr_language, resolve_output_path, run_batch_conversion,
    scan_files_to_convert, ConflictPolicy, ConversionEvent, ConversionOptions,
    OutputPathAllocator, IMAGE_EXTENSIONS, SUPPORTED_EXTENSIONS,
};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[test]
fn test_supported_extensions_membership_and_exclusions() {
    for ext in ["pdf", "docx", "xlsx", "pptx", "csv", "html", "ipynb", "epub", "zip"] {
        assert!(
            SUPPORTED_EXTENSIONS.contains(&ext),
            "Expected .{ext} to be supported"
        );
    }
    assert!(IMAGE_EXTENSIONS.contains(&"png"));
    assert!(IMAGE_EXTENSIONS.contains(&"jpg"));

    // Confirmed exclusions: no Outlook (.msg) and no Audio (.mp3, .wav)
    for excluded in ["msg", "mp3", "wav"] {
        assert!(
            !SUPPORTED_EXTENSIONS.contains(&excluded),
            "Expected .{excluded} to be excluded"
        );
        assert!(!is_supported_extension(Path::new(&format!("file.{excluded}"))));
    }
}

#[test]
fn test_unique_output_path() {
    let dir = TempDir::new().unwrap();
    let p1 = get_unique_output_path(dir.path(), "document").unwrap();
    assert_eq!(p1.file_name().unwrap(), "document.md");
    fs::write(&p1, "1").unwrap();

    let p2 = get_unique_output_path(dir.path(), "document").unwrap();
    assert_eq!(p2.file_name().unwrap(), "document_1.md");
    fs::write(&p2, "2").unwrap();

    let p3 = get_unique_output_path(dir.path(), "document").unwrap();
    assert_eq!(p3.file_name().unwrap(), "document_2.md");
}

#[test]
fn test_resolve_output_path_policies() {
    let dir = TempDir::new().unwrap();
    let existing = dir.path().join("report.md");
    fs::write(&existing, "old").unwrap();

    let renamed = resolve_output_path(dir.path(), "report", ConflictPolicy::Rename)
        .unwrap()
        .unwrap();
    assert_eq!(renamed.file_name().unwrap(), "report_1.md");

    let overwritten = resolve_output_path(dir.path(), "report", ConflictPolicy::Overwrite)
        .unwrap()
        .unwrap();
    assert_eq!(overwritten, existing);

    let skipped = resolve_output_path(dir.path(), "report", ConflictPolicy::Skip).unwrap();
    assert!(skipped.is_none());

    let fresh = resolve_output_path(dir.path(), "new_doc", ConflictPolicy::Skip)
        .unwrap()
        .unwrap();
    assert_eq!(fresh, dir.path().join("new_doc.md"));

    assert_eq!(ConflictPolicy::from_str("rename").unwrap(), ConflictPolicy::Rename);
    assert_eq!(ConflictPolicy::from_str("OVERWRITE").unwrap(), ConflictPolicy::Overwrite);
    assert_eq!(ConflictPolicy::from_str("skip").unwrap(), ConflictPolicy::Skip);
    assert!(ConflictPolicy::from_str("invalid").is_err());
}

#[test]
fn test_concurrent_output_path_allocator() {
    let dir = TempDir::new().unwrap();
    let allocator = Arc::new(OutputPathAllocator::new());
    let mut handles = Vec::new();

    for _ in 0..8 {
        let alloc = Arc::clone(&allocator);
        let target = dir.path().to_path_buf();
        handles.push(thread::spawn(move || {
            alloc
                .allocate(&target, "same", ConflictPolicy::Rename)
                .unwrap()
                .unwrap()
        }));
    }

    let mut names: Vec<String> = handles
        .into_iter()
        .map(|h| h.join().unwrap().file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 8);
}

#[test]
fn test_resolve_ocr_language() {
    let s = |v: &[&str]| -> Vec<String> { v.iter().map(|x| x.to_string()).collect() };
    assert_eq!(resolve_ocr_language(Some("deu"), &s(&["fra", "eng"])), "deu");
    assert_eq!(resolve_ocr_language(None, &s(&["fra", "eng", "osd"])), "fra+eng");
    assert_eq!(resolve_ocr_language(None, &s(&["fra"])), "fra");
    assert_eq!(resolve_ocr_language(None, &s(&["eng"])), "eng");
    assert_eq!(resolve_ocr_language(None, &s(&["spa"])), "spa");
    assert_eq!(resolve_ocr_language(None, &s(&[])), "eng");
}

#[test]
fn test_ocr_availability_and_custom_path() {
    let status = check_ocr_availability(None);
    // Just verify the struct is coherent on any machine
    if status.available {
        assert!(status.executable.is_some());
    }

    let dir = TempDir::new().unwrap();
    let fake_exe = dir.path().join("tesseract.exe");
    fs::write(&fake_exe, b"fake").unwrap();
    assert_eq!(find_tesseract_cmd(Some(&fake_exe)), Some(fake_exe));

    let fake_unix_bin = dir.path().join("tesseract");
    fs::write(&fake_unix_bin, b"fake").unwrap();
    assert_eq!(find_tesseract_cmd(Some(&fake_unix_bin)), Some(fake_unix_bin));
}

#[test]
fn test_scan_single_files_and_dedup() {
    let dir = TempDir::new().unwrap();
    let f1 = dir.path().join("report.PDF");
    let f2 = dir.path().join("data.XLSX");
    let f3 = dir.path().join("mail.msg");
    let f4 = dir.path().join("audio.mp3");
    let f5 = dir.path().join("unsupported.xyz");

    for f in [&f1, &f2, &f3, &f4, &f5] {
        fs::write(f, b"").unwrap();
    }

    let results = scan_files_to_convert(&[f1.clone(), f1.clone(), f2.clone(), f3, f4, f5], true);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].path, f1);
    assert!(results[0].rel_subfolder.is_none());
    assert_eq!(results[1].path, f2);
    assert!(results[1].rel_subfolder.is_none());
}

#[test]
fn test_scan_recursive_and_non_recursive() {
    let dir = TempDir::new().unwrap();
    let src = dir.path().join("source");
    let sub1 = src.join("sub1");
    let nested = sub1.join("nested");
    fs::create_dir_all(&nested).unwrap();

    fs::write(sub1.join("doc1.docx"), b"").unwrap();
    fs::write(nested.join("table.csv"), b"").unwrap();
    fs::write(src.join("readme.txt"), b"").unwrap();

    let rec = scan_files_to_convert(std::slice::from_ref(&src), true);
    assert_eq!(rec.len(), 3);
    let find = |name: &str| {
        rec.iter()
            .find(|s| s.path.file_name().unwrap() == name)
            .unwrap()
            .rel_subfolder
            .clone()
            .unwrap()
    };
    assert_eq!(find("doc1.docx"), PathBuf::from("sub1"));
    assert_eq!(find("table.csv"), PathBuf::from("sub1").join("nested"));
    assert_eq!(find("readme.txt"), PathBuf::new());

    let non_rec = scan_files_to_convert(&[src], false);
    assert_eq!(non_rec.len(), 1);
    assert_eq!(non_rec[0].path.file_name().unwrap(), "readme.txt");
}

#[test]
fn test_converters_csv_html_json_xml_txt_ipynb_zip_image() {
    let dir = TempDir::new().unwrap();

    // CSV
    let csv_path = dir.path().join("data.csv");
    fs::write(&csv_path, "colA,colB\n10,20\nfoo|bar,baz\n").unwrap();
    let csv_md = convert_file(&csv_path, false, None, None, None).unwrap();
    assert!(csv_md.contains("| colA | colB |"));
    assert!(csv_md.contains("| --- | --- |"));
    assert!(csv_md.contains("foo\\|bar"));

    // HTML
    let html_path = dir.path().join("sample.html");
    fs::write(&html_path, "<h1>Bonjour</h1><p>Test</p>").unwrap();
    let html_md = convert_file(&html_path, false, None, None, None).unwrap();
    assert!(html_md.contains("Bonjour"));
    assert!(html_md.contains("Test"));

    // JSON
    let json_path = dir.path().join("cfg.json");
    fs::write(&json_path, r#"{"k":"v"}"#).unwrap();
    let json_md = convert_file(&json_path, false, None, None, None).unwrap();
    assert!(json_md.starts_with("```json"));
    assert!(json_md.contains("\"k\": \"v\""));

    // XML
    let xml_path = dir.path().join("data.xml");
    fs::write(&xml_path, "<root><item>ok</item></root>").unwrap();
    let xml_md = convert_file(&xml_path, false, None, None, None).unwrap();
    assert!(xml_md.starts_with("```xml"));
    assert!(xml_md.contains("<item>ok</item>"));

    // TXT
    let txt_path = dir.path().join("note.txt");
    fs::write(&txt_path, "Contenu texte").unwrap();
    let txt_md = convert_file(&txt_path, false, None, None, None).unwrap();
    assert_eq!(txt_md, "Contenu texte");

    // IPYNB
    let ipynb_path = dir.path().join("nb.ipynb");
    fs::write(
        &ipynb_path,
        r##"{
            "metadata": {"kernelspec": {"language": "python"}},
            "cells": [
                {"cell_type": "markdown", "source": ["# Titre\n"]},
                {"cell_type": "code", "source": ["print('hi')"], "outputs": [{"output_type": "stream", "text": ["hi\n"]}]}
            ]
        }"##,
    )
    .unwrap();
    let ipynb_md = convert_file(&ipynb_path, false, None, None, None).unwrap();
    assert!(ipynb_md.contains("# Titre"));
    assert!(ipynb_md.contains("```python\nprint('hi')\n```"));
    assert!(ipynb_md.contains("hi"));

    // ZIP
    let zip_path = dir.path().join("archive.zip");
    {
        let file = File::create(&zip_path).unwrap();
        let mut zw = ZipWriter::new(file);
        zw.start_file("inside.txt", SimpleFileOptions::default())
            .unwrap();
        zw.write_all(b"Bonjour archive").unwrap();
        zw.start_file("nested/info.csv", SimpleFileOptions::default())
            .unwrap();
        zw.write_all(b"a,b\n1,2\n").unwrap();
        zw.finish().unwrap();
    }
    let zip_md = convert_file(&zip_path, false, None, None, None).unwrap();
    assert!(zip_md.contains("inside.txt"));
    assert!(zip_md.contains("Bonjour archive"));
    assert!(zip_md.contains("nested/info.csv"));

    // Image metadata (no OCR)
    let img_path = dir.path().join("pixel.png");
    let img = image::RgbImage::from_pixel(4, 3, image::Rgb([255, 0, 0]));
    img.save(&img_path).unwrap();
    let img_md = convert_file(&img_path, false, None, None, None).unwrap();
    assert!(img_md.contains("# pixel.png"));
    assert!(img_md.contains("4 × 3 px"));
}

#[test]
fn test_batch_conversion_structure_preservation_and_cancel() {
    let dir = TempDir::new().unwrap();
    let src = dir.path().join("src");
    let sub = src.join("nested").join("deep");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("doc.txt"), "Contenu texte").unwrap();

    let out = dir.path().join("out");
    let options = ConversionOptions {
        input_paths: vec![src.clone()],
        output_dir: out.clone(),
        recursive: true,
        preserve_structure: true,
        ..Default::default()
    };

    let cancel = AtomicBool::new(false);
    let res = run_batch_conversion(&options, &cancel, None);
    assert_eq!(res.total, 1);
    assert_eq!(res.success_count, 1);
    assert!(!res.cancelled);

    let expected = out.join("nested").join("deep").join("doc.md");
    assert!(expected.exists());
    assert!(fs::read_to_string(&expected).unwrap().contains("Contenu texte"));

    // Immediate cancellation
    let cancel_now = AtomicBool::new(true);
    let (tx, rx) = crossbeam_channel::unbounded();
    let res_cancelled = run_batch_conversion(&options, &cancel_now, Some(&tx));
    assert!(res_cancelled.cancelled);
    assert_eq!(res_cancelled.success_count, 0);
    let events: Vec<_> = rx.try_iter().collect();
    assert!(events
        .iter()
        .any(|e| matches!(e, ConversionEvent::Cancelled { success_count: 0, total: 1, .. })));
}

#[test]
fn test_batch_conversion_conflict_policies_and_parallel_flat() {
    let dir = TempDir::new().unwrap();
    let src_file = dir.path().join("note.txt");
    fs::write(&src_file, "Nouveau contenu").unwrap();

    let out = dir.path().join("out_policy");
    fs::create_dir_all(&out).unwrap();
    let existing = out.join("note.md");
    fs::write(&existing, "Ancien contenu").unwrap();

    // Skip
    let skip_opts = ConversionOptions {
        input_paths: vec![src_file.clone()],
        output_dir: out.clone(),
        conflict_policy: ConflictPolicy::Skip,
        ..Default::default()
    };
    let r_skip = run_batch_conversion(&skip_opts, &AtomicBool::new(false), None);
    assert_eq!(r_skip.success_count, 1);
    assert_eq!(fs::read_to_string(&existing).unwrap(), "Ancien contenu");
    assert!(!out.join("note_1.md").exists());

    // Overwrite
    let ow_opts = ConversionOptions {
        input_paths: vec![src_file.clone()],
        output_dir: out.clone(),
        conflict_policy: ConflictPolicy::Overwrite,
        ..Default::default()
    };
    let r_ow = run_batch_conversion(&ow_opts, &AtomicBool::new(false), None);
    assert_eq!(r_ow.success_count, 1);
    assert_eq!(fs::read_to_string(&existing).unwrap(), "Nouveau contenu");
    assert!(!out.join("note_1.md").exists());

    // Parallel flat collision renaming
    let batch_src = dir.path().join("batch");
    fs::create_dir_all(batch_src.join("a")).unwrap();
    fs::create_dir_all(batch_src.join("b")).unwrap();
    fs::write(batch_src.join("a").join("same.txt"), "from a").unwrap();
    fs::write(batch_src.join("b").join("same.txt"), "from b").unwrap();
    let flat_out = dir.path().join("flat_out");
    let flat_opts = ConversionOptions {
        input_paths: vec![batch_src],
        output_dir: flat_out.clone(),
        recursive: true,
        preserve_structure: false,
        conflict_policy: ConflictPolicy::Rename,
        parallel: true,
        ..Default::default()
    };
    let r_flat = run_batch_conversion(&flat_opts, &AtomicBool::new(false), None);
    assert_eq!(r_flat.total, 2);
    assert_eq!(r_flat.success_count, 2);
    assert!(flat_out.join("same.md").exists());
    assert!(flat_out.join("same_1.md").exists());
}

#[test]
fn test_ocr_unavailable_reports_error_and_writes_no_file() {
    let dir = TempDir::new().unwrap();
    let img_path = dir.path().join("scan.png");
    fs::write(&img_path, b"not a valid png image").unwrap();
    let out_dir = dir.path().join("out_ocr");

    let cached = markitdown_core::OcrStatus {
        available: false,
        message: "Tesseract introuvable".to_string(),
        languages: Vec::new(),
        executable: None,
    };

    let err = convert_file(&img_path, true, None, None, Some(&cached)).unwrap_err();
    assert!(err.to_string().contains("OCR non disponible"));
    assert!(!out_dir.join("scan.md").exists());
}
