//! Persistent user settings stored in `%APPDATA%\UpscalePeak\settings.json`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::args::SaveFormat;
use crate::i18n::Language;

/// UI color theme selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Persistent application settings and session counters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub language: Language,
    pub theme: ThemeMode,
    pub model: String,
    pub scale: u8,
    pub save_image_as: SaveFormat,
    pub compression: u8,
    pub gpu_id: String,
    pub tile_size: u32,
    pub tta_mode: bool,
    pub overwrite: bool,
    pub save_output_folder: bool,
    pub saved_output_folder: Option<PathBuf>,
    pub custom_models_dir: Option<PathBuf>,
    pub use_custom_width: bool,
    pub custom_width: Option<u32>,
    pub copy_metadata: bool,
    pub turn_off_notifications: bool,
    #[serde(alias = "double_upscayl")]
    pub double_upscale: bool,
    pub batch_mode: bool,
    #[serde(alias = "total_upscayls")]
    pub total_upscales: u64,
    #[serde(alias = "total_image_upscayls")]
    pub total_image_upscales: u64,
    #[serde(alias = "total_batch_upscayls")]
    pub total_batch_upscales: u64,
    #[serde(alias = "total_double_upscayls")]
    pub total_double_upscales: u64,
    #[serde(alias = "last_upscayl_duration_ms")]
    pub last_upscale_duration_ms: Option<u64>,
    #[serde(alias = "total_upscayl_duration_ms")]
    pub total_upscale_duration_ms: u64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::En,
            theme: ThemeMode::Dark,
            model: "animesharp-4x".to_string(),
            scale: 4,
            save_image_as: SaveFormat::Png,
            compression: 0,
            gpu_id: String::new(),
            tile_size: 0,
            tta_mode: false,
            overwrite: false,
            save_output_folder: false,
            saved_output_folder: None,
            custom_models_dir: None,
            use_custom_width: false,
            custom_width: None,
            copy_metadata: false,
            turn_off_notifications: false,
            double_upscale: false,
            batch_mode: false,
            total_upscales: 0,
            total_image_upscales: 0,
            total_batch_upscales: 0,
            total_double_upscales: 0,
            last_upscale_duration_ms: None,
            total_upscale_duration_ms: 0,
        }
    }
}

/// Returns `%APPDATA%\UpscalePeak\settings.json`.
pub fn settings_path() -> Result<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(appdata).join("UpscalePeak").join("settings.json"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join("UpscalePeak")
            .join("settings.json"));
    }
    bail!("Neither APPDATA nor USERPROFILE environment variable is set")
}

impl AppSettings {
    /// Loads settings from `%APPDATA%\UpscalePeak\settings.json`, returning defaults if not yet saved.
    pub fn load() -> Result<Self> {
        let path = settings_path()?;
        Self::load_from(&path)
    }

    /// Loads settings from a specific JSON file, returning defaults if the file does not exist.
    pub fn load_from(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read settings file: {}", path.display()))?;
        let parsed = serde_json::from_str(&raw)
            .with_context(|| format!("Failed to parse settings JSON: {}", path.display()))?;
        Ok(parsed)
    }

    /// Saves settings to `%APPDATA%\UpscalePeak\settings.json`.
    pub fn save(&self) -> Result<()> {
        let path = settings_path()?;
        self.save_to(&path)
    }

    /// Saves settings atomically as formatted JSON to `path`, creating parent directories as needed.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create settings directory: {}", parent.display())
            })?;
        }
        let json = serde_json::to_string_pretty(self).context("Failed to serialize settings")?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("settings.json");
        let tmp_path = path.with_file_name(format!(".{file_name}.tmp.{}", std::process::id()));
        if let Err(err) = std::fs::write(&tmp_path, &json) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err).with_context(|| {
                format!("Failed to write temporary settings file: {}", tmp_path.display())
            });
        }
        if let Err(err) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err)
                .with_context(|| format!("Failed to replace settings file: {}", path.display()));
        }
        Ok(())
    }

    /// Resets `%APPDATA%\UpscalePeak\settings.json` to default values and returns them.
    pub fn reset() -> Result<Self> {
        let path = settings_path()?;
        Self::reset_at(&path)
    }

    /// Resets `path` to default settings and returns them.
    pub fn reset_at(path: &Path) -> Result<Self> {
        let defaults = Self::default();
        defaults.save_to(path)?;
        Ok(defaults)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_settings_roundtrip_partial_and_reset() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_core_settings_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("UpscalePeak").join("settings.json");

        // Missing file returns defaults
        let initial = AppSettings::load_from(&file).unwrap();
        assert_eq!(initial, AppSettings::default());

        // Save customized settings and reload
        let mut custom = AppSettings::default();
        custom.language = Language::Id;
        custom.theme = ThemeMode::Light;
        custom.scale = 8;
        custom.save_image_as = SaveFormat::Webp;
        custom.compression = 25;
        custom.tta_mode = true;
        custom.save_to(&file).unwrap();

        let reloaded = AppSettings::load_from(&file).unwrap();
        assert_eq!(reloaded, custom);

        // Partial JSON fills remaining fields from Default
        fs::write(&file, r#"{"scale": 2, "tta_mode": true}"#).unwrap();
        let partial = AppSettings::load_from(&file).unwrap();
        assert_eq!(partial.scale, 2);
        assert!(partial.tta_mode);
        assert_eq!(partial.model, "animesharp-4x");

        // Reset restores defaults on disk
        let reset = AppSettings::reset_at(&file).unwrap();
        assert_eq!(reset, AppSettings::default());
        assert_eq!(AppSettings::load_from(&file).unwrap(), AppSettings::default());

        // Atomic save leaves no temporary sibling files behind
        let remaining: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remaining, vec!["settings.json".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_default_settings_path_ends_with_upscalepeak_json() {
        let path = settings_path().unwrap();
        assert!(path.ends_with(Path::new("UpscalePeak").join("settings.json")));
    }
}
