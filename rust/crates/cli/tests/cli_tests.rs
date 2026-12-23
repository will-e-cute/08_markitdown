use std::fs;
use std::process::Command;

use tempfile::TempDir;

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_markitdown-cli")
}

#[test]
fn test_cli_basic_csv_conversion() {
    let dir = TempDir::new().unwrap();
    let in_file = dir.path().join("data.csv");
    fs::write(&in_file, "item,qty\napple,5\n").unwrap();
    let out_dir = dir.path().join("cli_out");

    let output = Command::new(cli_bin())
        .arg(&in_file)
        .arg("-o")
        .arg(&out_dir)
        .output()
        .unwrap();

    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));
    let target = out_dir.join("data.md");
    assert!(target.exists());
    assert!(fs::read_to_string(target).unwrap().contains("apple"));
}

#[test]
fn test_cli_skip_and_overwrite() {
    let dir = TempDir::new().unwrap();
    let in_file = dir.path().join("info.txt");
    fs::write(&in_file, "version 2").unwrap();
    let out_dir = dir.path().join("cli_policy");
    fs::create_dir_all(&out_dir).unwrap();
    let target = out_dir.join("info.md");
    fs::write(&target, "version 1").unwrap();

    let status_skip = Command::new(cli_bin())
        .arg(&in_file)
        .arg("-o")
        .arg(&out_dir)
        .arg("--skip-existing")
        .status()
        .unwrap();
    assert!(status_skip.success());
    assert_eq!(fs::read_to_string(&target).unwrap(), "version 1");
    assert!(!out_dir.join("info_1.md").exists());

    let status_ow = Command::new(cli_bin())
        .arg(&in_file)
        .arg("-o")
        .arg(&out_dir)
        .arg("--overwrite")
        .status()
        .unwrap();
    assert!(status_ow.success());
    assert_eq!(fs::read_to_string(&target).unwrap(), "version 2");
    assert!(!out_dir.join("info_1.md").exists());
}

#[test]
fn test_cli_preserve_structure() {
    let dir = TempDir::new().unwrap();
    let src = dir.path().join("src");
    let nested = src.join("a").join("b");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("hello.txt"), "Salut").unwrap();
    let out_dir = dir.path().join("out");

    let status = Command::new(cli_bin())
        .arg(&src)
        .arg("-o")
        .arg(&out_dir)
        .arg("--preserve-structure")
        .status()
        .unwrap();
    assert!(status.success());
    assert!(out_dir.join("a").join("b").join("hello.md").exists());
}

#[test]
fn test_cli_corrupt_zip_returns_nonzero() {
    let dir = TempDir::new().unwrap();
    let bad_zip = dir.path().join("broken.zip");
    fs::write(&bad_zip, b"not a zip file").unwrap();
    let out_dir = dir.path().join("out_fail");

    let status = Command::new(cli_bin())
        .arg(&bad_zip)
        .arg("-o")
        .arg(&out_dir)
        .status()
        .unwrap();
    assert!(!status.success());
    assert!(!out_dir.join("broken.md").exists());
}
