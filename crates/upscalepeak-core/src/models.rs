//! Built-in and custom NCNN/ONNX model discovery and scale inference.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

/// Model backend format detected from model files on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelFormat {
    Ncnn,
    Onnx,
}

/// The 6 built-in AI models bundled with UpscalePeak.
pub const BUILT_IN_MODELS: &[&str] = &[
    "animesharp-4x",
    "ultramix-balanced-4x",
    "esrgan-animesharp-4x",
    "esrgan-ultramix-balanced-4x",
    "realesr-general-v3-4x",
    "realesr-general-wdn-v3-4x",
];

/// Returns `true` if `model` is one of the 6 built-in models.
pub fn is_built_in_model(model: &str) -> bool {
    BUILT_IN_MODELS.contains(&model)
}

/// Infers the native upscaling factor of a model from its identifier.
///
/// Matches `common/check-model-scale.ts` behavior: `x2`/`2x` -> 2, `x3`/`3x` -> 3, otherwise 4.
pub fn infer_model_scale(model: &str) -> u8 {
    let lower = model.to_ascii_lowercase();
    if lower.contains("x2") || lower.contains("2x") {
        2
    } else if lower.contains("x3") || lower.contains("3x") {
        3
    } else {
        4
    }
}

/// Scans a models folder for valid NCNN model pairs (`<name>.param` + `<name>.bin`)
/// and standalone ONNX models (`<name>.onnx`).
///
/// Returns an error if the directory does not exist or contains no valid models.
pub fn scan_custom_models(dir: &Path) -> Result<Vec<String>> {
    if !dir.exists() || !dir.is_dir() {
        bail!(
            "Custom models folder does not exist or is not a directory: {}",
            dir.display()
        );
    }

    // Track (has_param, has_bin) per model stem so incomplete half-models are ignored.
    let mut pairs: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    let mut found_models: BTreeSet<String> = BTreeSet::new();

    for entry in std::fs::read_dir(dir)
        .with_context(|| format!("Failed to read models directory: {}", dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.is_empty() {
            continue;
        }

        let ext_lower = ext.to_ascii_lowercase();
        if ext_lower == "param" {
            pairs.entry(stem.to_string()).or_default().0 = true;
        } else if ext_lower == "bin" {
            pairs.entry(stem.to_string()).or_default().1 = true;
        } else if ext_lower == "onnx" {
            found_models.insert(stem.to_string());
        }
    }

    for (stem, (has_param, has_bin)) in pairs {
        if has_param && has_bin {
            found_models.insert(stem);
        }
    }

    let models: Vec<String> = found_models.into_iter().collect();

    if models.is_empty() {
        bail!(
            "The selected folder does not contain valid models (.param/.bin pairs or .onnx files): {}",
            dir.display()
        );
    }

    Ok(models)
}

/// Finds `<model>.onnx` inside `models_dir` (exact match first, then case-insensitive scan).
pub fn find_onnx_model_file(models_dir: &Path, model: &str) -> Option<PathBuf> {
    if is_built_in_model(model)
        || !models_dir.is_dir()
        || crate::args::validate_model_id(model).is_err()
    {
        return None;
    }

    let exact = models_dir.join(format!("{model}.onnx"));
    if exact.is_file() {
        return Some(exact);
    }

    let entries = std::fs::read_dir(models_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("onnx") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.eq_ignore_ascii_case(model) {
            return Some(path);
        }
    }

    None
}

/// Detects whether `model` in `models_dir` is an ONNX model or an NCNN model.
pub fn detect_model_format(models_dir: Option<&Path>, model: &str) -> ModelFormat {
    if is_built_in_model(model) {
        return ModelFormat::Ncnn;
    }
    if let Some(dir) = models_dir {
        if find_onnx_model_file(dir, model).is_some() {
            return ModelFormat::Onnx;
        }
    }
    ModelFormat::Ncnn
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_test_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_core_models_{label}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_infer_model_scale_matches_electron_parity() {
        assert_eq!(infer_model_scale("upscalepeak-standard-4x"), 4);
        assert_eq!(infer_model_scale("realesrgan-x2plus"), 2);
        assert_eq!(infer_model_scale("Anime_2X_Sharp"), 2);
        assert_eq!(infer_model_scale("custom-x3-model"), 3);
        assert_eq!(infer_model_scale("fast-3x"), 3);
        assert_eq!(infer_model_scale("custom-model-no-scale"), 4);
    }

    #[test]
    fn test_built_in_models_list() {
        assert_eq!(BUILT_IN_MODELS.len(), 6);
        assert!(is_built_in_model("animesharp-4x"));
        assert!(is_built_in_model("ultramix-balanced-4x"));
        assert!(is_built_in_model("esrgan-animesharp-4x"));
        assert!(is_built_in_model("esrgan-ultramix-balanced-4x"));
        assert!(is_built_in_model("realesr-general-v3-4x"));
        assert!(is_built_in_model("realesr-general-wdn-v3-4x"));
        assert!(!is_built_in_model("upscalepeak-standard-4x"));
        assert!(!is_built_in_model("my-custom-4x"));
    }

    #[test]
    fn test_scan_custom_models_valid_and_invalid() {
        let dir = temp_test_dir("scan");
        // Empty dir fails
        assert!(scan_custom_models(&dir).is_err());

        // Incomplete pair + unrelated file still fails
        fs::write(dir.join("notes.txt"), b"hello").unwrap();
        fs::write(dir.join("broken.param"), b"p").unwrap();
        assert!(scan_custom_models(&dir).is_err());

        // Add complete pairs (mixed case extensions)
        fs::write(dir.join("alpha-2x.param"), b"p").unwrap();
        fs::write(dir.join("alpha-2x.bin"), b"b").unwrap();
        fs::write(dir.join("BETA-4X.PARAM"), b"p").unwrap();
        fs::write(dir.join("BETA-4X.BIN"), b"b").unwrap();

        let found = scan_custom_models(&dir).unwrap();
        assert_eq!(found, vec!["BETA-4X".to_string(), "alpha-2x".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_scan_custom_models_discovers_onnx_and_mixed_models() {
        let dir = temp_test_dir("onnx_scan");
        fs::write(dir.join("RealESRGAN_x4plus.onnx"), b"onnx").unwrap();
        fs::write(dir.join("anime-2x.ONNX"), b"onnx").unwrap();
        fs::write(dir.join("classic-4x.param"), b"p").unwrap();
        fs::write(dir.join("classic-4x.bin"), b"b").unwrap();

        let found = scan_custom_models(&dir).unwrap();
        assert_eq!(
            found,
            vec![
                "RealESRGAN_x4plus".to_string(),
                "anime-2x".to_string(),
                "classic-4x".to_string(),
            ]
        );

        assert_eq!(
            detect_model_format(Some(&dir), "RealESRGAN_x4plus"),
            ModelFormat::Onnx
        );
        assert_eq!(
            detect_model_format(Some(&dir), "anime-2x"),
            ModelFormat::Onnx
        );
        assert_eq!(
            detect_model_format(Some(&dir), "classic-4x"),
            ModelFormat::Ncnn
        );
        assert_eq!(
            detect_model_format(Some(&dir), "upscalepeak-standard-4x"),
            ModelFormat::Ncnn
        );
        assert!(find_onnx_model_file(&dir, "ANIME-2X").is_some());

        let _ = fs::remove_dir_all(&dir);
    }
}
