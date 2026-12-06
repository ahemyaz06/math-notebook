//! Where the notebook keeps its data.
use std::path::PathBuf;

/// `MATH_NOTEBOOK_DATA`, else `%LOCALAPPDATA%\MathNotebookRust` (kept apart from the older
/// Electron program's folder, so the two never mix their files).
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MATH_NOTEBOOK_DATA").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MathNotebookRust")
}
