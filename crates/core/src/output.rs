//! Where a processed file is written. Originals are never overwritten unless a preset says so.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OutputRule {
    /// Appended to the file stem: `foto.jpg` + `_1280` → `foto_1280.jpg`.
    pub suffix: String,
    /// Optional subfolder next to the input (created when missing).
    pub subdir: Option<String>,
    /// Replace the input file / an existing target instead of numbering.
    pub overwrite: bool,
}

impl OutputRule {
    pub fn suffix(s: &str) -> Self {
        OutputRule { suffix: s.to_owned(), ..Self::default() }
    }
}

/// Target path for `input` with the new `extension` (without dot). Without `overwrite`, an
/// existing file is never chosen: `name_1280.jpg` → `name_1280-2.jpg`, `-3`, …
pub fn target_path(input: &Path, extension: &str, rule: &OutputRule) -> PathBuf {
    let dir = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let dir = match rule.subdir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(sub) => dir.join(sanitize(sub)),
        None => dir,
    };
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "output".to_owned());
    let base = format!("{stem}{}", sanitize(&rule.suffix));
    let candidate = dir.join(format!("{base}.{extension}"));
    if rule.overwrite || !candidate.exists() {
        return candidate;
    }
    (2u32..).map(|n| dir.join(format!("{base}-{n}.{extension}"))).find(|p| !p.exists()).unwrap_or(candidate)
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c == '/' || c == '\0' { '_' } else { c }).collect()
}

/// Writes `bytes` atomically: temp file in the target directory, then rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.kniff-{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_existing_targets() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("foto.jpg");
        fs::write(&input, b"x").unwrap();
        let rule = OutputRule::suffix("_1280");
        let first = target_path(&input, "jpg", &rule);
        assert_eq!(first.file_name().unwrap(), "foto_1280.jpg");
        fs::write(&first, b"x").unwrap();
        assert_eq!(target_path(&input, "jpg", &rule).file_name().unwrap(), "foto_1280-2.jpg");
    }

    #[test]
    fn never_overwrites_input_without_flag() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("foto.jpg");
        fs::write(&input, b"x").unwrap();
        let p = target_path(&input, "jpg", &OutputRule::default());
        assert_eq!(p.file_name().unwrap(), "foto-2.jpg");
        let over = OutputRule { overwrite: true, ..OutputRule::default() };
        assert_eq!(target_path(&input, "jpg", &over), input);
    }

    #[test]
    fn subdir() {
        let rule = OutputRule { subdir: Some("web".into()), ..OutputRule::default() };
        let p = target_path(Path::new("/nonexistent/a.png"), "webp", &rule);
        assert_eq!(p, Path::new("/nonexistent/web/a.webp"));
    }
}
