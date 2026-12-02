//! CLI argument builders and output path naming for `upscalepeak-bin.exe`.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::models::infer_model_scale;

/// Supported output image container formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SaveFormat {
    #[default]
    Png,
    Jpg,
    Webp,
}

impl SaveFormat {
    /// Returns the lowercase CLI/extension format identifier (`png`, `jpg`, `webp`).
    pub fn as_str(self) -> &'static str {
        match self {
            SaveFormat::Png => "png",
            SaveFormat::Jpg => "jpg",
            SaveFormat::Webp => "webp",
        }
    }
}

impl fmt::Display for SaveFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SaveFormat {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "png" => Ok(SaveFormat::Png),
            "jpg" | "jpeg" => Ok(SaveFormat::Jpg),
            "webp" => Ok(SaveFormat::Webp),
            other => bail!("Unsupported output image format: {other}"),
        }
    }
}

/// Configuration for a single-image upscale job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SingleJobConfig {
    pub image_path: PathBuf,
    pub output_dir: PathBuf,
    pub model: String,
    pub scale: u8,
    pub gpu_id: String,
    pub format: SaveFormat,
    pub custom_width: Option<u32>,
    pub tile_size: u32,
    pub compression: u8,
    pub tta_mode: bool,
    pub overwrite: bool,
    pub copy_metadata: bool,
}

/// Configuration for a two-pass Double Upscale job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoubleJobConfig {
    pub image_path: PathBuf,
    pub output_dir: PathBuf,
    pub model: String,
    pub scale: u8,
    pub gpu_id: String,
    pub format: SaveFormat,
    pub custom_width: Option<u32>,
    pub tile_size: u32,
    pub compression: u8,
    pub tta_mode: bool,
    pub copy_metadata: bool,
}

/// Configuration for a batch-folder upscale job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchJobConfig {
    pub batch_folder_path: PathBuf,
    pub output_dir: PathBuf,
    pub model: String,
    pub scale: u8,
    pub gpu_id: String,
    pub format: SaveFormat,
    pub custom_width: Option<u32>,
    pub tile_size: u32,
    pub compression: u8,
    pub tta_mode: bool,
    pub copy_metadata: bool,
}

fn normalized_custom_width(custom_width: Option<u32>) -> Option<u32> {
    custom_width.filter(|&w| w > 0)
}

/// Builds the output file path for single and double upscale runs:
/// `<output_dir>\<stem>_upscalepeak_<customWidthpx|scalex>_<model>.<ext>`.
pub fn build_output_file_path(
    image_path: &Path,
    output_dir: &Path,
    model: &str,
    scale: u8,
    custom_width: Option<u32>,
    format: SaveFormat,
) -> PathBuf {
    let stem = image_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    let size_part = match normalized_custom_width(custom_width) {
        Some(width) => format!("{width}px_"),
        None => format!("{scale}x_"),
    };
    let filename = format!("{stem}_upscalepeak_{size_part}{model}.{}", format.as_str());
    output_dir.join(filename)
}

/// Builds the output subdirectory path for batch folder upscaling:
/// `<output_dir>\upscalepeak_<fmt>_<model>_<customWidthpx|scalex>`.
pub fn build_batch_output_dir(
    output_dir: &Path,
    model: &str,
    scale: u8,
    custom_width: Option<u32>,
    format: SaveFormat,
) -> PathBuf {
    let size_part = match normalized_custom_width(custom_width) {
        Some(width) => format!("{width}px"),
        None => format!("{scale}x"),
    };
    let folder_name = format!("upscalepeak_{}_{model}_{size_part}", format.as_str());
    output_dir.join(folder_name)
}

/// Returns `true` when `path` reaches or exceeds the classic 255-character Windows path limit.
pub fn is_windows_path_too_long(path: &Path) -> bool {
    path.to_string_lossy().encode_utf16().count() >= 255
}

/// Validates and normalizes `gpu_id` for CLI / DirectML selection.
///
/// Accepts empty/whitespace (`Some("")`), `"cpu"` (case-insensitive -> `Some("cpu")`),
/// or comma-separated non-negative GPU indices (`"0"`, `"0, 1"` -> `Some("0,1")`).
/// Returns `None` for malformed tokens or flag-injection attempts.
pub fn sanitize_gpu_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    if trimmed.eq_ignore_ascii_case("cpu") {
        return Some("cpu".to_string());
    }

    let mut normalized = Vec::new();
    for part in trimmed.split(',') {
        let tok = part.trim();
        if tok.is_empty() || !tok.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let parsed: u32 = tok.parse().ok()?;
        normalized.push(parsed.to_string());
    }
    if normalized.is_empty() {
        None
    } else {
        Some(normalized.join(","))
    }
}

/// Validates that a model identifier is a safe single path component without traversal or flag prefixes.
pub fn validate_model_id(model: &str) -> Result<()> {
    let trimmed = model.trim();
    if trimmed.is_empty() || trimmed != model {
        bail!("Invalid model identifier");
    }
    if trimmed.starts_with('-')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.contains('\0')
        || trimmed.contains("..")
    {
        bail!("Unsafe model identifier: {model}");
    }
    Ok(())
}

struct CommonArgSpec<'a> {
    input: &'a Path,
    output: &'a Path,
    models_dir: &'a Path,
    model: &'a str,
    scale: u8,
    gpu_id: &'a str,
    format: SaveFormat,
    custom_width: Option<u32>,
    tile_size: u32,
    compression: u8,
    tta_mode: bool,
    apply_final_output_flags: bool,
}

fn assemble_args(spec: CommonArgSpec<'_>) -> Vec<String> {
    let width = normalized_custom_width(spec.custom_width);
    let model_scale = infer_model_scale(spec.model);
    let include_scale = model_scale != spec.scale && width.is_none();

    let mut args = Vec::with_capacity(20);
    args.push("-i".to_string());
    args.push(spec.input.to_string_lossy().into_owned());
    args.push("-o".to_string());
    args.push(spec.output.to_string_lossy().into_owned());

    if include_scale {
        args.push("-s".to_string());
        args.push(spec.scale.to_string());
    }

    args.push("-m".to_string());
    args.push(spec.models_dir.to_string_lossy().into_owned());
    args.push("-n".to_string());
    args.push(spec.model.to_string());

    if let Some(sanitized_gpu) = sanitize_gpu_id(spec.gpu_id) {
        if !sanitized_gpu.is_empty() && sanitized_gpu != "cpu" {
            args.push("-g".to_string());
            args.push(sanitized_gpu);
        }
    }

    args.push("-f".to_string());
    args.push(spec.format.as_str().to_string());

    if spec.apply_final_output_flags {
        if let Some(w) = width {
            args.push("-w".to_string());
            args.push(w.to_string());
        }
        args.push("-c".to_string());
        args.push(spec.compression.to_string());
    }

    if spec.tile_size > 0 {
        args.push("-t".to_string());
        args.push(spec.tile_size.to_string());
    }

    if spec.apply_final_output_flags && spec.tta_mode {
        args.push("-x".to_string());
    }

    args
}

/// Builds CLI arguments for a single-image upscale invocation.
pub fn build_single_args(job: &SingleJobConfig, models_dir: &Path, out_file: &Path) -> Vec<String> {
    assemble_args(CommonArgSpec {
        input: &job.image_path,
        output: out_file,
        models_dir,
        model: &job.model,
        scale: job.scale,
        gpu_id: &job.gpu_id,
        format: job.format,
        custom_width: job.custom_width,
        tile_size: job.tile_size,
        compression: job.compression,
        tta_mode: job.tta_mode,
        apply_final_output_flags: true,
    })
}

/// Builds CLI arguments for Pass 1 of Double Upscale (omits `-w`, `-c`, and `-x`).
pub fn build_double_pass1_args(
    job: &DoubleJobConfig,
    models_dir: &Path,
    out_file: &Path,
) -> Vec<String> {
    assemble_args(CommonArgSpec {
        input: &job.image_path,
        output: out_file,
        models_dir,
        model: &job.model,
        scale: job.scale,
        gpu_id: &job.gpu_id,
        format: job.format,
        custom_width: job.custom_width,
        tile_size: job.tile_size,
        compression: job.compression,
        tta_mode: job.tta_mode,
        apply_final_output_flags: false,
    })
}

/// Builds CLI arguments for Pass 2 of Double Upscale (`-i out_file -o out_file` with `-w`, `-c`, `-x`).
pub fn build_double_pass2_args(
    job: &DoubleJobConfig,
    models_dir: &Path,
    out_file: &Path,
) -> Vec<String> {
    assemble_args(CommonArgSpec {
        input: out_file,
        output: out_file,
        models_dir,
        model: &job.model,
        scale: job.scale,
        gpu_id: &job.gpu_id,
        format: job.format,
        custom_width: job.custom_width,
        tile_size: job.tile_size,
        compression: job.compression,
        tta_mode: job.tta_mode,
        apply_final_output_flags: true,
    })
}

/// Builds CLI arguments for a batch folder upscale invocation.
pub fn build_batch_args(job: &BatchJobConfig, models_dir: &Path, out_dir: &Path) -> Vec<String> {
    assemble_args(CommonArgSpec {
        input: &job.batch_folder_path,
        output: out_dir,
        models_dir,
        model: &job.model,
        scale: job.scale,
        gpu_id: &job.gpu_id,
        format: job.format,
        custom_width: job.custom_width,
        tile_size: job.tile_size,
        compression: job.compression,
        tta_mode: job.tta_mode,
        apply_final_output_flags: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_output_naming_parity() {
        let img = Path::new(r"C:\Photos\my photo (1).jpeg");
        let out = Path::new(r"C:\Output");
        assert_eq!(
            build_output_file_path(img, out, "upscalepeak-standard-4x", 4, None, SaveFormat::Png),
            PathBuf::from(r"C:\Output\my photo (1)_upscalepeak_4x_upscalepeak-standard-4x.png")
        );
        assert_eq!(
            build_output_file_path(img, out, "remacri-4x", 4, Some(2048), SaveFormat::Jpg),
            PathBuf::from(r"C:\Output\my photo (1)_upscalepeak_2048px_remacri-4x.jpg")
        );
        assert_eq!(
            build_batch_output_dir(out, "upscalepeak-lite-4x", 2, None, SaveFormat::Webp),
            PathBuf::from(r"C:\Output\upscalepeak_webp_upscalepeak-lite-4x_2x")
        );
        assert_eq!(
            build_batch_output_dir(out, "upscalepeak-lite-4x", 4, Some(1920), SaveFormat::Png),
            PathBuf::from(r"C:\Output\upscalepeak_png_upscalepeak-lite-4x_1920px")
        );
    }

    #[test]
    fn test_single_args_scale_suppression_and_flags() {
        let models_dir = Path::new(r"C:\UpscalePeak\models");
        let out_file = Path::new(r"C:\Out\cat_upscalepeak_4x_upscalepeak-standard-4x.png");
        let job = SingleJobConfig {
            image_path: PathBuf::from(r"C:\In\cat.png"),
            output_dir: PathBuf::from(r"C:\Out"),
            model: "upscalepeak-standard-4x".into(),
            scale: 4,
            gpu_id: "0,1".into(),
            format: SaveFormat::Png,
            custom_width: None,
            tile_size: 256,
            compression: 15,
            tta_mode: true,
            overwrite: false,
            copy_metadata: true,
        };
        let args = build_single_args(&job, models_dir, out_file);
        assert!(!args.contains(&"-s".to_string()));
        assert_eq!(
            args,
            vec![
                "-i",
                r"C:\In\cat.png",
                "-o",
                r"C:\Out\cat_upscalepeak_4x_upscalepeak-standard-4x.png",
                "-m",
                r"C:\UpscalePeak\models",
                "-n",
                "upscalepeak-standard-4x",
                "-g",
                "0,1",
                "-f",
                "png",
                "-c",
                "15",
                "-t",
                "256",
                "-x",
            ]
        );

        let mut job_scale_2 = job.clone();
        job_scale_2.scale = 2;
        let args_2 = build_single_args(&job_scale_2, models_dir, out_file);
        let idx = args_2.iter().position(|a| a == "-s").unwrap();
        assert_eq!(args_2[idx + 1], "2");
    }

    #[test]
    fn test_double_pass1_and_pass2_args() {
        let models_dir = Path::new(r"C:\UpscalePeak\models");
        let out_file = Path::new(r"C:\Out\pic_upscalepeak_1024px_upscalepeak-standard-4x.jpg");
        let job = DoubleJobConfig {
            image_path: PathBuf::from(r"C:\In\pic.jpg"),
            output_dir: PathBuf::from(r"C:\Out"),
            model: "upscalepeak-standard-4x".into(),
            scale: 8,
            gpu_id: String::new(),
            format: SaveFormat::Jpg,
            custom_width: Some(1024),
            tile_size: 128,
            compression: 20,
            tta_mode: true,
            copy_metadata: false,
        };

        let p1 = build_double_pass1_args(&job, models_dir, out_file);
        assert!(!p1.contains(&"-w".to_string()));
        assert!(!p1.contains(&"-c".to_string()));
        assert!(!p1.contains(&"-x".to_string()));
        assert!(!p1.contains(&"-s".to_string()));
        assert!(!p1.contains(&"-g".to_string()));
        assert!(p1.contains(&"-t".to_string()));
        assert_eq!(p1[1], r"C:\In\pic.jpg");
        assert_eq!(p1[3], r"C:\Out\pic_upscalepeak_1024px_upscalepeak-standard-4x.jpg");

        let p2 = build_double_pass2_args(&job, models_dir, out_file);
        assert_eq!(p2[1], r"C:\Out\pic_upscalepeak_1024px_upscalepeak-standard-4x.jpg");
        assert_eq!(p2[3], r"C:\Out\pic_upscalepeak_1024px_upscalepeak-standard-4x.jpg");
        assert!(p2.contains(&"-w".to_string()));
        assert!(p2.contains(&"-c".to_string()));
        assert!(p2.contains(&"-x".to_string()));
        assert!(!p2.contains(&"-s".to_string()));
    }

    #[test]
    fn test_batch_and_path_length_check() {
        let models_dir = Path::new(r"C:\Models");
        let out_dir = Path::new(r"C:\Out\upscalepeak_webp_upscalepeak-lite-4x_2x");
        let job = BatchJobConfig {
            batch_folder_path: PathBuf::from(r"C:\Batch Input\日本語"),
            output_dir: PathBuf::from(r"C:\Out"),
            model: "upscalepeak-lite-4x".into(),
            scale: 2,
            gpu_id: String::new(),
            format: SaveFormat::Webp,
            custom_width: None,
            tile_size: 0,
            compression: 0,
            tta_mode: false,
            copy_metadata: true,
        };
        let args = build_batch_args(&job, models_dir, out_dir);
        assert!(args.contains(&"-s".to_string()));
        assert!(!args.contains(&"-t".to_string()));
        assert!(!args.contains(&"-x".to_string()));
        assert_eq!(args[1], r"C:\Batch Input\日本語");

        let long_path = PathBuf::from(format!("C:\\{}", "a".repeat(255)));
        assert!(is_windows_path_too_long(&long_path));
        assert!(!is_windows_path_too_long(Path::new(r"C:\short.png")));
    }

    #[test]
    fn test_sanitize_gpu_id_and_validate_model_id() {
        assert_eq!(sanitize_gpu_id(""), Some(String::new()));
        assert_eq!(sanitize_gpu_id("  0, 1 "), Some("0,1".to_string()));
        assert_eq!(sanitize_gpu_id("CPU"), Some("cpu".to_string()));
        assert_eq!(sanitize_gpu_id("0 --help"), None);
        assert_eq!(sanitize_gpu_id("-i evil"), None);
        assert_eq!(sanitize_gpu_id("0;calc"), None);

        assert!(validate_model_id("realesr-general-wdn-v3-4x").is_ok());
        assert!(validate_model_id("4x_NMKD-Siax_200k").is_ok());
        assert!(validate_model_id("../secret").is_err());
        assert!(validate_model_id("sub/model").is_err());
        assert!(validate_model_id(r"sub\model").is_err());
        assert!(validate_model_id("").is_err());
    }
}
