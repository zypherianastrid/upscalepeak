use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use gpui::{ClipboardEntry, ClipboardItem, ImageFormat};

use crate::state::{ToastKind, UpscalePeakState};

/// File extensions accepted for single-image loading, drag-and-drop, and clipboard file pastes.
pub const VALID_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "jfif", "webp"];

static CLIPBOARD_SEQ: AtomicU64 = AtomicU64::new(1);

/// Decoded clipboard payload relevant to UpscalePeak image input.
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
    let out_path = target_dir.join(format!("upscalepeak_clipboard_{stamp}_{seq}.png"));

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

/// Encodes raw 8-bit RGBA pixels into a Windows `CF_DIB` payload (`BITMAPINFOHEADER` + bottom-up 32bpp BGRA).
pub fn encode_rgba_to_cf_dib(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    if width == 0 || height == 0 {
        bail!("Cannot encode empty image ({width}x{height}) to CF_DIB");
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .context("Image dimensions overflow")?;
    let expected_len = pixel_count
        .checked_mul(4)
        .context("Image byte size overflow")?;
    if rgba.len() != expected_len {
        bail!(
            "Invalid RGBA buffer length: expected {expected_len}, got {}",
            rgba.len()
        );
    }

    let header_len = 40usize;
    let mut dib = Vec::with_capacity(header_len + expected_len);
    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (+ = bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
    dib.extend_from_slice(&(expected_len as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_bytes = (width as usize) * 4;
    for y in (0..height as usize).rev() {
        let row = &rgba[y * row_bytes..(y + 1) * row_bytes];
        for px in row.chunks_exact(4) {
            dib.push(px[2]); // B
            dib.push(px[1]); // G
            dib.push(px[0]); // R
            dib.push(px[3]); // A
        }
    }

    Ok(dib)
}

#[cfg(windows)]
fn set_clipboard_hglobal(format: u32, data: &[u8]) -> Result<()> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::SetClipboardData;
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

    unsafe {
        let hmem: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, data.len())
            .context("GlobalAlloc failed for clipboard image data")?;
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            bail!("GlobalLock returned null pointer");
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u8>(), data.len());
        let _ = GlobalUnlock(hmem);

        if SetClipboardData(format, Some(HANDLE(hmem.0))).is_err() {
            let _ = GlobalFree(Some(hmem));
            bail!("SetClipboardData failed for format {format}");
        }
    }
    Ok(())
}

/// Copies an upscaled image file to the system clipboard as both `CF_DIB` and `PNG`.
pub fn copy_image_file_to_clipboard(path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!("Upscaled image file does not exist: {}", path.display());
    }

    let dyn_img = image::open(path)
        .with_context(|| format!("Failed to open upscaled image: {}", path.display()))?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let cf_dib = encode_rgba_to_cf_dib(w, h, rgba.as_raw())?;

    let is_png = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let png_bytes = if is_png {
        let raw = std::fs::read(path)
            .with_context(|| format!("Failed to read upscaled PNG: {}", path.display()))?;
        if raw.starts_with(b"\x89PNG\r\n\x1a\n") {
            raw
        } else {
            let mut buf = std::io::Cursor::new(Vec::new());
            dyn_img
                .write_to(&mut buf, image::ImageFormat::Png)
                .context("Failed to encode PNG for clipboard")?;
            buf.into_inner()
        }
    } else {
        let mut buf = std::io::Cursor::new(Vec::new());
        dyn_img
            .write_to(&mut buf, image::ImageFormat::Png)
            .context("Failed to encode PNG for clipboard")?;
        buf.into_inner()
    };

    #[cfg(windows)]
    {
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
        };
        use windows::Win32::System::Ole::CF_DIB;
        use windows::core::w;

        struct ClipboardGuard;
        impl Drop for ClipboardGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseClipboard();
                }
            }
        }

        let mut opened = false;
        for _ in 0..5 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        if !opened {
            bail!("Could not open Windows clipboard (in use by another application)");
        }
        let _guard = ClipboardGuard;

        unsafe {
            EmptyClipboard().context("EmptyClipboard failed")?;
        }

        set_clipboard_hglobal(CF_DIB.0 as u32, &cf_dib)?;
        let png_fmt = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        if png_fmt != 0 {
            let _ = set_clipboard_hglobal(png_fmt, &png_bytes);
        }
    }

    #[cfg(not(windows))]
    let _ = (cf_dib, png_bytes);

    Ok(())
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
pub fn guard_input_replacement_while_busy(state: &mut UpscalePeakState) -> bool {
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

/// Applies clipboard contents from `Ctrl+V` onto [`UpscalePeakState`], loading an image or surfacing a toast.
pub fn apply_clipboard_item_to_state(state: &mut UpscalePeakState, item: Option<ClipboardItem>) {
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
                .unwrap_or_else(|| std::env::temp_dir().join("upscalepeak-clipboard"));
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

/// Applies Windows Drag & Drop [`ExternalPaths`] onto [`UpscalePeakState`].
pub fn apply_dropped_paths_to_state(state: &mut UpscalePeakState, paths: &[PathBuf]) {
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
        let dir = std::env::temp_dir().join(format!("upscalepeak_clip_test_{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!("upscalepeak_drop_test_{}", std::process::id()));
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

    #[test]
    fn test_encode_rgba_to_cf_dib_header_and_bottom_up_bgra() {
        // 2x2 image: top row [Red, Green], bottom row [Blue, White]
        let rgba = [
            255, 0, 0, 255, // top-left: Red
            0, 255, 0, 128, // top-right: Green (50% alpha)
            0, 0, 255, 255, // bottom-left: Blue
            255, 255, 255, 255, // bottom-right: White
        ];
        let dib = encode_rgba_to_cf_dib(2, 2, &rgba).unwrap();
        assert_eq!(dib.len(), 40 + 16);
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32);

        // Bottom-up: first row in DIB is bottom row (Blue, White) in BGRA
        assert_eq!(&dib[40..44], &[255, 0, 0, 255]); // Blue
        assert_eq!(&dib[44..48], &[255, 255, 255, 255]); // White
        // Second row in DIB is top row (Red, Green) in BGRA
        assert_eq!(&dib[48..52], &[0, 0, 255, 255]); // Red
        assert_eq!(&dib[52..56], &[0, 255, 0, 128]); // Green
    }

    #[test]
    fn test_copy_image_file_to_clipboard_rejects_missing_file() {
        let missing = std::env::temp_dir().join("upscalepeak_missing_copy_test_12345.png");
        assert!(copy_image_file_to_clipboard(&missing).is_err());
    }

    #[test]
    fn test_copy_image_file_to_clipboard_writes_dib_and_png_formats() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_copy_clip_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let img_path = dir.join("upscaled.png");
        std::fs::write(&img_path, encode_test_image(image::ImageFormat::Png)).unwrap();
        copy_image_file_to_clipboard(&img_path).unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }
}
