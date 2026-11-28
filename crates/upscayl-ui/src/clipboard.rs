use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use gpui::{ClipboardEntry, ClipboardItem, ImageFormat};

use crate::state::{ToastKind, UpscaylState};

/// File extensions accepted for single-image loading, drag-and-drop, and clipboard file pastes.
pub const VALID_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "jfif", "webp"];

static CLIPBOARD_SEQ: AtomicU64 = AtomicU64::new(1);

/// Decoded clipboard payload relevant to Upscayl image input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardExtract {
    ExternalPaths(Vec<PathBuf>),
    ImageBytes {
        format: ImageFormat,
        bytes: Vec<u8>,
    },
    None,
}

/// Classification of dropped OS paths relative to current UI mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropTarget {
    SingleImage(PathBuf),
    BatchDir(PathBuf),
    Invalid,
}

/// Returns `true` if `ext` matches one of `png`, `jpg`, `jpeg`, `jfif`, or `webp` (case-insensitive).
pub fn is_supported_image_extension(ext: &str) -> bool {
    let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    VALID_IMAGE_EXTENSIONS.contains(&normalized.as_str())
}

/// Returns `true` if `path` has a supported image file extension.
pub fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(is_supported_image_extension)
}

/// Extracts copied file paths or raw image bytes from a GPUI [`ClipboardItem`].
pub fn extract_clipboard_content(item: &ClipboardItem) -> ClipboardExtract {
    for entry in item.entries() {
        if let ClipboardEntry::ExternalPaths(paths) = entry {
            let collected: Vec<PathBuf> = paths.paths().to_vec();
            if !collected.is_empty() {
                return ClipboardExtract::ExternalPaths(collected);
            }
        }
    }

    for entry in item.entries() {
        if let ClipboardEntry::Image(img) = entry {
            if !img.bytes().is_empty() {
                return ClipboardExtract::ImageBytes {
                    format: img.format(),
                    bytes: img.bytes().to_vec(),
                };
            }
        }
    }

    ClipboardExtract::None
}

fn map_gpui_image_format(format: ImageFormat) -> Option<image::ImageFormat> {
    match format {
        ImageFormat::Png => Some(image::ImageFormat::Png),
        ImageFormat::Jpeg => Some(image::ImageFormat::Jpeg),
        ImageFormat::Webp => Some(image::ImageFormat::WebP),
        ImageFormat::Gif => Some(image::ImageFormat::Gif),
        ImageFormat::Bmp => Some(image::ImageFormat::Bmp),
        ImageFormat::Tiff => Some(image::ImageFormat::Tiff),
        ImageFormat::Ico => Some(image::ImageFormat::Ico),
        ImageFormat::Pnm => Some(image::ImageFormat::Pnm),
        ImageFormat::Svg => None,
    }
}

/// Converts raw clipboard image bytes (PNG, BMP/DIB, JPEG, WebP, GIF, TIFF) into a PNG file in `target_dir`.
pub fn save_clipboard_image_to_png(
    format: ImageFormat,
    bytes: &[u8],
    target_dir: &Path,
) -> Result<PathBuf> {
    if bytes.is_empty() {
        bail!("Clipboard image payload is empty");
    }

    std::fs::create_dir_all(target_dir).with_context(|| {
        format!(
            "Failed to create clipboard destination folder: {}",
            target_dir.display()
        )
    })?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = CLIPBOARD_SEQ.fetch_add(1, Ordering::Relaxed);
    let out_path = target_dir.join(format!("upscayl_clipboard_{stamp}_{seq}.png"));

    if format == ImageFormat::Png && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        // Verify PNG payload parses cleanly before writing raw bytes directly.
        if image::load_from_memory_with_format(bytes, image::ImageFormat::Png).is_ok() {
            std::fs::write(&out_path, bytes).with_context(|| {
                format!("Failed to write clipboard PNG: {}", out_path.display())
            })?;
            return Ok(out_path);
        }
    }

    let decoded = match map_gpui_image_format(format) {
        Some(img_fmt) => image::load_from_memory_with_format(bytes, img_fmt)
            .or_else(|_| image::load_from_memory(bytes)),
        None => image::load_from_memory(bytes),
    }
    .context("Failed to decode clipboard image bytes")?;

    let mut out_file = std::fs::File::create(&out_path)
        .with_context(|| format!("Failed to create clipboard PNG file: {}", out_path.display()))?;
    decoded
        .write_to(&mut out_file, image::ImageFormat::Png)
        .with_context(|| format!("Failed to encode clipboard PNG: {}", out_path.display()))?;

    Ok(out_path)
}

/// Resolves dropped files/folders into a single-image, batch-folder, or invalid target.
pub fn classify_dropped_paths(paths: &[PathBuf], batch_mode: bool) -> DropTarget {
    if batch_mode {
        if let Some(dir) = paths.iter().find(|p| p.is_dir()) {
            return DropTarget::BatchDir(dir.clone());
        }
        return DropTarget::Invalid;
    }

    if let Some(img) = paths
        .iter()
        .find(|p| !p.is_dir() && is_supported_image_path(p))
    {
        return DropTarget::SingleImage(img.clone());
    }

    if let Some(dir) = paths.iter().find(|p| p.is_dir()) {
        return DropTarget::BatchDir(dir.clone());
    }

    DropTarget::Invalid
}

/// Returns `true` and pushes a warning toast when an active upscale job blocks input replacement.
pub fn guard_input_replacement_while_busy(state: &mut UpscaylState) -> bool {
    if !state.progress.active {
        return false;
    }
    let title = state.t("APP.PROGRESS_BAR.IN_PROGRESS_TITLE").to_string();
    state.push_log("Ignored input replacement while upscale is in progress");
    state.push_toast(
        ToastKind::Warning,
        title,
        "Cannot replace input while an upscale job is running.",
    );
    true
}

/// Applies clipboard contents from `Ctrl+V` onto [`UpscaylState`], loading an image or surfacing a toast.
pub fn apply_clipboard_item_to_state(state: &mut UpscaylState, item: Option<ClipboardItem>) {
    if guard_input_replacement_while_busy(state) {
        return;
    }
    let Some(item) = item else {
        let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
        let desc = state
            .t("ERRORS.INVALID_IMAGE_ERROR.CLIPBOARD_DESCRIPTION")
            .to_string();
        state.push_toast(ToastKind::Warning, title, desc);
        return;
    };

    match extract_clipboard_content(&item) {
        ClipboardExtract::ExternalPaths(paths) => {
            if let Some(valid) = paths
                .iter()
                .find(|p| !p.is_dir() && is_supported_image_path(p))
                .cloned()
            {
                if state.settings.batch_mode {
                    state.set_batch_mode(false);
                }
                if let Err(err) = state.load_image_from_path(valid) {
                    let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                    state.push_toast(ToastKind::Error, title, format!("{err:#}"));
                }
            } else {
                let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                let desc = state
                    .t("ERRORS.INVALID_IMAGE_ERROR.DESCRIPTION")
                    .to_string();
                state.push_toast(ToastKind::Warning, title, desc);
            }
        }
        ClipboardExtract::ImageBytes { format, bytes } => {
            let target_dir = state
                .effective_output_dir()
                .unwrap_or_else(|| std::env::temp_dir().join("upscayl-clipboard"));
            match save_clipboard_image_to_png(format, &bytes, &target_dir) {
                Ok(png_path) => {
                    if state.settings.batch_mode {
                        state.set_batch_mode(false);
                    }
                    if let Err(err) = state.load_image_from_path(png_path) {
                        let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                        state.push_toast(ToastKind::Error, title, format!("{err:#}"));
                    } else {
                        state.push_log("Loaded image from clipboard");
                    }
                }
                Err(err) => {
                    state.push_log(format!("Clipboard paste error: {err:#}"));
                    let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                    state.push_toast(ToastKind::Error, title, format!("{err:#}"));
                }
            }
        }
        ClipboardExtract::None => {
            let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
            let desc = state
                .t("ERRORS.INVALID_IMAGE_ERROR.CLIPBOARD_DESCRIPTION")
                .to_string();
            state.push_toast(ToastKind::Warning, title, desc);
        }
    }
}

/// Applies Windows Drag & Drop [`ExternalPaths`] onto [`UpscaylState`].
pub fn apply_dropped_paths_to_state(state: &mut UpscaylState, paths: &[PathBuf]) {
    if guard_input_replacement_while_busy(state) {
        return;
    }
    match classify_dropped_paths(paths, state.settings.batch_mode) {
        DropTarget::SingleImage(path) => {
            if let Err(err) = state.load_image_from_path(path) {
                let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
                state.push_toast(ToastKind::Error, title, format!("{err:#}"));
            }
        }
        DropTarget::BatchDir(dir) => {
            if !state.settings.batch_mode {
                state.set_batch_mode(true);
            }
            state.push_log(format!("Selected batch folder via drop: {}", dir.display()));
            state.set_selected_batch_dir(dir);
        }
        DropTarget::Invalid => {
            let title = state.t("ERRORS.INVALID_IMAGE_ERROR.TITLE").to_string();
            let desc = if state.settings.batch_mode {
                state
                    .t("APP.RIGHT_PANE_INFO.SELECT_FOLDER_DESCRIPTION")
                    .to_string()
            } else {
                state
                    .t("ERRORS.INVALID_IMAGE_ERROR.DESCRIPTION")
                    .to_string()
            };
            state.push_toast(ToastKind::Warning, title, desc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{ClipboardEntry, ExternalPaths, Image};
    use image::{ImageBuffer, Rgba};

    fn encode_test_image(format: image::ImageFormat) -> Vec<u8> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(2, 2, Rgba([24, 144, 255, 255]));
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), format)
            .unwrap();
        buf
    }

    #[test]
    fn test_supported_image_extension_and_path_validation() {
        for ext in ["png", "PNG", ".jpg", "JPEG", "jfif", "JFIF", "webp", "WebP"] {
            assert!(
                is_supported_image_extension(ext),
                "Expected {ext} to be supported"
            );
        }
        for ext in ["", "txt", "gif", "bmp", "svg", "exe", "tiff"] {
            assert!(
                !is_supported_image_extension(ext),
                "Expected {ext} to be rejected"
            );
        }

        assert!(is_supported_image_path(Path::new(r"C:\img\photo.JFIF")));
        assert!(is_supported_image_path(Path::new(r"C:\img\art.webp")));
        assert!(!is_supported_image_path(Path::new(r"C:\img\readme.txt")));
        assert!(!is_supported_image_path(Path::new(r"C:\img\no_ext")));
    }

    #[test]
    fn test_extract_clipboard_content_image_paths_and_text() {
        let text_only = ClipboardItem::new_string("https://example.com/a.png".to_string());
        assert_eq!(extract_clipboard_content(&text_only), ClipboardExtract::None);

        let png_bytes = encode_test_image(image::ImageFormat::Png);
        let img_item = ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Png, png_bytes.clone()));
        assert_eq!(
            extract_clipboard_content(&img_item),
            ClipboardExtract::ImageBytes {
                format: ImageFormat::Png,
                bytes: png_bytes,
            }
        );

        let bmp_bytes = encode_test_image(image::ImageFormat::Bmp);
        let bmp_item = ClipboardItem::new_image(&Image::from_bytes(ImageFormat::Bmp, bmp_bytes.clone()));
        assert_eq!(
            extract_clipboard_content(&bmp_item),
            ClipboardExtract::ImageBytes {
                format: ImageFormat::Bmp,
                bytes: bmp_bytes,
            }
        );

        let path_item = ClipboardItem::from(ClipboardEntry::ExternalPaths(ExternalPaths(
            vec![PathBuf::from(r"C:\Temp\sample.png")].into(),
        )));
        assert_eq!(
            extract_clipboard_content(&path_item),
            ClipboardExtract::ExternalPaths(vec![PathBuf::from(r"C:\Temp\sample.png")])
        );
    }

    #[test]
    fn test_save_clipboard_image_to_png_roundtrip_png_and_bmp() {
        let dir = std::env::temp_dir().join(format!("upscayl_clip_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let bmp_bytes = encode_test_image(image::ImageFormat::Bmp);
        let saved_bmp = save_clipboard_image_to_png(ImageFormat::Bmp, &bmp_bytes, &dir).unwrap();
        assert!(saved_bmp.is_file());
        assert_eq!(saved_bmp.extension().and_then(|e| e.to_str()), Some("png"));
        assert_eq!(image::image_dimensions(&saved_bmp).unwrap(), (2, 2));

        let png_bytes = encode_test_image(image::ImageFormat::Png);
        let saved_png = save_clipboard_image_to_png(ImageFormat::Png, &png_bytes, &dir).unwrap();
        assert!(saved_png.is_file());
        assert_ne!(saved_png, saved_bmp);
        assert_eq!(image::image_dimensions(&saved_png).unwrap(), (2, 2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_classify_dropped_paths_single_and_batch() {
        let dir = std::env::temp_dir().join(format!("upscayl_drop_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let valid_img = dir.join("photo.jfif");
        std::fs::write(&valid_img, encode_test_image(image::ImageFormat::Jpeg)).unwrap();
        let bad_file = dir.join("notes.txt");
        std::fs::write(&bad_file, b"text").unwrap();

        assert_eq!(
            classify_dropped_paths(&[valid_img.clone()], false),
            DropTarget::SingleImage(valid_img.clone())
        );
        assert_eq!(
            classify_dropped_paths(&[bad_file.clone()], false),
            DropTarget::Invalid
        );
        assert_eq!(
            classify_dropped_paths(&[dir.clone()], false),
            DropTarget::BatchDir(dir.clone())
        );
        assert_eq!(
            classify_dropped_paths(&[dir.clone()], true),
            DropTarget::BatchDir(dir.clone())
        );
        assert_eq!(
            classify_dropped_paths(&[valid_img], true),
            DropTarget::Invalid
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
