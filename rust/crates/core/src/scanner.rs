use std::collections::HashSet;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::formats::is_supported_extension;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedFile {
    pub path: PathBuf,
    /// Relative subfolder path from the root scanned directory,
    /// or `None` if the file was specified individually.
    pub rel_subfolder: Option<PathBuf>,
}

fn canonical_key(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Scan input paths (files and directories) in a single pass O(N) per folder.
pub fn scan_files_to_convert(input_paths: &[PathBuf], recursive: bool) -> Vec<ScannedFile> {
    let mut files = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    for path in input_paths {
        if !path.exists() {
            continue;
        }

        if path.is_file() {
            if is_supported_extension(path) {
                let key = canonical_key(path);
                if seen.insert(key) {
                    files.push(ScannedFile {
                        path: path.clone(),
                        rel_subfolder: None,
                    });
                }
            }
        } else if path.is_dir() {
            let walker = if recursive {
                WalkDir::new(path)
            } else {
                WalkDir::new(path).max_depth(1)
            };

            for entry in walker.into_iter().filter_map(|e| e.ok()) {
                if !entry.file_type().is_file() {
                    continue;
                }
                let fpath = entry.path();
                if !is_supported_extension(fpath) {
                    continue;
                }
                let key = canonical_key(fpath);
                if seen.insert(key) {
                    let rel_dir = fpath
                        .parent()
                        .and_then(|parent| parent.strip_prefix(path).ok())
                        .map(PathBuf::from)
                        .unwrap_or_default();
                    files.push(ScannedFile {
                        path: fpath.to_path_buf(),
                        rel_subfolder: Some(rel_dir),
                    });
                }
            }
        }
    }

    files
}
