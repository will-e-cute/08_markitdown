use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::{ConverterError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    #[default]
    Rename,
    Overwrite,
    Skip,
}

impl fmt::Display for ConflictPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConflictPolicy::Rename => write!(f, "rename"),
            ConflictPolicy::Overwrite => write!(f, "overwrite"),
            ConflictPolicy::Skip => write!(f, "skip"),
        }
    }
}

impl FromStr for ConflictPolicy {
    type Err = ConverterError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "rename" => Ok(ConflictPolicy::Rename),
            "overwrite" => Ok(ConflictPolicy::Overwrite),
            "skip" => Ok(ConflictPolicy::Skip),
            other => Err(ConverterError::InvalidConflictPolicy(other.to_string())),
        }
    }
}

fn normalized_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// Generate a non-colliding file path in `target_dir` by appending `_1`, `_2`, ... if needed.
pub fn get_unique_output_path(target_dir: &Path, original_stem: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(target_dir)?;
    let mut out = target_dir.join(format!("{original_stem}.md"));
    let mut counter: u64 = 1;
    while out.exists() {
        out = target_dir.join(format!("{original_stem}_{counter}.md"));
        counter += 1;
    }
    Ok(out)
}

/// Resolve the output Markdown path according to `policy`:
/// - `Rename`: append `_1`, `_2`, ... if target file already exists
/// - `Overwrite`: return `target_dir/<original_stem>.md` even if it exists
/// - `Skip`: return `Ok(None)` if `target_dir/<original_stem>.md` already exists
pub fn resolve_output_path(
    target_dir: &Path,
    original_stem: &str,
    policy: ConflictPolicy,
) -> Result<Option<PathBuf>> {
    std::fs::create_dir_all(target_dir)?;
    let candidate = target_dir.join(format!("{original_stem}.md"));

    match policy {
        ConflictPolicy::Overwrite => Ok(Some(candidate)),
        ConflictPolicy::Skip => {
            if candidate.exists() {
                Ok(None)
            } else {
                Ok(Some(candidate))
            }
        }
        ConflictPolicy::Rename => get_unique_output_path(target_dir, original_stem).map(Some),
    }
}

/// Thread-safe output path allocator preventing filename collisions during parallel batch runs.
#[derive(Debug, Default)]
pub struct OutputPathAllocator {
    reserved: Mutex<HashSet<PathBuf>>,
}

impl OutputPathAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allocate(
        &self,
        target_dir: &Path,
        original_stem: &str,
        policy: ConflictPolicy,
    ) -> Result<Option<PathBuf>> {
        std::fs::create_dir_all(target_dir)?;
        let mut reserved = self
            .reserved
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let base = target_dir.join(format!("{original_stem}.md"));
        let base_key = normalized_key(&base);

        match policy {
            ConflictPolicy::Overwrite => {
                reserved.insert(base_key);
                Ok(Some(base))
            }
            ConflictPolicy::Skip => {
                if base.exists() || reserved.contains(&base_key) {
                    Ok(None)
                } else {
                    reserved.insert(base_key);
                    Ok(Some(base))
                }
            }
            ConflictPolicy::Rename => {
                if !base.exists() && !reserved.contains(&base_key) {
                    reserved.insert(base_key);
                    return Ok(Some(base));
                }
                let mut counter: u64 = 1;
                loop {
                    let candidate = target_dir.join(format!("{original_stem}_{counter}.md"));
                    let key = normalized_key(&candidate);
                    if !candidate.exists() && !reserved.contains(&key) {
                        reserved.insert(key);
                        return Ok(Some(candidate));
                    }
                    counter += 1;
                }
            }
        }
    }
}
