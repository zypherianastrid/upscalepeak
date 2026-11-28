use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Result, bail};
use gpui::Context;
use upscayl_core::{
    AppSettings, BUILT_IN_MODELS, BatchJobConfig, DoubleJobConfig, Language, RuntimePaths,
    SingleJobConfig, SystemSpecs, ThemeMode, UpscaleEvent, UpscaylRunner, collect_system_info,
    resolve_runtime_paths, scan_custom_models, tr,
};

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

/// Non-intrusive notification banner queued inside [`UpscaylState`].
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
pub struct UpscaylState {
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
    pub runner: UpscaylRunner,
    pub progress: JobProgress,
    pub logs: Vec<String>,
    pub toasts: Vec<ToastMessage>,
    pub active_job_started_at: Option<Instant>,
    pub show_jpg_recommendation: bool,
    next_toast_id: u64,
}

impl UpscaylState {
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
            runner: UpscaylRunner::new(),
            progress: JobProgress::default(),
            logs,
            toasts: Vec::new(),
            active_job_started_at: None,
            show_jpg_recommendation: false,
            next_toast_id: 1,
        };

        if let Some(custom_dir) = state.settings.custom_models_dir.clone() {
            if let Err(err) = state.load_custom_models(&custom_dir) {
                state.push_log(format!("Custom models warning: {err:#}"));
            }
        }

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
            runner: UpscaylRunner::new(),
            progress: JobProgress::default(),
            logs: Vec::new(),
            toasts: Vec::new(),
            active_job_started_at: None,
            show_jpg_recommendation: false,
            next_toast_id: 1,
        }
    }

    /// Translates `key` using the currently active [`Language`].
    pub fn t(&self, key: &str) -> &'static str {
        tr(self.settings.language, key)
    }

    /// Saves current settings to the configured test path or `%APPDATA%\Upscayl\settings.json`.
    pub fn save_settings(&mut self) -> Result<()> {
        if let Some(path) = self.settings_path.as_deref() {
            self.settings.save_to(path)
        } else if self.persist_to_appdata {
            self.settings.save()
        } else {
            Ok(())
        }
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
        self.output_dir = None;
        self.show_jpg_recommendation = false;
        Ok(())
    }

    /// Updates theme selection and persists if configured.
    pub fn set_theme(&mut self, theme: ThemeMode) {
        self.settings.theme = theme;
        let _ = self.save_settings();
    }

    /// Updates UI language and persists if configured.
    #[allow(dead_code)]
    pub fn set_language(&mut self, language: Language) {
        self.settings.language = language;
        let _ = self.save_settings();
    }

    /// Switches between single-image and batch-folder modes, clearing incompatible double-upscayl state.
    pub fn set_batch_mode(&mut self, batch_mode: bool) {
        self.settings.batch_mode = batch_mode;
        if batch_mode {
            self.settings.double_upscayl = false;
        }
        let _ = self.save_settings();
    }

    /// Selects a single input image and clears prior output state.
    #[allow(dead_code)]
    pub fn set_selected_image(&mut self, path: PathBuf, dims: Option<ImageDimensions>) {
        self.selected_image = Some(path);
        self.selected_image_dims = dims;
        self.last_output_path = None;
        self.upscaled_image_dims = None;
    }

    /// Selects a batch input directory and clears prior output state.
    #[allow(dead_code)]
    pub fn set_selected_batch_dir(&mut self, dir: PathBuf) {
        self.selected_batch_dir = Some(dir);
        self.last_output_path = None;
        self.upscaled_image_dims = None;
    }

    /// Sets the explicit output folder and remembers it when `save_output_folder` is enabled.
    #[allow(dead_code)]
    pub fn set_output_dir(&mut self, dir: PathBuf) {
        self.output_dir = Some(dir.clone());
        if self.settings.save_output_folder {
            self.settings.saved_output_folder = Some(dir);
            let _ = self.save_settings();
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
                .and_then(|p| p.parent().map(Path::to_path_buf))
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
        let factor = if self.settings.double_upscayl && !self.settings.batch_mode {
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
        let _ = self.save_settings();
        Ok(found)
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
    pub fn average_upscayl_duration_ms(&self) -> Option<u64> {
        if self.settings.total_upscayls == 0 {
            None
        } else {
            Some(self.settings.total_upscayl_duration_ms / self.settings.total_upscayls)
        }
    }

    /// Applies a single [`UpscaleEvent`] from [`UpscaylRunner`] to progress, logs, stats, and toasts.
    pub fn apply_upscale_event(&mut self, event: UpscaleEvent) {
        match event {
            UpscaleEvent::Started => {
                self.progress = JobProgress {
                    active: true,
                    percent: 0.0,
                    phase: "processing".to_string(),
                    batch_completed: 0,
                    is_double: self.settings.double_upscayl && !self.settings.batch_mode,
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
                if let Some(started) = self.active_job_started_at.take() {
                    let elapsed_ms = started.elapsed().as_millis().max(1) as u64;
                    self.settings.last_upscayl_duration_ms = Some(elapsed_ms);
                    self.settings.total_upscayl_duration_ms =
                        self.settings.total_upscayl_duration_ms.saturating_add(elapsed_ms);
                }
                self.settings.total_upscayls = self.settings.total_upscayls.saturating_add(1);
                if self.settings.batch_mode {
                    self.settings.total_batch_upscayls =
                        self.settings.total_batch_upscayls.saturating_add(1);
                } else {
                    self.settings.total_image_upscayls =
                        self.settings.total_image_upscayls.saturating_add(1);
                    if self.progress.is_double {
                        self.settings.total_double_upscayls =
                            self.settings.total_double_upscayls.saturating_add(1);
                    }
                }
                let _ = self.save_settings();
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

    /// Validates inputs and starts the appropriate single, double, or batch job via [`UpscaylRunner`].
    #[allow(dead_code)]
    pub fn start_upscale(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let Some(paths) = self.runtime_paths.clone() else {
            let msg = self
                .runtime_error
                .clone()
                .unwrap_or_else(|| "Missing upscayl-bin.exe runtime paths".to_string());
            bail!(msg);
        };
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
            if self.settings.double_upscayl {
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

        cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv_async().await {
                let is_terminal = matches!(
                    event,
                    UpscaleEvent::Done(_) | UpscaleEvent::Error(_) | UpscaleEvent::Cancelled
                );
                let update_res = this.update(cx, |state, cx| {
                    state.apply_upscale_event(event);
                    cx.notify();
                });
                if update_res.is_err() || is_terminal {
                    break;
                }
            }
        })
        .detach();

        Ok(())
    }

    /// Immediately terminates any active child process in [`UpscaylRunner`].
    #[allow(dead_code)]
    pub fn stop_upscale(&mut self) {
        self.runner.stop();
    }
}

impl Default for UpscaylState {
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
            "upscayl_ui_state_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let settings_file = dir.join("settings.json");

        let mut state =
            UpscaylState::with_settings_for_test(AppSettings::default(), Some(settings_file.clone()));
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

        state.settings.double_upscayl = true;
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
        assert!(!state.settings.double_upscayl);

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
        let mut state = UpscaylState::with_settings_for_test(AppSettings::default(), None);
        state.settings.double_upscayl = true;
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
        assert_eq!(state.settings.total_upscayls, 1);
        assert_eq!(state.settings.total_image_upscayls, 1);
        assert_eq!(state.settings.total_double_upscayls, 1);
        assert!(state.average_upscayl_duration_ms().is_some());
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
}
