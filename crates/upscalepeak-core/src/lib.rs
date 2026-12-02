//! Core engine, settings, model registry, i18n, and upscaling helpers for UpscalePeak.

pub mod args;
pub mod i18n;
pub mod metadata;
pub mod models;
pub mod onnx_engine;
pub mod paths;
pub mod runner;
pub mod settings;
pub mod sysinfo;

pub use args::{
    BatchJobConfig, DoubleJobConfig, SaveFormat, SingleJobConfig, build_batch_args,
    build_batch_output_dir, build_double_pass1_args, build_double_pass2_args,
    build_output_file_path, build_single_args, is_windows_path_too_long, sanitize_gpu_id,
    validate_model_id,
};
pub use i18n::{I18nParityReport, Language, check_key_parity, tr};
pub use metadata::copy_image_metadata;
pub use models::{
    BUILT_IN_MODELS, ModelFormat, detect_model_format, find_onnx_model_file, infer_model_scale,
    is_built_in_model, scan_custom_models,
};
pub use onnx_engine::validated_image_dimensions;
pub use paths::{RuntimePaths, resolve_runtime_paths};
pub use runner::{UpscaleEvent, UpscalePeakRunner};
pub use settings::{AppSettings, ThemeMode, settings_path};
pub use sysinfo::{SystemSpecs, collect_system_info};

/// Returns the crate semantic version.
pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
