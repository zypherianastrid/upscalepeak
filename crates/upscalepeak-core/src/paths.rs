//! Runtime binary and built-in model directory resolution.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

/// Resolved filesystem locations for `upscalepeak-bin.exe` and the built-in models directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePaths {
    pub bin_path: PathBuf,
    pub models_dir: PathBuf,
    pub is_installed: bool,
}

/// Resolves runtime paths for both installed layouts and Cargo dev/test runs.
///
/// Checks `<exe_dir>\bin\upscalepeak-bin.exe` + `<exe_dir>\models` first (`is_installed = true`),
/// then walks ancestor directories from the executable, working directory, and crate manifest
/// looking for `resources\win\bin\upscalepeak-bin.exe` + `resources\models` (`is_installed = false`).
pub fn resolve_runtime_paths() -> Result<RuntimePaths> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let cwd = std::env::current_dir().ok();
    resolve_runtime_paths_from(exe_dir.as_deref(), cwd.as_deref())
}

fn check_installed_layout(base: &Path) -> Option<RuntimePaths> {
    let bin_path = base.join("bin").join("upscalepeak-bin.exe");
    let models_dir = base.join("models");
    if bin_path.is_file() && models_dir.is_dir() {
        Some(RuntimePaths {
            bin_path,
            models_dir,
            is_installed: true,
        })
    } else {
        None
    }
}

fn check_dev_layout(root: &Path) -> Option<RuntimePaths> {
    let bin_path = root
        .join("resources")
        .join("win")
        .join("bin")
        .join("upscalepeak-bin.exe");
    let models_dir = root.join("resources").join("models");
    if bin_path.is_file() && models_dir.is_dir() {
        Some(RuntimePaths {
            bin_path,
            models_dir,
            is_installed: false,
        })
    } else {
        None
    }
}

fn search_ancestors_for_dev(start: &Path) -> Option<RuntimePaths> {
    let mut cursor = Some(start);
    while let Some(dir) = cursor {
        if let Some(paths) = check_dev_layout(dir) {
            return Some(paths);
        }
        cursor = dir.parent();
    }
    None
}

fn resolve_runtime_paths_from(
    exe_dir: Option<&Path>,
    cwd: Option<&Path>,
) -> Result<RuntimePaths> {
    if let Some(dir) = exe_dir {
        if let Some(installed) = check_installed_layout(dir) {
            return Ok(installed);
        }
    }

    if let Some(dir) = exe_dir {
        if let Some(dev) = search_ancestors_for_dev(dir) {
            return Ok(dev);
        }
    }

    if let Some(dir) = cwd {
        if let Some(dev) = search_ancestors_for_dev(dir) {
            return Ok(dev);
        }
    }

    if let Some(manifest_dir) = option_env!("CARGO_MANIFEST_DIR") {
        if let Some(dev) = search_ancestors_for_dev(Path::new(manifest_dir)) {
            return Ok(dev);
        }
    }

    bail!("Failed to locate upscalepeak-bin.exe and models directory in installed or workspace paths")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_resolve_installed_layout_takes_precedence() {
        let base = std::env::temp_dir().join(format!(
            "upscalepeak_core_paths_installed_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("bin")).unwrap();
        fs::create_dir_all(base.join("models")).unwrap();
        fs::write(base.join("bin").join("upscalepeak-bin.exe"), b"mz").unwrap();

        let resolved = resolve_runtime_paths_from(Some(&base), None).unwrap();
        assert!(resolved.is_installed);
        assert_eq!(resolved.bin_path, base.join("bin").join("upscalepeak-bin.exe"));
        assert_eq!(resolved.models_dir, base.join("models"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn test_resolve_dev_workspace_layout() {
        let resolved = resolve_runtime_paths().unwrap();
        assert!(!resolved.is_installed);
        assert!(resolved.bin_path.is_file());
        assert!(resolved.models_dir.is_dir());
        assert!(resolved.bin_path.ends_with("resources\\win\\bin\\upscalepeak-bin.exe"));
    }
}
