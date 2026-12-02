//! Native ONNX Runtime upscaling engine with DirectML GPU acceleration and CPU fallback.

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use half::f16;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use ndarray::Array4;
use ort::environment::Environment;
use ort::ep::{CPU, DirectML};
use ort::session::Session;
use ort::value::{TensorElementType, TensorRef};

use crate::args::SaveFormat;
use crate::runner::UpscaleEvent;

/// Parameters controlling a single ONNX upscaling pass.
#[derive(Debug, Clone)]
pub struct OnnxUpscaleParams<'a> {
    pub onnx_path: &'a Path,
    pub input_path: &'a Path,
    pub output_path: &'a Path,
    pub scale: u8,
    pub gpu_id: &'a str,
    pub format: SaveFormat,
    pub custom_width: Option<u32>,
    pub tile_size: u32,
    pub compression: u8,
    pub tta_mode: bool,
    pub apply_final_output_flags: bool,
    pub progress_offset: f32,
    pub progress_scale: f32,
}

/// Outcome of an ONNX upscaling pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnnxOutcome {
    Success,
    Cancelled,
    Failed(String),
}

fn parse_directml_device_id(gpu_id: &str) -> i32 {
    gpu_id
        .split([',', ' ', ';'])
        .find_map(|tok| tok.trim().parse::<i32>().ok())
        .filter(|&id| id >= 0)
        .unwrap_or(0)
}

static ORT_ENV: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();

fn get_ort_environment() -> Result<&'static Environment> {
    let res = ORT_ENV.get_or_init(|| {
        ort::init()
            .with_name("upscalepeak")
            .build()
            .map_err(|e| e.to_string())
    });
    match res {
        Ok(env) => Ok(env),
        Err(msg) => bail!("Failed to initialize ONNX Runtime environment: {msg}"),
    }
}

/// Creates a multi-threaded CPU-only ONNX Runtime [`Session`].
pub fn build_onnx_cpu_session(onnx_path: &Path) -> Result<Session> {
    let env = get_ort_environment()?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    Session::builder(env)
        .map_err(|e| anyhow::anyhow!("Failed to initialize ONNX Runtime session builder: {e}"))?
        .with_intra_threads(threads)
        .map_err(|e| anyhow::anyhow!("Failed to configure CPU intra-op threads: {e}"))?
        .with_execution_providers([CPU::default().build()])
        .map_err(|e| anyhow::anyhow!("Failed to configure CPU execution provider: {e}"))?
        .commit_from_file(onnx_path)
        .map_err(|e| {
            anyhow::anyhow!("Failed to load ONNX model '{}': {e}", onnx_path.display())
        })
}

/// Creates an ONNX Runtime [`Session`] with DirectML GPU acceleration and automatic CPU fallback.
///
/// Returns `(session, using_directml)`. Passing `gpu_id = "cpu"` skips DirectML directly.
pub fn build_onnx_session(onnx_path: &Path, gpu_id: &str) -> Result<(Session, bool)> {
    if gpu_id.trim().eq_ignore_ascii_case("cpu") {
        let cpu_session = build_onnx_cpu_session(onnx_path)?;
        return Ok((cpu_session, false));
    }

    let env = get_ort_environment()?;
    let device_id = parse_directml_device_id(gpu_id);

    if let Ok(builder) = Session::builder(env) {
        if let Ok(builder) = builder.with_memory_pattern(false) {
            if let Ok(builder) = builder.with_parallel_execution(false) {
                if let Ok(mut builder) = builder.with_execution_providers([
                    DirectML::default().with_device_id(device_id).build(),
                    CPU::default().build(),
                ]) {
                    if let Ok(session) = builder.commit_from_file(onnx_path) {
                        return Ok((session, true));
                    }
                }
            }
        }
    }

    let cpu_session = build_onnx_cpu_session(onnx_path)?;
    Ok((cpu_session, false))
}

fn detect_static_spatial_dims(session: &Session) -> Option<(u32, u32)> {
    let shape = session.inputs().first()?.dtype().tensor_shape()?;
    if shape.len() == 4 && shape[2] > 0 && shape[3] > 0 {
        Some((shape[2] as u32, shape[3] as u32))
    } else {
        None
    }
}

fn align_tile_dim(dim: usize, fixed: Option<u32>) -> usize {
    match fixed {
        Some(f) => f as usize,
        None => dim.div_ceil(16).max(1) * 16,
    }
}

/// Detects silent DirectML corruption (NaN/Inf or >= 98% identical `scale_x x scale_y`
/// nearest-neighbor blocks on a non-flat input tile, caused by zeroed-out residual branches).
pub(crate) fn is_degenerate_directml_output(
    tile_in: &Array4<f32>,
    tile_out: &Array4<f32>,
    scale_x: usize,
    scale_y: usize,
) -> bool {
    if tile_out.iter().any(|v| !v.is_finite()) {
        return true;
    }
    if scale_x < 2 || scale_y < 2 {
        return false;
    }

    let (_, _, in_h, in_w) = tile_in.dim();
    let (_, _, out_h, out_w) = tile_out.dim();
    if in_h < 2 || in_w < 2 || out_h < scale_y * 2 || out_w < scale_x * 2 {
        return false;
    }

    // Confirm the input tile is not completely flat/solid before checking for blocky output.
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let step_iy = (in_h / 8).max(1);
    let step_ix = (in_w / 8).max(1);
    for y in (0..in_h).step_by(step_iy) {
        for x in (0..in_w).step_by(step_ix) {
            for c in 0..3 {
                let v = tile_in[[0, c, y, x]];
                if v < min_v {
                    min_v = v;
                }
                if v > max_v {
                    max_v = v;
                }
            }
        }
    }
    if (max_v - min_v) <= 0.02 {
        return false;
    }

    let blocks_y = in_h.min(out_h / scale_y);
    let blocks_x = in_w.min(out_w / scale_x);
    let step_by = (blocks_y / 16).max(1);
    let step_bx = (blocks_x / 16).max(1);

    let mut sampled = 0usize;
    let mut identical = 0usize;

    for by in (0..blocks_y).step_by(step_by) {
        for bx in (0..blocks_x).step_by(step_bx) {
            sampled += 1;
            let oy0 = by * scale_y;
            let ox0 = bx * scale_x;
            let r0 = tile_out[[0, 0, oy0, ox0]];
            let g0 = tile_out[[0, 1, oy0, ox0]];
            let b0 = tile_out[[0, 2, oy0, ox0]];

            let mut all_same = true;
            'block: for dy in 0..scale_y {
                for dx in 0..scale_x {
                    if dy == 0 && dx == 0 {
                        continue;
                    }
                    let dr = (tile_out[[0, 0, oy0 + dy, ox0 + dx]] - r0).abs();
                    let dg = (tile_out[[0, 1, oy0 + dy, ox0 + dx]] - g0).abs();
                    let db = (tile_out[[0, 2, oy0 + dy, ox0 + dx]] - b0).abs();
                    if dr > 1e-4 || dg > 1e-4 || db > 1e-4 {
                        all_same = false;
                        break 'block;
                    }
                }
            }
            if all_same {
                identical += 1;
            }
        }
    }

    sampled > 0 && (identical * 100 >= sampled * 98)
}

fn copy_output_array_f32<T: Copy>(
    shape: &[usize],
    get_val: impl Fn(usize, usize, usize) -> f32,
) -> Result<Array4<f32>> {
    if shape.len() != 4 || shape[0] != 1 || shape[1] < 3 {
        bail!(
            "Unsupported ONNX output tensor shape {:?}; expected [1, 3, H, W]",
            shape
        );
    }
    let (c, h, w) = (shape[1], shape[2], shape[3]);
    let mut owned = Array4::<f32>::zeros((1, 3, h, w));
    for ch in 0..3.min(c) {
        for y in 0..h {
            for x in 0..w {
                owned[[0, ch, y, x]] = get_val(ch, y, x);
            }
        }
    }
    Ok(owned)
}

fn run_tile_inference(
    session: &mut Session,
    input_name: &str,
    tile: &Array4<f32>,
) -> Result<Array4<f32>> {
    let input_is_f16 = session
        .inputs()
        .first()
        .and_then(|o| o.dtype().tensor_type())
        == Some(TensorElementType::Float16);

    let outputs = if input_is_f16 {
        let tile_f16 = tile.mapv(f16::from_f32);
        let tensor_ref =
            TensorRef::from_array_view(&tile_f16).context("Failed to wrap f16 tile tensor")?;
        session
            .run(ort::inputs![input_name => tensor_ref])
            .context("ONNX inference execution failed")?
    } else {
        let tensor_ref =
            TensorRef::from_array_view(tile).context("Failed to wrap tile tensor")?;
        session
            .run(ort::inputs![input_name => tensor_ref])
            .context("ONNX inference execution failed")?
    };

    if outputs.len() == 0 {
        bail!("ONNX model produced zero outputs");
    }

    let out_is_f16 = outputs[0].dtype().tensor_type() == Some(TensorElementType::Float16);
    if out_is_f16 {
        let view = outputs[0]
            .try_extract_array::<f16>()
            .context("ONNX model output is not an f16 tensor")?;
        let shape = view.shape();
        copy_output_array_f32::<f16>(shape, |ch, y, x| view[[0, ch, y, x]].to_f32())
    } else {
        let view = outputs[0]
            .try_extract_array::<f32>()
            .context("ONNX model output is not an f32 tensor")?;
        let shape = view.shape();
        copy_output_array_f32::<f32>(shape, |ch, y, x| view[[0, ch, y, x]])
    }
}

fn run_tile_with_optional_tta(
    session: &mut Session,
    input_name: &str,
    tile: &Array4<f32>,
    tta_mode: bool,
) -> Result<Array4<f32>> {
    let base = run_tile_inference(session, input_name, tile)?;
    if !tta_mode {
        return Ok(base);
    }

    let (_, _, h, w) = tile.dim();
    let mut flipped_in = Array4::<f32>::zeros((1, 3, h, w));
    for ch in 0..3 {
        for y in 0..h {
            for x in 0..w {
                flipped_in[[0, ch, y, x]] = tile[[0, ch, y, w - 1 - x]];
            }
        }
    }
    let flipped_out = run_tile_inference(session, input_name, &flipped_in)?;
    let (_, _, oh, ow) = base.dim();
    let mut avg = Array4::<f32>::zeros((1, 3, oh, ow));
    for ch in 0..3 {
        for y in 0..oh {
            for x in 0..ow {
                avg[[0, ch, y, x]] =
                    0.5 * (base[[0, ch, y, x]] + flipped_out[[0, ch, y, ow - 1 - x]]);
            }
        }
    }
    Ok(avg)
}

fn save_output_image(
    rgb: &RgbImage,
    alpha: Option<&image::GrayImage>,
    output_path: &Path,
    format: SaveFormat,
    compression: u8,
) -> Result<()> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create output directory '{}'", parent.display()))?;
    }

    match format {
        SaveFormat::Jpg => {
            let quality = 100u8.saturating_sub(compression).clamp(10, 100);
            let file = File::create(output_path)
                .with_context(|| format!("Failed to create '{}'", output_path.display()))?;
            let mut writer = BufWriter::new(file);
            let mut encoder = JpegEncoder::new_with_quality(&mut writer, quality);
            encoder
                .encode(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    image::ExtendedColorType::Rgb8,
                )
                .with_context(|| format!("Failed to encode JPEG '{}'", output_path.display()))?;
        }
        SaveFormat::Png | SaveFormat::Webp => {
            let img_fmt = match format {
                SaveFormat::Png => ImageFormat::Png,
                SaveFormat::Webp => ImageFormat::WebP,
                SaveFormat::Jpg => unreachable!(),
            };
            if let Some(alpha_plane) = alpha {
                let (w, h) = rgb.dimensions();
                let mut rgba = RgbaImage::new(w, h);
                for y in 0..h {
                    for x in 0..w {
                        let p = rgb.get_pixel(x, y);
                        let a = alpha_plane.get_pixel(x, y)[0];
                        rgba.put_pixel(x, y, Rgba([p[0], p[1], p[2], a]));
                    }
                }
                rgba.save_with_format(output_path, img_fmt).with_context(|| {
                    format!("Failed to save image '{}'", output_path.display())
                })?;
            } else {
                rgb.save_with_format(output_path, img_fmt).with_context(|| {
                    format!("Failed to save image '{}'", output_path.display())
                })?;
            }
        }
    }

    Ok(())
}

/// Runs tiled ONNX upscaling on a single image, emitting progress/phase events and checking `cancelled`.
pub fn upscale_image_onnx(
    params: &OnnxUpscaleParams<'_>,
    cancelled: &AtomicBool,
    tx: &flume::Sender<UpscaleEvent>,
) -> OnnxOutcome {
    match upscale_image_onnx_inner(params, cancelled, tx) {
        Ok(true) => OnnxOutcome::Success,
        Ok(false) => OnnxOutcome::Cancelled,
        Err(err) => OnnxOutcome::Failed(format!("{err:#}")),
    }
}

fn upscale_image_onnx_inner(
    params: &OnnxUpscaleParams<'_>,
    cancelled: &AtomicBool,
    tx: &flume::Sender<UpscaleEvent>,
) -> Result<bool> {
    if cancelled.load(Ordering::SeqCst) {
        return Ok(false);
    }

    let (mut session, mut using_directml) = build_onnx_session(params.onnx_path, params.gpu_id)?;
    let input_name = session
        .inputs()
        .first()
        .map(|o| o.name().to_string())
        .unwrap_or_else(|| "input".to_string());
    let static_dims = detect_static_spatial_dims(&session);

    let dyn_img = image::open(params.input_path)
        .with_context(|| format!("Failed to open input image '{}'", params.input_path.display()))?;
    let (orig_w, orig_h) = dyn_img.dimensions();
    if orig_w == 0 || orig_h == 0 {
        bail!("Input image has zero dimensions");
    }

    let has_alpha = dyn_img.color().has_alpha();
    let alpha_orig = if has_alpha {
        Some(dyn_img.to_rgba8().pixels().map(|p| p[3]).collect::<Vec<u8>>())
    } else {
        None
    };
    let rgb_img = dyn_img.to_rgb8();

    let mut tile_size = if params.tile_size > 0 {
        params.tile_size.clamp(32, 1024)
    } else {
        256
    };
    let mut tile_pad = if orig_w <= tile_size && orig_h <= tile_size {
        0u32
    } else {
        16u32
    };
    if let Some((fh, fw)) = static_dims {
        let min_fixed = fh.min(fw);
        if min_fixed <= 32 {
            tile_pad = 0;
            tile_size = min_fixed;
        } else {
            tile_size = tile_size.min(min_fixed - 2 * tile_pad).max(16);
        }
    }

    let tiles_x = orig_w.div_ceil(tile_size);
    let tiles_y = orig_h.div_ceil(tile_size);
    let total_tiles = (tiles_x * tiles_y).max(1);

    let mut out_rgb: Option<RgbImage> = None;
    let mut scale_x: u32 = 1;
    let mut scale_y: u32 = 1;
    let mut done_tiles = 0u32;

    for ty in 0..tiles_y {
        for tx_idx in 0..tiles_x {
            if cancelled.load(Ordering::SeqCst) {
                return Ok(false);
            }

            let in_x0 = tx_idx * tile_size;
            let in_y0 = ty * tile_size;
            let in_x1 = (in_x0 + tile_size).min(orig_w);
            let in_y1 = (in_y0 + tile_size).min(orig_h);

            let pad_x0 = in_x0.saturating_sub(tile_pad);
            let pad_y0 = in_y0.saturating_sub(tile_pad);
            let pad_x1 = (in_x1 + tile_pad).min(orig_w);
            let pad_y1 = (in_y1 + tile_pad).min(orig_h);

            let crop_w = (pad_x1 - pad_x0) as usize;
            let crop_h = (pad_y1 - pad_y0) as usize;
            let aligned_h = align_tile_dim(crop_h, static_dims.map(|(h, _)| h));
            let aligned_w = align_tile_dim(crop_w, static_dims.map(|(_, w)| w));

            let mut tile_tensor = Array4::<f32>::zeros((1, 3, aligned_h, aligned_w));
            for y in 0..aligned_h {
                let src_y = pad_y0 + (y.min(crop_h.saturating_sub(1))) as u32;
                for x in 0..aligned_w {
                    let src_x = pad_x0 + (x.min(crop_w.saturating_sub(1))) as u32;
                    let px = rgb_img.get_pixel(src_x, src_y);
                    tile_tensor[[0, 0, y, x]] = px[0] as f32 / 255.0;
                    tile_tensor[[0, 1, y, x]] = px[1] as f32 / 255.0;
                    tile_tensor[[0, 2, y, x]] = px[2] as f32 / 255.0;
                }
            }

            let mut tile_out = match run_tile_with_optional_tta(
                &mut session,
                &input_name,
                &tile_tensor,
                params.tta_mode,
            ) {
                Ok(out) => out,
                Err(dml_err) if using_directml => {
                    using_directml = false;
                    let _ = tx.send(UpscaleEvent::Warning(format!(
                        "DirectML GPU inference failed ({dml_err}); falling back to CPU execution."
                    )));
                    session = build_onnx_cpu_session(params.onnx_path)?;
                    run_tile_with_optional_tta(
                        &mut session,
                        &input_name,
                        &tile_tensor,
                        params.tta_mode,
                    )?
                }
                Err(err) => return Err(err),
            };

            if using_directml && done_tiles == 0 {
                let (_, _, oh, ow) = tile_out.dim();
                let sx = (ow / aligned_w.max(1)).max(1);
                let sy = (oh / aligned_h.max(1)).max(1);
                if is_degenerate_directml_output(&tile_tensor, &tile_out, sx, sy) {
                    using_directml = false;
                    let _ = tx.send(UpscaleEvent::Warning(
                        "DirectML GPU produced degenerate output for this ONNX model; switching to CPU for full quality.".to_string(),
                    ));
                    session = build_onnx_cpu_session(params.onnx_path)?;
                    tile_out = run_tile_with_optional_tta(
                        &mut session,
                        &input_name,
                        &tile_tensor,
                        params.tta_mode,
                    )?;
                }
            }
            let (_, _, out_tile_h, out_tile_w) = tile_out.dim();

            if out_rgb.is_none() {
                scale_x = (out_tile_w / aligned_w.max(1)).max(1) as u32;
                scale_y = (out_tile_h / aligned_h.max(1)).max(1) as u32;
                out_rgb = Some(RgbImage::new(
                    orig_w.saturating_mul(scale_x),
                    orig_h.saturating_mul(scale_y),
                ));
            }

            let dest = out_rgb.as_mut().expect("output buffer initialized");
            let valid_w = (in_x1 - in_x0) * scale_x;
            let valid_h = (in_y1 - in_y0) * scale_y;
            let src_off_x = (in_x0 - pad_x0) * scale_x;
            let src_off_y = (in_y0 - pad_y0) * scale_y;
            let dst_off_x = in_x0 * scale_x;
            let dst_off_y = in_y0 * scale_y;

            for y in 0..valid_h {
                let sy = (src_off_y + y) as usize;
                let dy = dst_off_y + y;
                if sy >= out_tile_h || dy >= dest.height() {
                    continue;
                }
                for x in 0..valid_w {
                    let sx = (src_off_x + x) as usize;
                    let dx = dst_off_x + x;
                    if sx >= out_tile_w || dx >= dest.width() {
                        continue;
                    }
                    let r = (tile_out[[0, 0, sy, sx]].clamp(0.0, 1.0) * 255.0).round() as u8;
                    let g = (tile_out[[0, 1, sy, sx]].clamp(0.0, 1.0) * 255.0).round() as u8;
                    let b = (tile_out[[0, 2, sy, sx]].clamp(0.0, 1.0) * 255.0).round() as u8;
                    dest.put_pixel(dx, dy, Rgb([r, g, b]));
                }
            }

            done_tiles += 1;
            let tile_pct = (done_tiles as f32 / total_tiles as f32) * 100.0;
            let scaled_pct =
                (params.progress_offset + tile_pct * params.progress_scale).clamp(0.0, 100.0);
            let _ = tx.send(UpscaleEvent::Progress(scaled_pct));
        }
    }

    if cancelled.load(Ordering::SeqCst) {
        return Ok(false);
    }

    let mut final_rgb = out_rgb.unwrap_or_else(|| RgbImage::new(orig_w, orig_h));

    if params.apply_final_output_flags {
        if let Some(target_w) = params.custom_width.filter(|&w| w > 0) {
            let target_h = ((final_rgb.height() as u64 * target_w as u64
                + (final_rgb.width() as u64 / 2))
                / final_rgb.width().max(1) as u64)
                .max(1) as u32;
            if final_rgb.width() != target_w || final_rgb.height() != target_h {
                let _ = tx.send(UpscaleEvent::Phase("resizing".to_string()));
                final_rgb = DynamicImage::ImageRgb8(final_rgb)
                    .resize_exact(target_w, target_h, FilterType::Lanczos3)
                    .to_rgb8();
            }
        } else if params.scale > 0 && params.scale as u32 != scale_x {
            let target_w = orig_w.saturating_mul(params.scale as u32);
            let target_h = orig_h.saturating_mul(params.scale as u32);
            if final_rgb.width() != target_w || final_rgb.height() != target_h {
                let _ = tx.send(UpscaleEvent::Phase("resizing".to_string()));
                final_rgb = DynamicImage::ImageRgb8(final_rgb)
                    .resize_exact(target_w, target_h, FilterType::Lanczos3)
                    .to_rgb8();
            }
        }
    }

    let final_alpha = alpha_orig.and_then(|raw_alpha| {
        let alpha_img = image::GrayImage::from_raw(orig_w, orig_h, raw_alpha)?;
        if alpha_img.width() == final_rgb.width() && alpha_img.height() == final_rgb.height() {
            Some(alpha_img)
        } else {
            Some(
                DynamicImage::ImageLuma8(alpha_img)
                    .resize_exact(final_rgb.width(), final_rgb.height(), FilterType::Lanczos3)
                    .to_luma8(),
            )
        }
    });

    save_output_image(
        &final_rgb,
        final_alpha.as_ref(),
        params.output_path,
        params.format,
        params.compression,
    )?;

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn pb_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let b = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                break;
            }
            out.push(b | 0x80);
        }
    }

    fn pb_bytes(field: u32, data: &[u8], out: &mut Vec<u8>) {
        pb_varint(((field as u64) << 3) | 2, out);
        pb_varint(data.len() as u64, out);
        out.extend_from_slice(data);
    }

    fn pb_varint_field(field: u32, v: u64, out: &mut Vec<u8>) {
        pb_varint(((field as u64) << 3) | 0, out);
        pb_varint(v, out);
    }

    fn pb_tensor_value_info_with_type(name: &str, elem_type: u64) -> Vec<u8> {
        let mut dims = Vec::new();
        for (idx, val) in [(0, Some(1i64)), (1, Some(3i64)), (2, None), (3, None)] {
            let mut d = Vec::new();
            match val {
                Some(n) => pb_varint_field(1, n as u64, &mut d),
                None => pb_bytes(2, if idx == 2 { b"H" } else { b"W" }, &mut d),
            }
            pb_bytes(1, &d, &mut dims);
        }
        let mut tensor_type = Vec::new();
        pb_varint_field(1, elem_type, &mut tensor_type);
        pb_bytes(2, &dims, &mut tensor_type);
        let mut type_proto = Vec::new();
        pb_bytes(1, &tensor_type, &mut type_proto);
        let mut vi = Vec::new();
        pb_bytes(1, name.as_bytes(), &mut vi);
        pb_bytes(2, &type_proto, &mut vi);
        vi
    }

    fn pb_tensor_value_info(name: &str) -> Vec<u8> {
        pb_tensor_value_info_with_type(name, 1) // FLOAT
    }

    fn pb_float_tensor(name: &str, dims: &[i64], vals: &[f32]) -> Vec<u8> {
        let mut t = Vec::new();
        for &d in dims {
            pb_varint_field(1, d as u64, &mut t);
        }
        pb_varint_field(2, 1, &mut t); // FLOAT
        let mut raw = Vec::with_capacity(vals.len() * 4);
        for &v in vals {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        pb_bytes(9, &raw, &mut t);
        pb_bytes(8, name.as_bytes(), &mut t);
        t
    }

    /// Builds a valid minimal ONNX ModelProto (opset 13) performing 2x spatial Resize.
    pub(crate) fn build_minimal_2x_onnx_model_bytes() -> Vec<u8> {
        build_minimal_2x_onnx_model_bytes_with_elem_type(1)
    }

    fn build_minimal_2x_onnx_model_bytes_with_elem_type(elem_type: u64) -> Vec<u8> {
        let mut attr_mode = Vec::new();
        pb_bytes(1, b"mode", &mut attr_mode);
        pb_bytes(4, b"nearest", &mut attr_mode);
        pb_varint_field(20, 3, &mut attr_mode); // STRING

        let mut node = Vec::new();
        pb_bytes(1, b"input", &mut node);
        pb_bytes(1, b"", &mut node); // roi
        pb_bytes(1, b"scales", &mut node);
        pb_bytes(2, b"output", &mut node);
        pb_bytes(4, b"Resize", &mut node);
        pb_bytes(5, &attr_mode, &mut node);

        let scales = pb_float_tensor("scales", &[4], &[1.0, 1.0, 2.0, 2.0]);
        let input_vi = pb_tensor_value_info_with_type("input", elem_type);
        let output_vi = pb_tensor_value_info_with_type("output", elem_type);

        let mut graph = Vec::new();
        pb_bytes(1, &node, &mut graph);
        pb_bytes(2, b"upscalepeak_test_2x", &mut graph);
        pb_bytes(5, &scales, &mut graph);
        pb_bytes(11, &input_vi, &mut graph);
        pb_bytes(12, &output_vi, &mut graph);

        let mut opset = Vec::new();
        pb_varint_field(2, 13, &mut opset);

        let mut model = Vec::new();
        pb_varint_field(1, 7, &mut model); // ir_version = 7
        pb_bytes(7, &graph, &mut model);
        pb_bytes(8, &opset, &mut model);
        model
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("upscalepeak_onnx_test_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_onnx_upscale_2x_rgba_custom_width_and_cancel() {
        let dir = temp_dir("core");
        let onnx_path = dir.join("tiny-2x.onnx");
        fs::write(&onnx_path, build_minimal_2x_onnx_model_bytes()).unwrap();

        let in_png = dir.join("input.png");
        let rgba = RgbaImage::from_fn(24, 16, |x, y| {
            Rgba([(x * 10) as u8, (y * 12) as u8, 128, 200])
        });
        rgba.save(&in_png).unwrap();

        let out_2x = dir.join("out_2x.png");
        let cancelled = AtomicBool::new(false);
        let (tx, rx) = flume::unbounded();

        let outcome = upscale_image_onnx(
            &OnnxUpscaleParams {
                onnx_path: &onnx_path,
                input_path: &in_png,
                output_path: &out_2x,
                scale: 2,
                gpu_id: "",
                format: SaveFormat::Png,
                custom_width: None,
                tile_size: 16, // exercises multi-tile stitching + padding
                compression: 0,
                tta_mode: true,
                apply_final_output_flags: true,
                progress_offset: 0.0,
                progress_scale: 1.0,
            },
            &cancelled,
            &tx,
        );
        assert_eq!(outcome, OnnxOutcome::Success);
        let out_img = image::open(&out_2x).unwrap();
        assert_eq!(out_img.dimensions(), (48, 32));
        assert!(out_img.color().has_alpha());
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| matches!(e, UpscaleEvent::Progress(_))));

        // Custom width resize
        let out_cw = dir.join("out_cw.jpg");
        let outcome_cw = upscale_image_onnx(
            &OnnxUpscaleParams {
                onnx_path: &onnx_path,
                input_path: &in_png,
                output_path: &out_cw,
                scale: 2,
                gpu_id: "0",
                format: SaveFormat::Jpg,
                custom_width: Some(60),
                tile_size: 0,
                compression: 15,
                tta_mode: false,
                apply_final_output_flags: true,
                progress_offset: 0.0,
                progress_scale: 1.0,
            },
            &cancelled,
            &tx,
        );
        assert_eq!(outcome_cw, OnnxOutcome::Success);
        assert_eq!(image::open(&out_cw).unwrap().dimensions(), (60, 40));

        // Pre-cancelled stops immediately
        cancelled.store(true, Ordering::SeqCst);
        let out_cancel = dir.join("out_cancel.png");
        let outcome_cancel = upscale_image_onnx(
            &OnnxUpscaleParams {
                onnx_path: &onnx_path,
                input_path: &in_png,
                output_path: &out_cancel,
                scale: 2,
                gpu_id: "",
                format: SaveFormat::Png,
                custom_width: None,
                tile_size: 0,
                compression: 0,
                tta_mode: false,
                apply_final_output_flags: true,
                progress_offset: 0.0,
                progress_scale: 1.0,
            },
            &cancelled,
            &tx,
        );
        assert_eq!(outcome_cancel, OnnxOutcome::Cancelled);
        assert!(!out_cancel.exists());

        // Odd image dimensions (17x13) with multi-tile alignment to multiples of 16
        cancelled.store(false, Ordering::SeqCst);
        let odd_png = dir.join("odd.png");
        let odd_img = RgbImage::from_fn(17, 13, |x, y| Rgb([(x * 11) as u8, (y * 15) as u8, 99]));
        odd_img.save(&odd_png).unwrap();
        let out_odd = dir.join("out_odd.png");
        let outcome_odd = upscale_image_onnx(
            &OnnxUpscaleParams {
                onnx_path: &onnx_path,
                input_path: &odd_png,
                output_path: &out_odd,
                scale: 2,
                gpu_id: "",
                format: SaveFormat::Png,
                custom_width: None,
                tile_size: 12,
                compression: 0,
                tta_mode: false,
                apply_final_output_flags: true,
                progress_offset: 0.0,
                progress_scale: 1.0,
            },
            &cancelled,
            &tx,
        );
        assert_eq!(outcome_odd, OnnxOutcome::Success);
        assert_eq!(image::open(&out_odd).unwrap().dimensions(), (34, 26));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_is_degenerate_directml_output_detects_nearest_blocks_and_allows_real_sr() {
        let mut varied_in = Array4::<f32>::zeros((1, 3, 16, 16));
        for y in 0..16 {
            for x in 0..16 {
                let v = (x + y) as f32 / 30.0;
                varied_in[[0, 0, y, x]] = v;
                varied_in[[0, 1, y, x]] = v * 0.5;
                varied_in[[0, 2, y, x]] = 1.0 - v;
            }
        }

        // Nearest-neighbor 2x output on varied input -> degenerate
        let mut nearest_out = Array4::<f32>::zeros((1, 3, 32, 32));
        for y in 0..32 {
            for x in 0..32 {
                for c in 0..3 {
                    nearest_out[[0, c, y, x]] = varied_in[[0, c, y / 2, x / 2]];
                }
            }
        }
        assert!(is_degenerate_directml_output(&varied_in, &nearest_out, 2, 2));

        // Real SR varying 2x output -> NOT degenerate
        let mut sr_out = nearest_out.clone();
        for y in 0..32 {
            for x in 0..32 {
                sr_out[[0, 0, y, x]] += (x as f32) * 0.005 + (y as f32) * 0.003;
            }
        }
        assert!(!is_degenerate_directml_output(&varied_in, &sr_out, 2, 2));

        // Flat solid input + 2x nearest output -> NOT degenerate
        let flat_in = Array4::<f32>::from_elem((1, 3, 16, 16), 0.5);
        let flat_out = Array4::<f32>::from_elem((1, 3, 32, 32), 0.5);
        assert!(!is_degenerate_directml_output(&flat_in, &flat_out, 2, 2));

        // NaN output -> degenerate
        let mut nan_out = sr_out;
        nan_out[[0, 0, 5, 5]] = f32::NAN;
        assert!(is_degenerate_directml_output(&varied_in, &nan_out, 2, 2));
    }

    #[test]
    fn test_onnx_fp16_model_upscale_2x() {
        let dir = temp_dir("fp16");
        let onnx_path = dir.join("tiny-2x-fp16.onnx");
        // elem_type = 10 -> ONNX FLOAT16
        fs::write(&onnx_path, build_minimal_2x_onnx_model_bytes_with_elem_type(10)).unwrap();

        let in_png = dir.join("in.png");
        let rgb = RgbImage::from_fn(16, 16, |x, y| Rgb([(x * 15) as u8, (y * 15) as u8, 200]));
        rgb.save(&in_png).unwrap();

        let out_png = dir.join("out_fp16.png");
        let cancelled = AtomicBool::new(false);
        let (tx, _rx) = flume::unbounded();

        let outcome = upscale_image_onnx(
            &OnnxUpscaleParams {
                onnx_path: &onnx_path,
                input_path: &in_png,
                output_path: &out_png,
                scale: 2,
                gpu_id: "",
                format: SaveFormat::Png,
                custom_width: None,
                tile_size: 0,
                compression: 0,
                tta_mode: false,
                apply_final_output_flags: true,
                progress_offset: 0.0,
                progress_scale: 1.0,
            },
            &cancelled,
            &tx,
        );
        assert_eq!(outcome, OnnxOutcome::Success);
        assert_eq!(image::open(&out_png).unwrap().dimensions(), (32, 32));

        let _ = fs::remove_dir_all(&dir);
    }
}
