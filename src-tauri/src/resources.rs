use std::path::{Path, PathBuf};
use crate::models::{ArthError, Result};

/// Resolves a bundled resource path (`profiles/...` or `models/...`).
/// Checks `resource_dir` (including Tauri's `_up_` bundle layout), CWD, and
/// `CARGO_MANIFEST_DIR` (under tests/dev builds).
pub fn resolve_resource(resource_dir: Option<&Path>, rel: &str) -> Result<PathBuf> {
    if let Some(base) = resource_dir {
        let direct = base.join(rel);
        if direct.exists() {
            return Ok(direct);
        }
        let up = base.join("_up_").join(rel);
        if up.exists() {
            return Ok(up);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let exe_rel = exe_dir.join(rel);
            if exe_rel.exists() {
                return Ok(exe_rel);
            }
        }
    }

    if let Ok(home) = std::env::var("HOME") {
        let local_share = Path::new(&home).join(".local/share/arthchakra").join(rel);
        if local_share.exists() {
            return Ok(local_share);
        }
    }

    let cwd_rel = Path::new(rel);
    if cwd_rel.exists() {
        return Ok(cwd_rel.to_path_buf());
    }

    let dev_rel = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel);
    if dev_rel.exists() {
        return Ok(dev_rel);
    }

    Err(ArthError::Validation(format!(
        "bundled resource not found: {rel}"
    )))
}
