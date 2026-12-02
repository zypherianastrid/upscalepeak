//! Async-friendly process runner for `upscalepeak-bin.exe` with progress parsing and cancellation.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::args::{
    BatchJobConfig, DoubleJobConfig, SingleJobConfig, build_batch_args, build_batch_output_dir,
    build_double_pass1_args, build_double_pass2_args, build_output_file_path, build_single_args,
    is_windows_path_too_long, validate_model_id,
};
use crate::metadata::copy_image_metadata;
use crate::models::find_onnx_model_file;
use crate::onnx_engine::{OnnxOutcome, OnnxUpscaleParams, upscale_image_onnx};
use crate::paths::RuntimePaths;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Events emitted by [`UpscalePeakRunner`] during single, double, and batch upscale runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum UpscaleEvent {
    Started,
    Progress(f32),
    Phase(String),
    BatchFileDone,
    Warning(String),
    MetadataWarning(String),
    Done(PathBuf),
    Error(String),
    Cancelled,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParsedStderrLine {
    Progress(f32),
    Phase(&'static str),
    SuccessMarker,
    FatalHint(String),
    Warning(String),
}

/// Parses a single `\r`- or `\n`-delimited stderr line from `upscalepeak-bin.exe`.
pub fn parse_stderr_line(raw: &str) -> Option<ParsedStderrLine> {
    let line = raw.trim();
    if line.is_empty() {
        return None;
    }
    let lower = line.to_ascii_lowercase();

    if lower.contains("invalid gpu") || lower.contains("failed") || lower.contains("error") {
        return Some(ParsedStderrLine::FatalHint(line.to_string()));
    }
    if lower.contains("tile size") {
        return Some(ParsedStderrLine::Warning(line.to_string()));
    }
    if lower.contains("successful") {
        return Some(ParsedStderrLine::SuccessMarker);
    }
    if lower.contains("resizing") {
        return Some(ParsedStderrLine::Phase("resizing"));
    }
    if lower.contains("converting") {
        return Some(ParsedStderrLine::Phase("converting"));
    }

    if let Some(pct) = parse_progress_percentage(line) {
        return Some(ParsedStderrLine::Progress(pct));
    }

    None
}

fn parse_progress_percentage(line: &str) -> Option<f32> {
    // Handles both dot and locale-comma decimals, with or without `%`:
    // e.g. "0,00%", "12.50%", "100.00", "50,00%".
    if let Some(pct_idx) = line.find('%') {
        let before = &line[..pct_idx];
        let token = before
            .rsplit(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
            .next()?;
        if token.is_empty() {
            return None;
        }
        let normalized = token.replace(',', ".");
        let val: f32 = normalized.parse().ok()?;
        return Some(val.clamp(0.0, 100.0));
    }

    // Without `%`, accept lines that are purely a decimal number (e.g. "100.00").
    if line
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
        && (line.contains('.') || line.contains(','))
    {
        let normalized = line.replace(',', ".");
        let val: f32 = normalized.parse().ok()?;
        if (0.0..=100.0).contains(&val) {
            return Some(val);
        }
    }

    None
}

#[derive(Default)]
struct RunnerState {
    running: AtomicBool,
    cancelled: AtomicBool,
    active_child: Mutex<Option<Child>>,
}

impl RunnerState {
    fn finish_job(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.active_child.lock() {
            *guard = None;
        }
    }
}

struct RunningGuard<'a>(Option<&'a RunnerState>);

impl<'a> RunningGuard<'a> {
    fn new(state: &'a RunnerState) -> Self {
        Self(Some(state))
    }

    fn finish_and_send(&mut self, tx: &flume::Sender<UpscaleEvent>, event: UpscaleEvent) {
        if let Some(state) = self.0.take() {
            state.finish_job();
        }
        let _ = tx.send(event);
    }
}

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        if let Some(state) = self.0.take() {
            state.finish_job();
        }
    }
}

/// Manages background execution and cancellation of `upscalepeak-bin.exe` jobs.
#[derive(Clone, Default)]
pub struct UpscalePeakRunner {
    state: Arc<RunnerState>,
}

impl UpscalePeakRunner {
    /// Creates a new idle [`UpscalePeakRunner`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` while an upscale job is actively running.
    pub fn is_running(&self) -> bool {
        self.state.running.load(Ordering::SeqCst)
    }

    /// Signals cancellation and kills any active child process immediately.
    pub fn stop(&self) {
        // Mark cancelled BEFORE killing so the wait thread emits Cancelled instead of Done/Error.
        self.state.cancelled.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.state.active_child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
            }
        }
    }

    fn begin_job(&self) -> Result<()> {
        if self
            .state
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            bail!("An upscale job is already running");
        }
        self.state.cancelled.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Starts a single-image upscale job on a background thread and returns the event receiver.
    pub fn start_single(
        &self,
        paths: &RuntimePaths,
        job: SingleJobConfig,
    ) -> Result<flume::Receiver<UpscaleEvent>> {
        validate_model_id(&job.model)?;
        let out_file = build_output_file_path(
            &job.image_path,
            &job.output_dir,
            &job.model,
            job.scale,
            job.custom_width,
            job.format,
        );
        if is_windows_path_too_long(&out_file) {
            bail!(
                "Output path exceeds Windows 255-character limit: {}",
                out_file.display()
            );
        }

        self.begin_job()?;
        let (tx, rx) = flume::unbounded();
        let state = Arc::clone(&self.state);
        let bin_path = paths.bin_path.clone();
        let models_dir = paths.models_dir.clone();

        thread::spawn(move || {
            let mut guard = RunningGuard::new(&state);
            let _ = tx.send(UpscaleEvent::Started);

            if !job.overwrite && out_file.exists() {
                let _ = tx.send(UpscaleEvent::Warning(format!(
                    "Output file already exists, skipping: {}",
                    out_file.display()
                )));
                guard.finish_and_send(&tx, UpscaleEvent::Done(out_file));
                return;
            }

            if let Err(err) = fs::create_dir_all(&job.output_dir) {
                guard.finish_and_send(
                    &tx,
                    UpscaleEvent::Error(format!(
                        "Failed to create output directory {}: {err}",
                        job.output_dir.display()
                    )),
                );
                return;
            }

            if let Some(onnx_path) = find_onnx_model_file(&models_dir, &job.model) {
                match upscale_image_onnx(
                    &OnnxUpscaleParams {
                        onnx_path: &onnx_path,
                        input_path: &job.image_path,
                        output_path: &out_file,
                        scale: job.scale,
                        gpu_id: &job.gpu_id,
                        format: job.format,
                        custom_width: job.custom_width,
                        tile_size: job.tile_size,
                        compression: job.compression,
                        tta_mode: job.tta_mode,
                        apply_final_output_flags: true,
                        progress_offset: 0.0,
                        progress_scale: 1.0,
                    },
                    &state.cancelled,
                    &tx,
                ) {
                    OnnxOutcome::Success => {
                        if job.copy_metadata {
                            if let Err(err) = copy_image_metadata(&job.image_path, &out_file) {
                                let _ = tx.send(UpscaleEvent::MetadataWarning(format!(
                                    "Metadata copy warning: {err:#}"
                                )));
                            }
                        }
                        guard.finish_and_send(&tx, UpscaleEvent::Done(out_file));
                    }
                    OnnxOutcome::Cancelled => {
                        guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                    }
                    OnnxOutcome::Failed(msg) => {
                        guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                    }
                }
                return;
            }

            let args = build_single_args(&job, &models_dir, &out_file);
            match run_child_process(&state, &bin_path, &args, &tx, 0.0, 1.0, false) {
                ChildOutcome::Success => {
                    if job.copy_metadata {
                        if let Err(err) = copy_image_metadata(&job.image_path, &out_file) {
                            let _ = tx.send(UpscaleEvent::MetadataWarning(format!(
                                "Metadata copy warning: {err:#}"
                            )));
                        }
                    }
                    guard.finish_and_send(&tx, UpscaleEvent::Done(out_file));
                }
                ChildOutcome::Cancelled => {
                    guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                }
                ChildOutcome::Failed(msg) => {
                    guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                }
            }
        });

        Ok(rx)
    }

    /// Starts a two-pass Double Upscale job on a background thread and returns the event receiver.
    pub fn start_double(
        &self,
        paths: &RuntimePaths,
        job: DoubleJobConfig,
    ) -> Result<flume::Receiver<UpscaleEvent>> {
        validate_model_id(&job.model)?;
        let out_file = build_output_file_path(
            &job.image_path,
            &job.output_dir,
            &job.model,
            job.scale,
            job.custom_width,
            job.format,
        );
        if is_windows_path_too_long(&out_file) {
            bail!(
                "Output path exceeds Windows 255-character limit: {}",
                out_file.display()
            );
        }

        self.begin_job()?;
        let (tx, rx) = flume::unbounded();
        let state = Arc::clone(&self.state);
        let bin_path = paths.bin_path.clone();
        let models_dir = paths.models_dir.clone();

        thread::spawn(move || {
            let mut guard = RunningGuard::new(&state);
            let _ = tx.send(UpscaleEvent::Started);

            if let Err(err) = fs::create_dir_all(&job.output_dir) {
                guard.finish_and_send(
                    &tx,
                    UpscaleEvent::Error(format!(
                        "Failed to create output directory {}: {err}",
                        job.output_dir.display()
                    )),
                );
                return;
            }

            if let Some(onnx_path) = find_onnx_model_file(&models_dir, &job.model) {
                let _ = tx.send(UpscaleEvent::Phase("pass1".to_string()));
                match upscale_image_onnx(
                    &OnnxUpscaleParams {
                        onnx_path: &onnx_path,
                        input_path: &job.image_path,
                        output_path: &out_file,
                        scale: job.scale,
                        gpu_id: &job.gpu_id,
                        format: job.format,
                        custom_width: job.custom_width,
                        tile_size: job.tile_size,
                        compression: job.compression,
                        tta_mode: job.tta_mode,
                        apply_final_output_flags: false,
                        progress_offset: 0.0,
                        progress_scale: 0.5,
                    },
                    &state.cancelled,
                    &tx,
                ) {
                    OnnxOutcome::Success => {}
                    OnnxOutcome::Cancelled => {
                        guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                        return;
                    }
                    OnnxOutcome::Failed(msg) => {
                        guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                        return;
                    }
                }

                if state.cancelled.load(Ordering::SeqCst) {
                    guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                    return;
                }

                let _ = tx.send(UpscaleEvent::Phase("pass2".to_string()));
                match upscale_image_onnx(
                    &OnnxUpscaleParams {
                        onnx_path: &onnx_path,
                        input_path: &out_file,
                        output_path: &out_file,
                        scale: job.scale,
                        gpu_id: &job.gpu_id,
                        format: job.format,
                        custom_width: job.custom_width,
                        tile_size: job.tile_size,
                        compression: job.compression,
                        tta_mode: job.tta_mode,
                        apply_final_output_flags: true,
                        progress_offset: 50.0,
                        progress_scale: 0.5,
                    },
                    &state.cancelled,
                    &tx,
                ) {
                    OnnxOutcome::Success => {
                        if job.copy_metadata {
                            if let Err(err) = copy_image_metadata(&job.image_path, &out_file) {
                                let _ = tx.send(UpscaleEvent::MetadataWarning(format!(
                                    "Metadata copy warning: {err:#}"
                                )));
                            }
                        }
                        guard.finish_and_send(&tx, UpscaleEvent::Done(out_file));
                    }
                    OnnxOutcome::Cancelled => {
                        guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                    }
                    OnnxOutcome::Failed(msg) => {
                        guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                    }
                }
                return;
            }

            let _ = tx.send(UpscaleEvent::Phase("pass1".to_string()));
            let pass1_args = build_double_pass1_args(&job, &models_dir, &out_file);
            match run_child_process(&state, &bin_path, &pass1_args, &tx, 0.0, 0.5, false) {
                ChildOutcome::Success => {}
                ChildOutcome::Cancelled => {
                    guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                    return;
                }
                ChildOutcome::Failed(msg) => {
                    guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                    return;
                }
            }

            if state.cancelled.load(Ordering::SeqCst) {
                guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                return;
            }

            let _ = tx.send(UpscaleEvent::Phase("pass2".to_string()));
            let pass2_args = build_double_pass2_args(&job, &models_dir, &out_file);
            match run_child_process(&state, &bin_path, &pass2_args, &tx, 50.0, 0.5, false) {
                ChildOutcome::Success => {
                    if job.copy_metadata {
                        if let Err(err) = copy_image_metadata(&job.image_path, &out_file) {
                            let _ = tx.send(UpscaleEvent::MetadataWarning(format!(
                                "Metadata copy warning: {err:#}"
                            )));
                        }
                    }
                    guard.finish_and_send(&tx, UpscaleEvent::Done(out_file));
                }
                ChildOutcome::Cancelled => {
                    guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                }
                ChildOutcome::Failed(msg) => {
                    guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                }
            }
        });

        Ok(rx)
    }

    /// Starts a batch-folder upscale job on a background thread and returns the event receiver.
    pub fn start_batch(
        &self,
        paths: &RuntimePaths,
        job: BatchJobConfig,
    ) -> Result<flume::Receiver<UpscaleEvent>> {
        validate_model_id(&job.model)?;
        let out_dir = build_batch_output_dir(
            &job.output_dir,
            &job.model,
            job.scale,
            job.custom_width,
            job.format,
        );
        if is_windows_path_too_long(&out_dir) {
            bail!(
                "Output directory path exceeds Windows 255-character limit: {}",
                out_dir.display()
            );
        }

        self.begin_job()?;
        let (tx, rx) = flume::unbounded();
        let state = Arc::clone(&self.state);
        let bin_path = paths.bin_path.clone();
        let models_dir = paths.models_dir.clone();

        thread::spawn(move || {
            let mut guard = RunningGuard::new(&state);
            let _ = tx.send(UpscaleEvent::Started);

            if let Err(err) = fs::create_dir_all(&out_dir) {
                guard.finish_and_send(
                    &tx,
                    UpscaleEvent::Error(format!(
                        "Failed to create batch output directory {}: {err}",
                        out_dir.display()
                    )),
                );
                return;
            }

            if let Some(onnx_path) = find_onnx_model_file(&models_dir, &job.model) {
                let mut input_files: Vec<PathBuf> = match fs::read_dir(&job.batch_folder_path) {
                    Ok(entries) => entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.is_file() && is_supported_metadata_image(p))
                        .collect(),
                    Err(err) => {
                        guard.finish_and_send(
                            &tx,
                            UpscaleEvent::Error(format!(
                                "Failed to read batch directory {}: {err}",
                                job.batch_folder_path.display()
                            )),
                        );
                        return;
                    }
                };
                input_files.sort();
                if input_files.is_empty() {
                    guard.finish_and_send(
                        &tx,
                        UpscaleEvent::Error(format!(
                            "No supported images found in batch directory {}",
                            job.batch_folder_path.display()
                        )),
                    );
                    return;
                }

                let total = input_files.len();
                for (idx, src_file) in input_files.into_iter().enumerate() {
                    if state.cancelled.load(Ordering::SeqCst) {
                        guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                        return;
                    }
                    let stem = src_file
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("image");
                    let dst_file = out_dir.join(format!("{stem}.{}", job.format.as_str()));
                    let progress_offset = (idx as f32 / total as f32) * 100.0;
                    let progress_scale = 1.0 / total as f32;

                    match upscale_image_onnx(
                        &OnnxUpscaleParams {
                            onnx_path: &onnx_path,
                            input_path: &src_file,
                            output_path: &dst_file,
                            scale: job.scale,
                            gpu_id: &job.gpu_id,
                            format: job.format,
                            custom_width: job.custom_width,
                            tile_size: job.tile_size,
                            compression: job.compression,
                            tta_mode: job.tta_mode,
                            apply_final_output_flags: true,
                            progress_offset,
                            progress_scale,
                        },
                        &state.cancelled,
                        &tx,
                    ) {
                        OnnxOutcome::Success => {
                            if job.copy_metadata {
                                if let Err(err) = copy_image_metadata(&src_file, &dst_file) {
                                    let _ = tx.send(UpscaleEvent::MetadataWarning(format!(
                                        "Metadata copy warning ({}): {err:#}",
                                        src_file.display()
                                    )));
                                }
                            }
                            let _ = tx.send(UpscaleEvent::BatchFileDone);
                        }
                        OnnxOutcome::Cancelled => {
                            guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                            return;
                        }
                        OnnxOutcome::Failed(msg) => {
                            guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                            return;
                        }
                    }
                }

                guard.finish_and_send(&tx, UpscaleEvent::Done(out_dir));
                return;
            }

            let args = build_batch_args(&job, &models_dir, &out_dir);
            match run_child_process(&state, &bin_path, &args, &tx, 0.0, 1.0, true) {
                ChildOutcome::Success => {
                    if job.copy_metadata {
                        copy_batch_metadata(&job.batch_folder_path, &out_dir, &tx);
                    }
                    guard.finish_and_send(&tx, UpscaleEvent::Done(out_dir));
                }
                ChildOutcome::Cancelled => {
                    guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                }
                ChildOutcome::Failed(msg) => {
                    guard.finish_and_send(&tx, UpscaleEvent::Error(msg));
                }
            }
        });

        Ok(rx)
    }
}

impl Drop for UpscalePeakRunner {
    fn drop(&mut self) {
        // Only kill if this is the last handle, or stop if a child is still alive while dropping
        // the runner owned by the caller.
        if Arc::strong_count(&self.state) <= 2 && self.is_running() {
            self.stop();
        }
    }
}

enum ChildOutcome {
    Success,
    Cancelled,
    Failed(String),
}

fn build_command(bin_path: &Path, args: &[String]) -> Command {
    let mut cmd = Command::new(bin_path);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn run_child_process(
    state: &RunnerState,
    bin_path: &Path,
    args: &[String],
    tx: &flume::Sender<UpscaleEvent>,
    progress_offset: f32,
    progress_scale: f32,
    batch_mode: bool,
) -> ChildOutcome {
    if state.cancelled.load(Ordering::SeqCst) {
        return ChildOutcome::Cancelled;
    }

    let mut child = match build_command(bin_path, args).spawn() {
        Ok(child) => child,
        Err(err) => {
            return ChildOutcome::Failed(format!(
                "Failed to spawn {}: {err}",
                bin_path.display()
            ));
        }
    };

    let stderr = child.stderr.take();
    let stdout = child.stdout.take();

    {
        let mut guard = match state.active_child.lock() {
            Ok(g) => g,
            Err(_) => return ChildOutcome::Failed("Runner state lock poisoned".to_string()),
        };
        *guard = Some(child);
    }

    // Race check: stop() may have run right before we inserted the child.
    if state.cancelled.load(Ordering::SeqCst) {
        if let Ok(mut guard) = state.active_child.lock() {
            if let Some(c) = guard.as_mut() {
                let _ = c.kill();
            }
        }
    }

    let stdout_handle = stdout.map(|mut out| {
        thread::spawn(move || {
            let mut sink = [0u8; 4096];
            while let Ok(n) = out.read(&mut sink) {
                if n == 0 {
                    break;
                }
            }
        })
    });

    let mut fatal_hint: Option<String> = None;
    if let Some(mut err_pipe) = stderr {
        read_delimited_lines(&mut err_pipe, |line| {
            if let Some(parsed) = parse_stderr_line(line) {
                match parsed {
                    ParsedStderrLine::Progress(pct) => {
                        let scaled = (progress_offset + pct * progress_scale).clamp(0.0, 100.0);
                        let _ = tx.send(UpscaleEvent::Progress(scaled));
                    }
                    ParsedStderrLine::Phase(phase) => {
                        let _ = tx.send(UpscaleEvent::Phase(phase.to_string()));
                    }
                    ParsedStderrLine::SuccessMarker => {
                        let scaled = (progress_offset + 100.0 * progress_scale).clamp(0.0, 100.0);
                        let _ = tx.send(UpscaleEvent::Progress(scaled));
                        if batch_mode {
                            let _ = tx.send(UpscaleEvent::BatchFileDone);
                        }
                    }
                    ParsedStderrLine::FatalHint(msg) => {
                        fatal_hint = Some(msg);
                    }
                    ParsedStderrLine::Warning(msg) => {
                        let _ = tx.send(UpscaleEvent::Warning(msg));
                    }
                }
            }
        });
    }

    if let Some(handle) = stdout_handle {
        let _ = handle.join();
    }

    let child_opt = {
        let mut guard = match state.active_child.lock() {
            Ok(g) => g,
            Err(_) => return ChildOutcome::Failed("Runner state lock poisoned".to_string()),
        };
        guard.take()
    };
    let status = match child_opt {
        Some(mut c) => c.wait(),
        None => return ChildOutcome::Cancelled,
    };

    if state.cancelled.load(Ordering::SeqCst) {
        return ChildOutcome::Cancelled;
    }

    match status {
        Ok(exit) if exit.success() => {
            if let Some(hint) = fatal_hint {
                ChildOutcome::Failed(hint)
            } else {
                ChildOutcome::Success
            }
        }
        Ok(exit) => {
            let detail = fatal_hint.unwrap_or_else(|| format!("upscalepeak-bin exited with {exit}"));
            ChildOutcome::Failed(detail)
        }
        Err(err) => ChildOutcome::Failed(format!("Failed waiting for upscalepeak-bin: {err}")),
    }
}

fn read_delimited_lines<R: Read, F: FnMut(&str)>(reader: &mut R, mut on_line: F) {
    let mut buf = [0u8; 1024];
    let mut line_buf = Vec::with_capacity(256);

    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !line_buf.is_empty() {
                            let text = String::from_utf8_lossy(&line_buf);
                            on_line(&text);
                            line_buf.clear();
                        }
                    } else {
                        line_buf.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }

    if !line_buf.is_empty() {
        let text = String::from_utf8_lossy(&line_buf);
        on_line(&text);
    }
}

fn is_supported_metadata_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "jfif" | "webp"
            )
        })
}

fn copy_batch_metadata(src_dir: &Path, dst_dir: &Path, tx: &flume::Sender<UpscaleEvent>) {
    let Ok(src_entries) = fs::read_dir(src_dir) else {
        return;
    };
    let mut src_by_stem: HashMap<String, PathBuf> = HashMap::new();
    for entry in src_entries.flatten() {
        let p = entry.path();
        if p.is_file() && is_supported_metadata_image(&p) {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                src_by_stem.insert(stem.to_string(), p);
            }
        }
    }

    let Ok(dst_entries) = fs::read_dir(dst_dir) else {
        return;
    };
    for entry in dst_entries.flatten() {
        let dst_path = entry.path();
        if !dst_path.is_file() {
            continue;
        }
        let Some(dst_stem) = dst_path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let Some(src_path) = src_by_stem.get(dst_stem) {
            if let Err(err) = copy_image_metadata(src_path, &dst_path) {
                let _ = tx.send(UpscaleEvent::MetadataWarning(format!(
                    "Metadata copy warning for {}: {err:#}",
                    dst_path.display()
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Duration;

    #[test]
    fn test_parse_stderr_lines_variants() {
        assert_eq!(
            parse_stderr_line("0,00%"),
            Some(ParsedStderrLine::Progress(0.0))
        );
        assert_eq!(
            parse_stderr_line("12.50%"),
            Some(ParsedStderrLine::Progress(12.5))
        );
        assert_eq!(
            parse_stderr_line("25,00%"),
            Some(ParsedStderrLine::Progress(25.0))
        );
        assert_eq!(
            parse_stderr_line("100.00"),
            Some(ParsedStderrLine::Progress(100.0))
        );
        assert_eq!(
            parse_stderr_line("Resizing image..."),
            Some(ParsedStderrLine::Phase("resizing"))
        );
        assert_eq!(
            parse_stderr_line("converting output format"),
            Some(ParsedStderrLine::Phase("converting"))
        );
        assert_eq!(
            parse_stderr_line("🙌 Upscayled Successfully!"),
            Some(ParsedStderrLine::SuccessMarker)
        );
        assert!(matches!(
            parse_stderr_line("Invalid GPU device specified"),
            Some(ParsedStderrLine::FatalHint(_))
        ));
        assert!(matches!(
            parse_stderr_line("vkQueueSubmit failed -4"),
            Some(ParsedStderrLine::FatalHint(_))
        ));
        assert!(matches!(
            parse_stderr_line("Error: cannot decode input"),
            Some(ParsedStderrLine::FatalHint(_))
        ));
        assert!(matches!(
            parse_stderr_line("tile size adjusted to 32"),
            Some(ParsedStderrLine::Warning(_))
        ));
        assert_eq!(
            parse_stderr_line("[0 NVIDIA GeForce GTX 1050]  queueC=2[8]  queueG=0[16]"),
            None
        );
    }

    #[test]
    fn test_read_delimited_lines_handles_cr_and_lf() {
        let mut stream = Cursor::new(b"0,00%\r25,00%\r50,00%\n100.00\r\n");
        let mut lines = Vec::new();
        read_delimited_lines(&mut stream, |line| lines.push(line.to_string()));
        assert_eq!(lines, vec!["0,00%", "25,00%", "50,00%", "100.00"]);
    }

    #[test]
    fn test_runner_stop_and_drop_cancel_active_child() {
        let runner = UpscalePeakRunner::new();
        assert!(runner.begin_job().is_ok());

        let (tx, rx) = flume::unbounded();
        let state = Arc::clone(&runner.state);

        // Spawn a real long-lived Windows process (`cmd /c ping -n 30 127.0.0.1`) and kill it via stop().
        let handle = thread::spawn(move || {
            let mut guard = RunningGuard::new(&state);
            let _ = tx.send(UpscaleEvent::Started);
            let args = vec![
                "/C".to_string(),
                "ping".to_string(),
                "-n".to_string(),
                "30".to_string(),
                "127.0.0.1".to_string(),
            ];
            let outcome = run_child_process(
                &state,
                Path::new("cmd.exe"),
                &args,
                &tx,
                0.0,
                1.0,
                false,
            );
            match outcome {
                ChildOutcome::Cancelled => {
                    guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                }
                ChildOutcome::Success => {
                    guard.finish_and_send(&tx, UpscaleEvent::Done(PathBuf::from("unexpected")));
                }
                ChildOutcome::Failed(e) => {
                    guard.finish_and_send(&tx, UpscaleEvent::Error(e));
                }
            }
        });

        // Wait until child is registered, then stop()
        let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(first, UpscaleEvent::Started);
        for _ in 0..50 {
            if runner
                .state
                .active_child
                .lock()
                .map(|g| g.is_some())
                .unwrap_or(false)
            {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        runner.stop();

        let terminal = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(terminal, UpscaleEvent::Cancelled);
        handle.join().unwrap();
        assert!(!runner.is_running());
    }

    #[test]
    fn test_runner_drop_kills_active_child() {
        let (tx, rx) = flume::unbounded();
        let handle = {
            let runner = UpscalePeakRunner::new();
            assert!(runner.begin_job().is_ok());
            let state = Arc::clone(&runner.state);

            let handle = thread::spawn(move || {
                let mut guard = RunningGuard::new(&state);
                let _ = tx.send(UpscaleEvent::Started);
                let args = vec![
                    "/C".to_string(),
                    "ping".to_string(),
                    "-n".to_string(),
                    "30".to_string(),
                    "127.0.0.1".to_string(),
                ];
                let outcome = run_child_process(
                    &state,
                    Path::new("cmd.exe"),
                    &args,
                    &tx,
                    0.0,
                    1.0,
                    false,
                );
                match outcome {
                    ChildOutcome::Cancelled => {
                        guard.finish_and_send(&tx, UpscaleEvent::Cancelled);
                    }
                    ChildOutcome::Success => {
                        guard.finish_and_send(&tx, UpscaleEvent::Done(PathBuf::from("unexpected")));
                    }
                    ChildOutcome::Failed(e) => {
                        guard.finish_and_send(&tx, UpscaleEvent::Error(e));
                    }
                }
            });

            let first = rx.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(first, UpscaleEvent::Started);
            for _ in 0..50 {
                if runner
                    .state
                    .active_child
                    .lock()
                    .map(|g| g.is_some())
                    .unwrap_or(false)
                {
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            // Dropping `runner` here must kill the active child.
            handle
        };

        let terminal = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(terminal, UpscaleEvent::Cancelled);
        handle.join().unwrap();
    }

    #[test]
    fn test_is_running_cleared_before_done_event_and_immediate_restart_succeeds() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_runner_restart_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src_img = dir.join("input.png");
        fs::write(&src_img, b"dummy").unwrap();
        let existing_out = dir.join("input_upscalepeak_4x_upscalepeak-lite-4x.png");
        fs::write(&existing_out, b"already_here").unwrap();

        let paths = RuntimePaths {
            bin_path: dir.join("nonexistent-bin.exe"),
            models_dir: dir.clone(),
            is_installed: false,
        };
        let job = SingleJobConfig {
            image_path: src_img,
            output_dir: dir.clone(),
            model: "upscalepeak-lite-4x".to_string(),
            scale: 4,
            gpu_id: String::new(),
            format: crate::args::SaveFormat::Png,
            custom_width: None,
            tile_size: 0,
            compression: 0,
            tta_mode: false,
            overwrite: false,
            copy_metadata: false,
        };

        let runner = UpscalePeakRunner::new();
        for iter in 0..50 {
            let rx = runner
                .start_single(&paths, job.clone())
                .unwrap_or_else(|e| panic!("iter {iter}: failed to start job: {e}"));
            let mut saw_done = false;
            for ev in rx {
                if matches!(ev, UpscaleEvent::Done(_)) {
                    saw_done = true;
                    assert!(
                        !runner.is_running(),
                        "iter {iter}: is_running() must be false as soon as Done is received"
                    );
                    break;
                }
            }
            assert!(saw_done, "iter {iter}: missing Done event");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_disarmed_running_guard_drop_does_not_clobber_restarted_job() {
        let runner = UpscalePeakRunner::new();
        runner.begin_job().unwrap();
        let (tx, rx) = flume::unbounded();

        let mut guard = RunningGuard::new(&runner.state);
        guard.finish_and_send(&tx, UpscaleEvent::Done(PathBuf::from("job1.png")));
        assert_eq!(rx.recv().unwrap(), UpscaleEvent::Done(PathBuf::from("job1.png")));
        assert!(!runner.is_running());

        // Start a second job BEFORE the first job's RunningGuard is dropped.
        runner.begin_job().unwrap();
        let child = build_command(
            Path::new("cmd.exe"),
            &[
                "/C".to_string(),
                "ping".to_string(),
                "-n".to_string(),
                "30".to_string(),
                "127.0.0.1".to_string(),
            ],
        )
        .spawn()
        .unwrap();
        *runner.state.active_child.lock().unwrap() = Some(child);

        // Dropping the disarmed guard from job 1 must NOT reset running or active_child of job 2.
        drop(guard);
        assert!(
            runner.is_running(),
            "dropping disarmed guard clobbered restarted job's running flag"
        );
        assert!(
            runner.state.active_child.lock().unwrap().is_some(),
            "dropping disarmed guard clobbered restarted job's active_child"
        );

        // Clean up job 2 child and state
        runner.stop();
        if let Some(mut c) = runner.state.active_child.lock().unwrap().take() {
            let _ = c.wait();
        }
        runner.state.finish_job();
    }

    fn test_minimal_exif_bytes() -> img_parts::Bytes {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x010Fu16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(b"UpscalePeak\0");
        img_parts::Bytes::from(tiff)
    }

    fn encode_tiny_png() -> Vec<u8> {
        let img = image::RgbImage::from_pixel(4, 4, image::Rgb([10, 20, 30]));
        let mut cur = std::io::Cursor::new(Vec::new());
        img.write_to(&mut cur, image::ImageFormat::Png).unwrap();
        cur.into_inner()
    }

    fn encode_tiny_jpeg_with_exif() -> Vec<u8> {
        use img_parts::ImageEXIF;
        let img = image::RgbImage::from_pixel(4, 4, image::Rgb([10, 20, 30]));
        let mut cur = std::io::Cursor::new(Vec::new());
        img.write_to(&mut cur, image::ImageFormat::Jpeg).unwrap();
        let mut jpg = img_parts::jpeg::Jpeg::from_bytes(img_parts::Bytes::from(cur.into_inner())).unwrap();
        jpg.set_exif(Some(test_minimal_exif_bytes()));
        let mut out = Vec::new();
        jpg.encoder().write_to(&mut out).unwrap();
        out
    }

    #[test]
    fn test_copy_batch_metadata_skips_sidecars_and_warns_on_corrupt_destination() {
        use img_parts::ImageEXIF;

        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_runner_batch_meta_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let src_dir = dir.join("src");
        let dst_dir = dir.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        // Source photo with EXIF + sidecars sorted lexicographically after `.jpg`
        fs::write(src_dir.join("photo.jpg"), encode_tiny_jpeg_with_exif()).unwrap();
        fs::write(src_dir.join("photo.xmp"), b"<xmp/>").unwrap();
        fs::write(src_dir.join("photo.txt"), b"notes").unwrap();
        fs::write(src_dir.join("photo.json"), b"{}").unwrap();
        fs::write(src_dir.join("photo.aae"), b"aae").unwrap();
        fs::write(dst_dir.join("photo.png"), encode_tiny_png()).unwrap();

        // Second pair whose destination image is corrupt -> must emit MetadataWarning
        fs::write(src_dir.join("corrupt.jpg"), encode_tiny_jpeg_with_exif()).unwrap();
        fs::write(dst_dir.join("corrupt.png"), b"not-a-valid-png").unwrap();

        let (tx, rx) = flume::unbounded();
        copy_batch_metadata(&src_dir, &dst_dir, &tx);
        drop(tx);

        let events: Vec<UpscaleEvent> = rx.iter().collect();
        let parsed_png =
            img_parts::png::Png::from_bytes(img_parts::Bytes::from(fs::read(dst_dir.join("photo.png")).unwrap()))
                .unwrap();
        assert_eq!(
            parsed_png.exif().as_deref(),
            Some(test_minimal_exif_bytes().as_ref()),
            "Sidecar files must not overwrite source image in stem map"
        );
        assert_eq!(
            events.len(),
            1,
            "Expected exactly 1 MetadataWarning for corrupt.png, got: {events:?}"
        );
        assert!(matches!(
            &events[0],
            UpscaleEvent::MetadataWarning(msg) if msg.contains("corrupt.png")
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_start_double_runs_two_passes_and_supports_cancellation() {
        use img_parts::ImageEXIF;

        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_runner_double_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src_img = dir.join("input.jpg");
        fs::write(&src_img, encode_tiny_jpeg_with_exif()).unwrap();
        let template_png = dir.join("template.png");
        fs::write(&template_png, encode_tiny_png()).unwrap();

        let mock_bin = dir.join("mock_double.cmd");
        fs::write(
            &mock_bin,
            "@echo off\r\n\
             set \"TPL=%~dp0template.png\"\r\n\
             set \"OUT=\"\r\n\
             :loop\r\n\
             if \"%~1\"==\"\" goto done\r\n\
             if \"%~1\"==\"-o\" (\r\n\
               set \"OUT=%~2\"\r\n\
               shift /1\r\n\
             )\r\n\
             shift /1\r\n\
             goto loop\r\n\
             :done\r\n\
             >&2 echo 50,00%%\r\n\
             if not \"%OUT%\"==\"\" copy /y \"%TPL%\" \"%OUT%\" >nul\r\n\
             >&2 echo Upscayled Successfully!\r\n",
        )
        .unwrap();

        let out_dir = dir.join("out");
        let paths = RuntimePaths {
            bin_path: mock_bin,
            models_dir: dir.clone(),
            is_installed: false,
        };
        let job = DoubleJobConfig {
            image_path: src_img.clone(),
            output_dir: out_dir.clone(),
            model: "upscalepeak-lite-4x".to_string(),
            scale: 4,
            gpu_id: String::new(),
            format: crate::args::SaveFormat::Png,
            custom_width: None,
            tile_size: 0,
            compression: 0,
            tta_mode: false,
            copy_metadata: true,
        };

        let runner = UpscalePeakRunner::new();
        let rx = runner.start_double(&paths, job.clone()).unwrap();
        let events: Vec<UpscaleEvent> = rx.iter().collect();
        assert!(events.contains(&UpscaleEvent::Phase("pass1".to_string())));
        assert!(events.contains(&UpscaleEvent::Phase("pass2".to_string())));
        let done_path = match events.last() {
            Some(UpscaleEvent::Done(p)) => p.clone(),
            other => panic!("Expected Done event, got {other:?}"),
        };
        let parsed =
            img_parts::png::Png::from_bytes(img_parts::Bytes::from(fs::read(&done_path).unwrap()))
                .unwrap();
        assert_eq!(parsed.exif().as_deref(), Some(test_minimal_exif_bytes().as_ref()));
        assert!(!runner.is_running());

        // Verify cancellation during Pass 1 skips Pass 2 and emits Cancelled
        let slow_bin = dir.join("slow_double.cmd");
        fs::write(&slow_bin, "@echo off\r\nping -n 30 127.0.0.1 >nul\r\n").unwrap();
        let slow_paths = RuntimePaths {
            bin_path: slow_bin,
            models_dir: dir.clone(),
            is_installed: false,
        };
        let cancel_rx = runner.start_double(&slow_paths, job).unwrap();
        let first = cancel_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(first, UpscaleEvent::Started);
        for _ in 0..50 {
            if runner
                .state
                .active_child
                .lock()
                .map(|g| g.is_some())
                .unwrap_or(false)
            {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        runner.stop();
        let rest: Vec<UpscaleEvent> = cancel_rx.iter().collect();
        assert!(!rest.contains(&UpscaleEvent::Phase("pass2".to_string())));
        assert_eq!(rest.last(), Some(&UpscaleEvent::Cancelled));
        assert!(!runner.is_running());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_start_batch_completes_with_batch_events_and_sidecar_safe_metadata() {
        use img_parts::ImageEXIF;

        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_runner_batch_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let in_dir = dir.join("in");
        let out_parent = dir.join("out");
        fs::create_dir_all(&in_dir).unwrap();
        fs::create_dir_all(&out_parent).unwrap();

        fs::write(in_dir.join("a.jpg"), encode_tiny_jpeg_with_exif()).unwrap();
        fs::write(in_dir.join("a.xmp"), b"<xmp/>").unwrap();
        fs::write(in_dir.join("b.jpg"), encode_tiny_jpeg_with_exif()).unwrap();
        fs::write(dir.join("template.png"), encode_tiny_png()).unwrap();

        let mock_batch = dir.join("mock_batch.cmd");
        fs::write(
            &mock_batch,
            "@echo off\r\n\
             set \"TPL=%~dp0template.png\"\r\n\
             set \"OUT=\"\r\n\
             :loop\r\n\
             if \"%~1\"==\"\" goto done\r\n\
             if \"%~1\"==\"-o\" (\r\n\
               set \"OUT=%~2\"\r\n\
               shift /1\r\n\
             )\r\n\
             shift /1\r\n\
             goto loop\r\n\
             :done\r\n\
             copy /y \"%TPL%\" \"%OUT%\\a.png\" >nul\r\n\
             >&2 echo Upscayled Successfully!\r\n\
             copy /y \"%TPL%\" \"%OUT%\\b.png\" >nul\r\n\
             >&2 echo Upscayled Successfully!\r\n",
        )
        .unwrap();

        let runner = UpscalePeakRunner::new();
        let paths = RuntimePaths {
            bin_path: mock_batch,
            models_dir: dir.clone(),
            is_installed: false,
        };
        let rx = runner
            .start_batch(
                &paths,
                BatchJobConfig {
                    batch_folder_path: in_dir,
                    output_dir: out_parent,
                    model: "upscalepeak-lite-4x".to_string(),
                    scale: 4,
                    gpu_id: String::new(),
                    format: crate::args::SaveFormat::Png,
                    custom_width: None,
                    tile_size: 0,
                    compression: 0,
                    tta_mode: false,
                    copy_metadata: true,
                },
            )
            .unwrap();
        let events: Vec<UpscaleEvent> = rx.iter().collect();
        let batch_done_count = events
            .iter()
            .filter(|e| matches!(e, UpscaleEvent::BatchFileDone))
            .count();
        assert_eq!(batch_done_count, 2);
        assert!(!events.iter().any(|e| matches!(e, UpscaleEvent::MetadataWarning(_))));
        let out_dir = match events.last() {
            Some(UpscaleEvent::Done(p)) => p.clone(),
            other => panic!("Expected Done(out_dir), got {other:?}"),
        };
        let parsed_a =
            img_parts::png::Png::from_bytes(img_parts::Bytes::from(fs::read(out_dir.join("a.png")).unwrap()))
                .unwrap();
        assert_eq!(parsed_a.exif().as_deref(), Some(test_minimal_exif_bytes().as_ref()));

        let _ = fs::remove_dir_all(&dir);
    }
}
