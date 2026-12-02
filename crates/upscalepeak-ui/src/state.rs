use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{Result, bail};
use gpui::{App, Context, ImgResourceLoader, Resource};
use upscalepeak_core::{
    AppSettings, BUILT_IN_MODELS, BatchJobConfig, DoubleJobConfig, Language, RuntimePaths,
    SaveFormat, SingleJobConfig, SystemSpecs, ThemeMode, UpscaleEvent, UpscalePeakRunner,
    collect_system_info, is_built_in_model, resolve_runtime_paths, scan_custom_models, tr,
    validated_image_dimensions,
};

use crate::clipboard::is_supported_image_path;
use crate::notifications::send_system_notification;

const MAX_LOG_LINES: usize = 500;
const MAX_TOASTS: usize = 4;

/// Active comparison viewport mode when viewing an upscaled image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Slider,
    Lens,
}

/// Active tab in the left control sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub enum SidebarTab {
    #[default]
    Workflow,
    Settings,
}

/// Severity tone for in-app toast banners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

/// Non-intrusive notification banner queued inside [`UpscalePeakState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastMessage {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
}

/// Pixel dimensions for input and predicted/actual output images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageDimensions {
    pub width: u32,
    pub height: u32,
}

/// Live progress snapshot for an active upscale job.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JobProgress {
    pub active: bool,
    pub percent: f32,
    pub phase: String,
    pub batch_completed: usize,
    pub is_double: bool,
    pub pass: u8,
}

/// Central GPUI state store for settings, active inputs, runner progress, logs, stats, and toasts.
#[allow(dead_code)]
pub struct UpscalePeakState {
    pub settings: AppSettings,
    pub settings_path: Option<PathBuf>,
    persist_to_appdata: bool,
    pub runtime_paths: Option<RuntimePaths>,
    pub runtime_error: Option<String>,
    pub system_specs: SystemSpecs,
    pub custom_models: Vec<String>,
    pub available_models: Vec<String>,
    pub selected_image: Option<PathBuf>,
    pub selected_image_dims: Option<ImageDimensions>,
    pub selected_batch_dir: Option<PathBuf>,
    pub output_dir: Option<PathBuf>,
    pub last_output_path: Option<PathBuf>,
    pub upscaled_image_dims: Option<ImageDimensions>,
    pub view_mode: ViewMode,
    pub sidebar_tab: SidebarTab,
    pub sidebar_collapsed: bool,
    pub model_picker_open: bool,
    pub runner: UpscalePeakRunner,
    pub progress: JobProgress,
    pub logs: Vec<String>,
    pub toasts: Vec<ToastMessage>,
    pub active_job_started_at: Option<Instant>,
    pub show_jpg_recommendation: bool,
    pending_asset_evictions: Vec<PathBuf>,
    next_toast_id: u64,
}

impl UpscalePeakState {
    /// Initializes application state from disk settings, runtime binary paths, and host specs.
    pub fn new() -> Self {
        let mut logs = Vec::new();
        let settings = match AppSettings::load() {
            Ok(s) => s,
            Err(err) => {
                logs.push(format!("Warning: failed to load settings, using defaults: {err:#}"));
                AppSettings::default()
            }
        };

        let (runtime_paths, runtime_error) = match resolve_runtime_paths() {
            Ok(paths) => (Some(paths), None),
            Err(err) => {
                let msg = format!("{err:#}");
                logs.push(format!("Runtime path warning: {msg}"));
                (None, Some(msg))
            }
        };

        let system_specs = collect_system_info();
        let output_dir = if settings.save_output_folder {
            settings.saved_output_folder.clone()
        } else {
            None
        };

        let mut state = Self {
            settings,
            settings_path: None,
            persist_to_appdata: true,
            runtime_paths,
            runtime_error,
            system_specs,
            custom_models: Vec::new(),
            available_models: BUILT_IN_MODELS.iter().map(|m| (*m).to_string()).collect(),
            selected_image: None,
            selected_image_dims: None,
            selected_batch_dir: None,
            output_dir,
            last_output_path: None,
            upscaled_image_dims: None,
            view_mode: ViewMode::Slider,
            sidebar_tab: SidebarTab::Workflow,
            sidebar_collapsed: false,
            model_picker_open: false,
            runner: UpscalePeakRunner::new(),
            progress: JobProgress::default(),
            logs,
            toasts: Vec::new(),
            active_job_started_at: None,
            show_jpg_recommendation: false,
            pending_asset_evictions: Vec::new(),
            next_toast_id: 1,
        };

        state.init_models_from_settings();

        state
    }

    /// Creates an isolated state instance for unit tests without touching `%APPDATA%`.
    #[cfg(test)]
    pub fn with_settings_for_test(settings: AppSettings, settings_path: Option<PathBuf>) -> Self {
        let persist = settings_path.is_some();
        let output_dir = if settings.save_output_folder {
            settings.saved_output_folder.clone()
        } else {
            None
        };
        Self {
            settings,
            settings_path,
            persist_to_appdata: persist,
            runtime_paths: None,
            runtime_error: None,
            system_specs: SystemSpecs {
                os_name: "Windows".to_string(),
                os_version: "11".to_string(),
                arch: "x86_64".to_string(),
                cpu_brand: "Test CPU".to_string(),
                cpu_cores: 8,
                total_memory_mb: 16384,
                gpus: vec!["Test GPU".to_string()],
            },
            custom_models: Vec::new(),
            available_models: BUILT_IN_MODELS.iter().map(|m| (*m).to_string()).collect(),
            selected_image: None,
            selected_image_dims: None,
            selected_batch_dir: None,
            output_dir,
            last_output_path: None,
            upscaled_image_dims: None,
            view_mode: ViewMode::Slider,
            sidebar_tab: SidebarTab::Workflow,
            sidebar_collapsed: false,
            model_picker_open: false,
            runner: UpscalePeakRunner::new(),
            progress: JobProgress::default(),
            logs: Vec::new(),
            toasts: Vec::new(),
            active_job_started_at: None,
            show_jpg_recommendation: false,
            pending_asset_evictions: Vec::new(),
            next_toast_id: 1,
        }
    }

    pub(crate) fn init_models_from_settings(&mut self) {
        if let Some(custom_dir) = self.settings.custom_models_dir.clone() {
            if let Err(err) = self.load_custom_models(&custom_dir) {
                self.push_log(format!("Custom models warning: {err:#}"));
            }
        }
        if self.ensure_valid_selected_model() {
            self.persist_settings_logged();
        }
    }

    /// Translates `key` using the currently active [`Language`].
    pub fn t(&self, key: &str) -> &'static str {
        tr(self.settings.language, key)
    }

    /// Saves current settings to the configured test path or `%APPDATA%\UpscalePeak\settings.json`.
    pub fn save_settings(&mut self) -> Result<()> {
        if let Some(path) = self.settings_path.as_deref() {
            self.settings.save_to(path)
        } else if self.persist_to_appdata {
            self.settings.save()
        } else {
            Ok(())
        }
    }

    /// Logs persistence failures instead of silently dropping errors.
    pub fn persist_settings_logged(&mut self) {
        if let Err(err) = self.save_settings() {
            self.push_log(format!("Warning: failed to save settings: {err:#}"));
        }
    }

    /// Updates output image format, clearing JPG recommendation banner once JPG is chosen.
    pub fn set_save_format(&mut self, format: SaveFormat) {
        self.settings.save_image_as = format;
        if format == SaveFormat::Jpg {
            self.show_jpg_recommendation = false;
        }
        self.persist_settings_logged();
    }

    /// Toggles EXIF/metadata preservation and triggers JPG recommendation when enabled on PNG/WEBP.
    pub fn toggle_copy_metadata(&mut self, enabled: bool) {
        self.settings.copy_metadata = enabled;
        self.show_jpg_recommendation =
            enabled && self.settings.save_image_as != SaveFormat::Jpg;
        self.persist_settings_logged();
    }

    /// Validates image extension, magic-byte header, and safe bounds, then sets [`Self::selected_image`].
    pub fn load_image_from_path(&mut self, path: PathBuf) -> Result<()> {
        if !is_supported_image_path(&path) {
            bail!("{}", self.t("ERRORS.INVALID_IMAGE_ERROR.DESCRIPTION"));
        }
        if !path.is_file() {
            bail!("Image file does not exist: {}", path.display());
        }
        let (width, height) = validated_image_dimensions(&path)?;
        let dims = Some(ImageDimensions { width, height });
        self.push_log(format!("Loaded image: {}", path.display()));
        self.set_selected_image(path, dims);
        Ok(())
    }

    /// Validates preconditions before starting an upscale job, returning `(title_key, desc_key)`.
    pub fn validate_ready_to_upscale(&self) -> std::result::Result<(), (&'static str, &'static str)> {
        if self.settings.batch_mode {
            if self.selected_batch_dir.is_none() {
                return Err((
                    "APP.FILE_SELECTION.BATCH_MODE_TYPE",
                    "APP.RIGHT_PANE_INFO.SELECT_FOLDER",
                ));
            }
        } else if self.selected_image.is_none() {
            return Err((
                "ERRORS.NO_IMAGE_ERROR.TITLE",
                "ERRORS.NO_IMAGE_ERROR.DESCRIPTION",
            ));
        }

        if self.effective_output_dir().is_none() {
            return Err((
                "ERRORS.NO_OUTPUT_FOLDER_ERROR.TITLE",
                "ERRORS.NO_OUTPUT_FOLDER_ERROR.DESCRIPTION",
            ));
        }

        if self.runtime_paths.is_none() {
            return Err((
                "ERRORS.EXCEPTION_ERROR.TITLE",
                "ERRORS.EXCEPTION_ERROR.DESCRIPTION",
            ));
        }

        Ok(())
    }

    /// Formats `W×H → W_out×H_out` resolution preview text.
    pub fn format_resolution_preview(input: ImageDimensions, output: ImageDimensions) -> String {
        format!("{}×{} → {}×{}", input.width, input.height, output.width, output.height)
    }

    /// Selects the active AI model identifier and persists settings.
    pub fn set_model(&mut self, model: impl Into<String>) {
        self.settings.model = model.into();
        self.persist_settings_logged();
    }

    /// Updates upscale factor (`1..=16`) and persists settings.
    pub fn set_scale(&mut self, scale: u8) {
        self.settings.scale = scale.clamp(1, 16);
        self.persist_settings_logged();
    }

    /// Updates Double UpscalePeak toggle (ignored in batch mode) and persists settings.
    pub fn set_double_upscale(&mut self, enabled: bool) {
        self.settings.double_upscale = enabled && !self.settings.batch_mode;
        self.persist_settings_logged();
    }

    /// Updates lossy/lossless compression slider (`0..=100`) and persists settings.
    pub fn set_compression(&mut self, compression: u8) {
        self.settings.compression = compression.min(100);
        self.persist_settings_logged();
    }

    /// Updates custom width enablement and persists settings.
    pub fn set_use_custom_width(&mut self, enabled: bool) {
        self.settings.use_custom_width = enabled;
        self.persist_settings_logged();
    }

    /// Parses and applies custom output width from numeric input text.
    pub fn set_custom_width_text(&mut self, raw: &str) {
        self.settings.custom_width = raw.trim().parse::<u32>().ok().filter(|&w| w > 0);
        self.persist_settings_logged();
    }

    /// Updates Vulkan GPU ID selection string and persists settings.
    pub fn set_gpu_id(&mut self, gpu_id: impl Into<String>) {
        self.settings.gpu_id = gpu_id.into().trim().to_string();
        self.persist_settings_logged();
    }

    /// Parses and applies custom tile size (`0` = automatic) from numeric input text.
    pub fn set_tile_size_text(&mut self, raw: &str) {
        self.settings.tile_size = raw.trim().parse::<u32>().unwrap_or(0);
        self.persist_settings_logged();
    }

    /// Updates TTA mode toggle and persists settings.
    pub fn set_tta_mode(&mut self, enabled: bool) {
        self.settings.tta_mode = enabled;
        self.persist_settings_logged();
    }

    /// Updates overwrite toggle and persists settings.
    pub fn set_overwrite(&mut self, enabled: bool) {
        self.settings.overwrite = enabled;
        self.persist_settings_logged();
    }

    /// Updates remember-output-folder toggle and synchronizes `saved_output_folder`.
    pub fn set_save_output_folder(&mut self, enabled: bool) {
        self.settings.save_output_folder = enabled;
        if enabled {
            if let Some(dir) = self.output_dir.clone() {
                self.settings.saved_output_folder = Some(dir);
            }
        } else {
            self.settings.saved_output_folder = None;
        }
        self.persist_settings_logged();
    }

    /// Updates turn-off-notifications toggle and persists settings.
    pub fn set_turn_off_notifications(&mut self, turn_off: bool) {
        self.settings.turn_off_notifications = turn_off;
        self.persist_settings_logged();
    }

    /// Clears custom models folder and reverts to built-in models if a custom model was active.
    pub fn clear_custom_models(&mut self) {
        self.settings.custom_models_dir = None;
        self.custom_models.clear();
        self.rebuild_available_models();
        self.ensure_valid_selected_model();
        self.persist_settings_logged();
    }

    /// Resets settings to defaults on disk and in memory.
    #[allow(dead_code)]
    pub fn reset_settings(&mut self) -> Result<()> {
        let defaults = if let Some(path) = self.settings_path.as_deref() {
            AppSettings::reset_at(path)?
        } else if self.persist_to_appdata {
            AppSettings::reset()?
        } else {
            AppSettings::default()
        };
        self.settings = defaults;
        self.custom_models.clear();
        self.rebuild_available_models();
        self.ensure_valid_selected_model();
        self.output_dir = None;
        self.show_jpg_recommendation = false;
        Ok(())
    }

    /// Updates theme selection and persists if configured.
    pub fn set_theme(&mut self, theme: ThemeMode) {
        self.settings.theme = theme;
        self.persist_settings_logged();
    }

    /// Updates UI language and persists if configured.
    pub fn set_language(&mut self, language: Language) {
        self.settings.language = language;
        self.persist_settings_logged();
    }

    /// Switches between single-image and batch-folder modes, clearing incompatible double-upscalepeak state.
    pub fn set_batch_mode(&mut self, batch_mode: bool) {
        if self.settings.batch_mode == batch_mode {
            return;
        }
        self.settings.batch_mode = batch_mode;
        if batch_mode {
            self.settings.double_upscale = false;
        }
        self.last_output_path = None;
        self.upscaled_image_dims = None;
        self.persist_settings_logged();
    }

    /// Selects a single input image and clears prior output state.
    pub fn set_selected_image(&mut self, path: PathBuf, dims: Option<ImageDimensions>) {
        self.queue_asset_eviction(path.clone());
        self.selected_image = Some(path);
        self.selected_image_dims = dims;
        self.last_output_path = None;
        self.upscaled_image_dims = None;
    }

    /// Selects a batch input directory and clears prior output state.
    pub fn set_selected_batch_dir(&mut self, dir: PathBuf) {
        self.selected_batch_dir = Some(dir);
        self.last_output_path = None;
        self.upscaled_image_dims = None;
    }

    /// Sets the explicit output folder and remembers it when `save_output_folder` is enabled.
    pub fn set_output_dir(&mut self, dir: PathBuf) {
        self.output_dir = Some(dir.clone());
        if self.settings.save_output_folder {
            self.settings.saved_output_folder = Some(dir);
            self.persist_settings_logged();
        }
    }

    /// Returns the effective output folder: explicit selection -> saved folder -> input parent/folder.
    pub fn effective_output_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = self.output_dir.as_ref() {
            return Some(dir.clone());
        }
        if self.settings.save_output_folder {
            if let Some(saved) = self.settings.saved_output_folder.as_ref() {
                return Some(saved.clone());
            }
        }
        if self.settings.batch_mode {
            self.selected_batch_dir.clone()
        } else {
            self.selected_image
                .as_ref()
                .and_then(|p| p.parent().filter(|parent| !parent.as_os_str().is_empty()).map(Path::to_path_buf))
        }
    }

    /// Computes expected output pixel dimensions based on input dimensions, scale, double mode, or custom width.
    #[allow(dead_code)]
    pub fn predicted_output_dims(&self) -> Option<ImageDimensions> {
        let dims = self.selected_image_dims?;
        if self.settings.use_custom_width {
            if let Some(width) = self.settings.custom_width.filter(|&w| w > 0) {
                let height = ((dims.height as u64 * width as u64 + (dims.width as u64 / 2))
                    / dims.width.max(1) as u64)
                    .max(1) as u32;
                return Some(ImageDimensions { width, height });
            }
        }

        let scale = self.settings.scale.max(1) as u32;
        let factor = if self.settings.double_upscale && !self.settings.batch_mode {
            scale.saturating_mul(scale)
        } else {
            scale
        };
        Some(ImageDimensions {
            width: dims.width.saturating_mul(factor),
            height: dims.height.saturating_mul(factor),
        })
    }

    /// Scans `dir` for `.param`/`.bin` pairs and updates [`Self::available_models`].
    pub fn load_custom_models(&mut self, dir: &Path) -> Result<Vec<String>> {
        let found = scan_custom_models(dir)?;
        self.custom_models = found.clone();
        self.settings.custom_models_dir = Some(dir.to_path_buf());
        self.rebuild_available_models();
        self.ensure_valid_selected_model();
        self.persist_settings_logged();
        Ok(found)
    }

    fn ensure_valid_selected_model(&mut self) -> bool {
        if self.available_models.contains(&self.settings.model) {
            return false;
        }
        let previous = self.settings.model.clone();
        self.settings.model = BUILT_IN_MODELS[0].to_string();
        self.push_log(format!(
            "Selected model '{previous}' is unavailable; reset to '{}'",
            self.settings.model
        ));
        true
    }

    fn queue_asset_eviction(&mut self, path: PathBuf) {
        if !self.pending_asset_evictions.contains(&path) {
            self.pending_asset_evictions.push(path);
        }
    }

    /// Evicts any pending file-backed image paths from GPUI's [`ImgResourceLoader`] cache.
    pub fn flush_asset_evictions(&mut self, cx: &mut App) {
        for path in self.pending_asset_evictions.drain(..) {
            let res = Resource::Path(Arc::from(path.as_path()));
            cx.remove_asset::<ImgResourceLoader>(&res);
        }
    }

    #[cfg(test)]
    pub fn pending_asset_evictions(&self) -> &[PathBuf] {
        &self.pending_asset_evictions
    }

    /// Resolves effective [`RuntimePaths`], switching `models_dir` to `custom_models_dir` for custom models.
    pub fn resolve_effective_runtime_paths(&self) -> Result<RuntimePaths> {
        let mut paths = match self.runtime_paths.clone() {
            Some(p) => p,
            None => {
                let msg = self
                    .runtime_error
                    .clone()
                    .unwrap_or_else(|| "Missing upscalepeak-bin.exe runtime paths".to_string());
                bail!(msg);
            }
        };

        if !is_built_in_model(&self.settings.model) {
            let Some(custom_dir) = self.settings.custom_models_dir.clone() else {
                bail!(
                    "Custom model '{}' is selected, but no custom models folder is configured.",
                    self.settings.model
                );
            };
            if !custom_dir.is_dir() {
                bail!(
                    "Custom models folder does not exist: {}",
                    custom_dir.display()
                );
            }
            paths.models_dir = custom_dir;
        }

        Ok(paths)
    }

    fn rebuild_available_models(&mut self) {
        let mut models: Vec<String> = BUILT_IN_MODELS.iter().map(|m| (*m).to_string()).collect();
        for m in &self.custom_models {
            if !models.contains(m) {
                models.push(m.clone());
            }
        }
        self.available_models = models;
    }

    /// Appends a diagnostic log line to the bounded in-memory log buffer.
    pub fn push_log(&mut self, line: impl Into<String>) {
        if self.logs.len() >= MAX_LOG_LINES {
            let excess = self.logs.len() + 1 - MAX_LOG_LINES;
            self.logs.drain(0..excess);
        }
        self.logs.push(line.into());
    }

    /// Returns all logs joined by newlines for clipboard copying.
    #[allow(dead_code)]
    pub fn formatted_logs(&self) -> String {
        self.logs.join("\n")
    }

    /// Enqueues a toast banner and returns its assigned ID.
    pub fn push_toast(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> u64 {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        if self.toasts.len() >= MAX_TOASTS {
            self.toasts.remove(0);
        }
        self.toasts.push(ToastMessage {
            id,
            kind,
            title: title.into(),
            body: body.into(),
        });
        id
    }

    /// Dismisses a toast banner by ID.
    pub fn dismiss_toast(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    /// Returns mean upscale duration across completed runs, if any.
    #[allow(dead_code)]
    pub fn average_upscale_duration_ms(&self) -> Option<u64> {
        if self.settings.total_upscales == 0 {
            None
        } else {
            Some(self.settings.total_upscale_duration_ms / self.settings.total_upscales)
        }
    }

    /// Applies a single [`UpscaleEvent`] from [`UpscalePeakRunner`] to progress, logs, stats, and toasts.
    pub fn apply_upscale_event(&mut self, event: UpscaleEvent) {
        match event {
            UpscaleEvent::Started => {
                self.progress = JobProgress {
                    active: true,
                    percent: 0.0,
                    phase: "processing".to_string(),
                    batch_completed: 0,
                    is_double: self.settings.double_upscale && !self.settings.batch_mode,
                    pass: 1,
                };
                self.active_job_started_at = Some(Instant::now());
                self.push_log(format!(
                    "Upscale started (model={}, scale={}x, batch={})",
                    self.settings.model, self.settings.scale, self.settings.batch_mode
                ));
            }
            UpscaleEvent::Progress(pct) => {
                self.progress.percent = pct.clamp(0.0, 100.0);
            }
            UpscaleEvent::Phase(phase) => {
                if phase == "pass2" {
                    self.progress.pass = 2;
                } else if phase == "pass1" {
                    self.progress.pass = 1;
                }
                self.progress.phase = phase.clone();
                self.push_log(format!("Phase: {phase}"));
            }
            UpscaleEvent::BatchFileDone => {
                self.progress.batch_completed += 1;
                self.push_log(format!(
                    "Batch file completed (total={})",
                    self.progress.batch_completed
                ));
            }
            UpscaleEvent::Warning(msg) => {
                self.push_log(format!("Warning: {msg}"));
                let title = self.t("WARNING.GENERIC_WARNING.TITLE").to_string();
                self.push_toast(ToastKind::Warning, title, msg);
            }
            UpscaleEvent::MetadataWarning(msg) => {
                self.push_log(format!("Metadata warning: {msg}"));
                let title = self.t("ERRORS.METADATA_ERROR.TITLE").to_string();
                self.push_toast(ToastKind::Warning, title, msg);
            }
            UpscaleEvent::Done(out_path) => {
                self.progress.active = false;
                self.progress.percent = 100.0;
                self.last_output_path = Some(out_path.clone());
                if !self.settings.batch_mode {
                    self.queue_asset_eviction(out_path.clone());
                    if let Some(src) = self.selected_image.clone() {
                        self.queue_asset_eviction(src);
                    }
                }
                if let Some(started) = self.active_job_started_at.take() {
                    let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
                    self.settings.last_upscale_duration_ms = Some(elapsed_ms);
                    self.settings.total_upscale_duration_ms =
                        self.settings.total_upscale_duration_ms.saturating_add(elapsed_ms);
                }
                self.settings.total_upscales = self.settings.total_upscales.saturating_add(1);
                if self.settings.batch_mode {
                    self.settings.total_batch_upscales =
                        self.settings.total_batch_upscales.saturating_add(1);
                } else {
                    self.settings.total_image_upscales =
                        self.settings.total_image_upscales.saturating_add(1);
                    if self.progress.is_double {
                        self.settings.total_double_upscales =
                            self.settings.total_double_upscales.saturating_add(1);
                    }
                }
                if !self.settings.batch_mode {
                    self.upscaled_image_dims = image::image_dimensions(&out_path)
                        .ok()
                        .map(|(width, height)| ImageDimensions { width, height });
                }
                self.persist_settings_logged();
                self.push_log(format!("Done: {}", out_path.display()));
                let title = self.t("APP.PROGRESS.SUCCESS_TITLE").to_string();
                self.push_toast(ToastKind::Success, title, out_path.display().to_string());
            }
            UpscaleEvent::Error(msg) => {
                self.progress.active = false;
                self.active_job_started_at = None;
                self.push_log(format!("Error: {msg}"));
                let lower = msg.to_ascii_lowercase();
                let title_key = if lower.contains("gpu") {
                    "ERRORS.GPU_ERROR.TITLE"
                } else if lower.contains("read") || lower.contains("write") {
                    "ERRORS.READ_WRITE_ERROR.TITLE"
                } else if lower.contains("tile") {
                    "ERRORS.TILE_SIZE_ERROR.TITLE"
                } else {
                    "ERRORS.EXCEPTION_ERROR.TITLE"
                };
                let title = self.t(title_key).to_string();
                self.push_toast(ToastKind::Error, title, msg);
            }
            UpscaleEvent::Cancelled => {
                self.progress.active = false;
                self.active_job_started_at = None;
                self.push_log("Upscale cancelled by user");
                self.push_toast(ToastKind::Info, "Cancelled", "Upscale operation stopped.");
            }
        }
    }

    /// Validates inputs, resolves built-in/custom runtime paths, starts the runner, and marks progress active synchronously.
    pub fn start_runner_job(&mut self) -> Result<flume::Receiver<UpscaleEvent>> {
        if self.progress.active || self.runner.is_running() {
            bail!("An upscale job is already running");
        }
        let paths = self.resolve_effective_runtime_paths()?;
        let Some(output_dir) = self.effective_output_dir() else {
            bail!("{}", self.t("ERRORS.NO_OUTPUT_FOLDER_ERROR.DESCRIPTION"));
        };
        let custom_width = if self.settings.use_custom_width {
            self.settings.custom_width.filter(|&w| w > 0)
        } else {
            None
        };

        let rx = if self.settings.batch_mode {
            let Some(batch_folder_path) = self.selected_batch_dir.clone() else {
                bail!("Please select a folder to batch upscale");
            };
            self.runner.start_batch(
                &paths,
                BatchJobConfig {
                    batch_folder_path,
                    output_dir,
                    model: self.settings.model.clone(),
                    scale: self.settings.scale,
                    gpu_id: self.settings.gpu_id.clone(),
                    format: self.settings.save_image_as,
                    custom_width,
                    tile_size: self.settings.tile_size,
                    compression: self.settings.compression,
                    tta_mode: self.settings.tta_mode,
                    copy_metadata: self.settings.copy_metadata,
                },
            )?
        } else {
            let Some(image_path) = self.selected_image.clone() else {
                bail!("{}", self.t("ERRORS.NO_IMAGE_ERROR.DESCRIPTION"));
            };
            if self.settings.double_upscale {
                self.runner.start_double(
                    &paths,
                    DoubleJobConfig {
                        image_path,
                        output_dir,
                        model: self.settings.model.clone(),
                        scale: self.settings.scale,
                        gpu_id: self.settings.gpu_id.clone(),
                        format: self.settings.save_image_as,
                        custom_width,
                        tile_size: self.settings.tile_size,
                        compression: self.settings.compression,
                        tta_mode: self.settings.tta_mode,
                        copy_metadata: self.settings.copy_metadata,
                    },
                )?
            } else {
                self.runner.start_single(
                    &paths,
                    SingleJobConfig {
                        image_path,
                        output_dir,
                        model: self.settings.model.clone(),
                        scale: self.settings.scale,
                        gpu_id: self.settings.gpu_id.clone(),
                        format: self.settings.save_image_as,
                        custom_width,
                        tile_size: self.settings.tile_size,
                        compression: self.settings.compression,
                        tta_mode: self.settings.tta_mode,
                        overwrite: self.settings.overwrite,
                        copy_metadata: self.settings.copy_metadata,
                    },
                )?
            }
        };

        // Mark active synchronously right after runner start succeeds to prevent rapid double-clicks.
        self.progress = JobProgress {
            active: true,
            percent: 0.0,
            phase: "processing".to_string(),
            batch_completed: 0,
            is_double: self.settings.double_upscale && !self.settings.batch_mode,
            pass: 1,
        };
        self.active_job_started_at = Some(Instant::now());
        Ok(rx)
    }

    /// Validates inputs and starts the appropriate single, double, or batch job via [`UpscalePeakRunner`].
    #[allow(dead_code)]
    pub fn start_upscale(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let rx = self.start_runner_job()?;

        cx.spawn(async move |this, cx| {
            let mut saw_terminal = false;
            while let Ok(event) = rx.recv_async().await {
                let is_terminal = matches!(
                    event,
                    UpscaleEvent::Done(_) | UpscaleEvent::Error(_) | UpscaleEvent::Cancelled
                );
                if is_terminal {
                    saw_terminal = true;
                }
                let notify_payload = match &event {
                    UpscaleEvent::Done(out_path) => Some((true, out_path.display().to_string())),
                    UpscaleEvent::Error(msg) => Some((false, msg.clone())),
                    _ => None,
                };
                let update_res = this.update(cx, |state, cx| {
                    state.apply_upscale_event(event);
                    state.flush_asset_evictions(cx);
                    if let Some((is_success, body)) = notify_payload {
                        let title = if is_success {
                            state.t("APP.PROGRESS.SUCCESS_TITLE")
                        } else {
                            state.t("ERRORS.GENERIC_ERROR.TITLE")
                        };
                        send_system_notification(
                            state.settings.turn_off_notifications,
                            title,
                            &body,
                            cx,
                        );
                    }
                    cx.notify();
                });
                if update_res.is_err() || is_terminal {
                    break;
                }
            }
            if !saw_terminal {
                let _ = this.update(cx, |state, cx| {
                    if state.progress.active {
                        state.progress.active = false;
                        state.active_job_started_at = None;
                        state.push_log(
                            "Warning: upscale worker channel disconnected unexpectedly",
                        );
                        cx.notify();
                    }
                });
            }
        })
        .detach();

        Ok(())
    }

    /// Immediately terminates any active child process in [`UpscalePeakRunner`].
    #[allow(dead_code)]
    pub fn stop_upscale(&mut self) {
        self.runner.stop();
    }
}

impl Default for UpscalePeakState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_state_mode_dims_and_settings_persistence() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_ui_state_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let settings_file = dir.join("settings.json");

        let mut state =
            UpscalePeakState::with_settings_for_test(AppSettings::default(), Some(settings_file.clone()));
        state.set_selected_image(
            PathBuf::from(r"C:\Photos\sample.png"),
            Some(ImageDimensions {
                width: 1000,
                height: 500,
            }),
        );

        assert_eq!(
            state.effective_output_dir(),
            Some(PathBuf::from(r"C:\Photos"))
        );
        assert_eq!(
            state.predicted_output_dims(),
            Some(ImageDimensions {
                width: 4000,
                height: 2000
            })
        );

        state.settings.double_upscale = true;
        assert_eq!(
            state.predicted_output_dims(),
            Some(ImageDimensions {
                width: 16000,
                height: 8000
            })
        );

        state.settings.use_custom_width = true;
        state.settings.custom_width = Some(2000);
        assert_eq!(
            state.predicted_output_dims(),
            Some(ImageDimensions {
                width: 2000,
                height: 1000
            })
        );

        state.set_batch_mode(true);
        assert!(state.settings.batch_mode);
        assert!(!state.settings.double_upscale);

        state.set_theme(ThemeMode::Light);
        state.set_language(Language::Id);
        assert_eq!(state.t("SETTINGS.TITLE"), "Pengaturan");
        state.save_settings().unwrap();
        assert!(settings_file.is_file());

        state.reset_settings().unwrap();
        assert_eq!(state.settings, AppSettings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_state_apply_upscale_events_updates_progress_stats_and_toasts() {
        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        state.settings.double_upscale = true;
        state.apply_upscale_event(UpscaleEvent::Started);
        assert!(state.progress.active);
        assert!(state.progress.is_double);
        assert_eq!(state.progress.pass, 1);

        state.apply_upscale_event(UpscaleEvent::Phase("pass2".to_string()));
        assert_eq!(state.progress.pass, 2);

        state.apply_upscale_event(UpscaleEvent::Progress(65.5));
        assert!((state.progress.percent - 65.5).abs() < f32::EPSILON);

        state.apply_upscale_event(UpscaleEvent::Done(PathBuf::from("out.png")));
        assert!(!state.progress.active);
        assert_eq!(state.settings.total_upscales, 1);
        assert_eq!(state.settings.total_image_upscales, 1);
        assert_eq!(state.settings.total_double_upscales, 1);
        assert!(state.average_upscale_duration_ms().is_some());
        assert_eq!(state.last_output_path, Some(PathBuf::from("out.png")));
        assert!(!state.toasts.is_empty());
        assert!(!state.formatted_logs().is_empty());

        let toast_id = state.toasts[0].id;
        state.dismiss_toast(toast_id);
        assert!(state.toasts.is_empty());

        state.apply_upscale_event(UpscaleEvent::Error("Invalid GPU device".to_string()));
        assert!(!state.progress.active);
        assert_eq!(state.toasts.len(), 1);
        assert_eq!(state.toasts[0].kind, ToastKind::Error);
    }

    #[test]
    fn test_copy_metadata_triggers_jpg_recommendation_and_format_clears_it() {
        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        assert_eq!(state.settings.save_image_as, SaveFormat::Png);
        assert!(!state.show_jpg_recommendation);

        state.toggle_copy_metadata(true);
        assert!(state.settings.copy_metadata);
        assert!(state.show_jpg_recommendation);

        state.set_save_format(SaveFormat::Jpg);
        assert_eq!(state.settings.save_image_as, SaveFormat::Jpg);
        assert!(!state.show_jpg_recommendation);

        state.toggle_copy_metadata(false);
        assert!(!state.settings.copy_metadata);
        assert!(!state.show_jpg_recommendation);

        state.set_save_format(SaveFormat::Webp);
        state.toggle_copy_metadata(true);
        assert!(state.show_jpg_recommendation);
    }

    #[test]
    fn test_validate_ready_to_upscale_guards_missing_inputs_and_outputs() {
        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        assert_eq!(
            state.validate_ready_to_upscale(),
            Err((
                "ERRORS.NO_IMAGE_ERROR.TITLE",
                "ERRORS.NO_IMAGE_ERROR.DESCRIPTION"
            ))
        );

        state.set_batch_mode(true);
        assert_eq!(
            state.validate_ready_to_upscale(),
            Err((
                "APP.FILE_SELECTION.BATCH_MODE_TYPE",
                "APP.RIGHT_PANE_INFO.SELECT_FOLDER"
            ))
        );

        state.set_batch_mode(false);
        state.selected_image = Some(PathBuf::from("photo.png"));
        // File at relative root has empty parent; clear output_dir to test missing output guard
        state.selected_image = Some(PathBuf::from(r"\\?\"));
        state.output_dir = None;
        assert_eq!(
            state.validate_ready_to_upscale(),
            Err((
                "ERRORS.NO_OUTPUT_FOLDER_ERROR.TITLE",
                "ERRORS.NO_OUTPUT_FOLDER_ERROR.DESCRIPTION"
            ))
        );

        state.set_selected_image(PathBuf::from(r"C:\Photos\photo.png"), None);
        state.runtime_paths = Some(RuntimePaths {
            bin_path: PathBuf::from("upscalepeak-bin.exe"),
            models_dir: PathBuf::from("models"),
            is_installed: false,
        });
        assert_eq!(state.validate_ready_to_upscale(), Ok(()));
    }

    #[test]
    fn test_resolution_preview_formatting_and_double_custom_width_math() {
        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        let input = ImageDimensions {
            width: 1920,
            height: 1080,
        };
        state.set_selected_image(PathBuf::from(r"C:\Photos\hero.png"), Some(input));
        state.settings.scale = 4;
        let out_single = state.predicted_output_dims().unwrap();
        assert_eq!(
            UpscalePeakState::format_resolution_preview(input, out_single),
            "1920×1080 → 7680×4320"
        );

        state.settings.double_upscale = true;
        let out_double = state.predicted_output_dims().unwrap();
        assert_eq!(
            UpscalePeakState::format_resolution_preview(input, out_double),
            "1920×1080 → 30720×17280"
        );

        state.settings.use_custom_width = true;
        state.settings.custom_width = Some(3840);
        let out_custom = state.predicted_output_dims().unwrap();
        assert_eq!(
            UpscalePeakState::format_resolution_preview(input, out_custom),
            "1920×1080 → 3840×2160"
        );
    }

    #[test]
    fn test_persist_settings_logged_records_error_without_panicking() {
        let bad_dir = std::env::temp_dir().join(format!("upscalepeak_bad_settings_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bad_dir);
        std::fs::create_dir_all(&bad_dir).unwrap();
        // Passing an existing directory path as the settings file forces a write error on Windows.
        let mut state =
            UpscalePeakState::with_settings_for_test(AppSettings::default(), Some(bad_dir.clone()));
        state.persist_settings_logged();
        assert!(
            state
                .logs
                .iter()
                .any(|line| line.contains("failed to save settings")),
            "Expected settings save error in logs: {:?}",
            state.logs
        );
        let _ = std::fs::remove_dir_all(&bad_dir);
    }

    #[test]
    fn test_load_image_from_path_and_numeric_settings_helpers() {
        let dir = std::env::temp_dir().join(format!("upscalepeak_load_img_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let png_path = dir.join("sample.png");
        let img_buf: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]));
        image::DynamicImage::ImageRgba8(img_buf)
            .save(&png_path)
            .unwrap();

        let bad_ext = dir.join("doc.txt");
        std::fs::write(&bad_ext, b"nope").unwrap();

        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        assert!(state.load_image_from_path(bad_ext).is_err());
        assert!(state.load_image_from_path(dir.join("missing.png")).is_err());

        state.load_image_from_path(png_path.clone()).unwrap();
        assert_eq!(state.selected_image, Some(png_path));
        assert_eq!(
            state.selected_image_dims,
            Some(ImageDimensions {
                width: 4,
                height: 3
            })
        );

        state.set_custom_width_text("2048");
        assert_eq!(state.settings.custom_width, Some(2048));
        state.set_custom_width_text("0");
        assert_eq!(state.settings.custom_width, None);

        state.set_tile_size_text("128");
        assert_eq!(state.settings.tile_size, 128);
        state.set_tile_size_text("");
        assert_eq!(state.settings.tile_size, 0);

        state.set_gpu_id(" 0,1 ");
        assert_eq!(state.settings.gpu_id, "0,1");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_resolve_effective_runtime_paths_for_built_in_and_custom_models() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_custom_runtime_paths_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let built_in_dir = dir.join("built_in_models");
        let custom_dir = dir.join("custom_models");
        std::fs::create_dir_all(&built_in_dir).unwrap();
        std::fs::create_dir_all(&custom_dir).unwrap();

        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        state.runtime_paths = Some(RuntimePaths {
            bin_path: dir.join("upscalepeak-bin.exe"),
            models_dir: built_in_dir.clone(),
            is_installed: false,
        });

        // Built-in model keeps built-in models_dir even if custom_models_dir is set.
        state.settings.custom_models_dir = Some(custom_dir.clone());
        state.settings.model = "animesharp-4x".to_string();
        assert_eq!(
            state.resolve_effective_runtime_paths().unwrap().models_dir,
            built_in_dir
        );

        // Custom model requires custom_models_dir and switches models_dir to it.
        state.settings.model = "my-custom-4x".to_string();
        assert_eq!(
            state.resolve_effective_runtime_paths().unwrap().models_dir,
            custom_dir
        );

        // Missing or nonexistent custom_models_dir produces a clear error.
        state.settings.custom_models_dir = Some(dir.join("missing_custom"));
        assert!(state.resolve_effective_runtime_paths().is_err());

        state.settings.custom_models_dir = None;
        assert!(state.resolve_effective_runtime_paths().is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_dangling_custom_model_reset_on_init_load_and_clear() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_dangling_model_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let folder_a = dir.join("models_a");
        let folder_b = dir.join("models_b");
        std::fs::create_dir_all(&folder_a).unwrap();
        std::fs::create_dir_all(&folder_b).unwrap();
        std::fs::write(folder_a.join("alpha-4x.param"), b"p").unwrap();
        std::fs::write(folder_a.join("alpha-4x.bin"), b"b").unwrap();
        std::fs::write(folder_b.join("beta-4x.param"), b"p").unwrap();
        std::fs::write(folder_b.join("beta-4x.bin"), b"b").unwrap();

        // Startup with dangling custom model and missing custom_models_dir resets to BUILT_IN_MODELS[0].
        let mut dangling_settings = AppSettings::default();
        dangling_settings.model = "deleted-custom-4x".to_string();
        dangling_settings.custom_models_dir = Some(dir.join("removed_folder"));
        let mut state = UpscalePeakState::with_settings_for_test(dangling_settings, None);
        state.init_models_from_settings();
        assert_eq!(state.settings.model, BUILT_IN_MODELS[0]);

        // Loading folder_a and selecting alpha-4x, then loading folder_b (without alpha-4x) must reset.
        state.load_custom_models(&folder_a).unwrap();
        state.set_model("alpha-4x");
        assert_eq!(state.settings.model, "alpha-4x");

        state.load_custom_models(&folder_b).unwrap();
        assert_eq!(state.settings.model, BUILT_IN_MODELS[0]);

        // Selecting beta-4x then clearing custom models resets to BUILT_IN_MODELS[0].
        state.set_model("beta-4x");
        state.clear_custom_models();
        assert_eq!(state.settings.model, BUILT_IN_MODELS[0]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_start_runner_job_sets_progress_active_synchronously_and_blocks_double_start() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_sync_start_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let src_img = dir.join("photo.png");
        let img_buf: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        image::DynamicImage::ImageRgba8(img_buf).save(&src_img).unwrap();

        let existing_out = dir.join("photo_upscalepeak_4x_upscalepeak-standard-4x.png");
        std::fs::write(&existing_out, b"already_here").unwrap();

        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        state.runtime_paths = Some(RuntimePaths {
            bin_path: dir.join("upscalepeak-bin.exe"),
            models_dir: dir.clone(),
            is_installed: false,
        });
        state.settings.overwrite = false;
        state.set_selected_image(src_img, None);

        let rx = state.start_runner_job().unwrap();
        assert!(
            state.progress.active,
            "progress.active must be true synchronously before async event loop drains rx"
        );
        assert!(
            state.start_runner_job().is_err(),
            "Rapid second start_runner_job call must fail while job is active"
        );

        for ev in rx {
            state.apply_upscale_event(ev);
        }
        assert!(!state.progress.active);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_set_batch_mode_clears_stale_last_output_path_and_done_queues_eviction() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_mode_evict_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src_img = dir.join("in.png");
        let img_buf: image::ImageBuffer<image::Rgba<u8>, Vec<u8>> =
            image::ImageBuffer::from_pixel(2, 2, image::Rgba([9, 8, 7, 255]));
        image::DynamicImage::ImageRgba8(img_buf).save(&src_img).unwrap();

        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        state.load_image_from_path(src_img.clone()).unwrap();
        assert!(state.pending_asset_evictions().contains(&src_img));

        let out_file = dir.join("out.png");
        std::fs::write(&out_file, b"png").unwrap();
        state.apply_upscale_event(UpscaleEvent::Done(out_file.clone()));
        assert_eq!(state.last_output_path.as_ref(), Some(&out_file));
        assert!(state.pending_asset_evictions().contains(&out_file));

        // Same mode is a no-op; switching mode clears stale last_output_path & upscaled_image_dims.
        state.set_batch_mode(false);
        assert_eq!(state.last_output_path.as_ref(), Some(&out_file));

        state.set_batch_mode(true);
        assert_eq!(state.last_output_path, None);
        assert_eq!(state.upscaled_image_dims, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_image_rejects_spoofed_magic_bytes() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_magic_guard_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let fake_png = dir.join("spoofed.png");
        std::fs::write(&fake_png, b"not actually a png file").unwrap();

        let mut state = UpscalePeakState::with_settings_for_test(AppSettings::default(), None);
        assert!(
            state.load_image_from_path(fake_png).is_err(),
            "Spoofed non-image payload with .png extension must be rejected"
        );
        assert!(state.selected_image.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
