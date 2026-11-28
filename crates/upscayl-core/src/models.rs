//! Built-in and custom NCNN model discovery and scale inference.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, bail};

/// The 7 built-in AI models bundled with Upscayl.
pub const BUILT_IN_MODELS: &[&str] = &[
    "upscayl-standard-4x",
    "upscayl-lite-4x",
    "high-fidelity-4x",
    "remacri-4x",
    "ultramix-balanced-4x",
    "ultrasharp-4x",
    "digital-art-4x",
];

/// Returns `true` if `model` is one of the 7 built-in models.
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

/// Scans a models folder for valid NCNN model pairs (`<name>.param` + `<name>.bin`).
///
/// Returns an error if the directory does not exist or contains no valid `.param`/`.bin` pairs.
pub fn scan_custom_models(dir: &Path) -> Result<Vec<String>> {
    if !dir.exists() || !dir.is_dir() {
        bail!(
            "Custom models folder does not exist or is not a directory: {}",
            dir.display()
        );
    }

    // Track (has_param, has_bin) per model stem so incomplete half-models are ignored.
    let mut pairs: BTreeMap<String, (bool, bool)> = BTreeMap::new();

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
        }
    }

    let models: Vec<String> = pairs
        .into_iter()
        .filter_map(|(stem, (has_param, has_bin))| {
            if has_param && has_bin {
                Some(stem)
            } else {
                None
            }
        })
        .collect();

    if models.is_empty() {
        bail!(
            "The selected folder does not contain valid model pairs (.param and .bin files): {}",
            dir.display()
        );
    }

    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_test_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "upscayl_core_models_{label}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_infer_model_scale_matches_electron_parity() {
        assert_eq!(infer_model_scale("upscayl-standard-4x"), 4);
        assert_eq!(infer_model_scale("realesrgan-x2plus"), 2);
        assert_eq!(infer_model_scale("Anime_2X_Sharp"), 2);
        assert_eq!(infer_model_scale("custom-x3-model"), 3);
        assert_eq!(infer_model_scale("fast-3x"), 3);
        assert_eq!(infer_model_scale("custom-model-no-scale"), 4);
    }

    #[test]
    fn test_built_in_models_list() {
        assert_eq!(BUILT_IN_MODELS.len(), 7);
        assert!(is_built_in_model("upscayl-standard-4x"));
        assert!(is_built_in_model("digital-art-4x"));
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
}
