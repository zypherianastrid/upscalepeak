//! Container-level EXIF, ICC profile, and XMP metadata copying via `img-parts`.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use img_parts::jpeg::{Jpeg, JpegSegment, markers};
use img_parts::png::{Png, PngChunk};
use img_parts::riff::{RiffChunk, RiffContent};
use img_parts::webp::WebP;
use img_parts::{Bytes, DynImage, ImageEXIF, ImageICC};

const JPEG_XMP_PREFIX: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const PNG_ITXT_CHUNK: [u8; 4] = *b"iTXt";
const PNG_XMP_PREFIX: &[u8] = b"XML:com.adobe.xmp\0\0\0\0\0";
const WEBP_XMP_CHUNK: [u8; 4] = *b"XMP ";
const WEBP_EXIF_CHUNK: [u8; 4] = *b"EXIF";
const WEBP_ICCP_CHUNK: [u8; 4] = *b"ICCP";
const WEBP_VP8X_CHUNK: [u8; 4] = *b"VP8X";
const WEBP_VP8X_ICCP_FLAG: u8 = 0b0010_0000;
const WEBP_VP8X_EXIF_FLAG: u8 = 0b0000_1000;
const WEBP_VP8X_XMP_FLAG: u8 = 0b0000_0100;

#[derive(Debug, Default)]
struct ImageMetadata {
    exif: Option<Bytes>,
    icc: Option<Bytes>,
    xmp: Option<Bytes>,
}

impl ImageMetadata {
    fn is_empty(&self) -> bool {
        self.exif.is_none() && self.icc.is_none() && self.xmp.is_none()
    }
}

fn extract_xmp(img: &DynImage) -> Option<Bytes> {
    match img {
        DynImage::Jpeg(jpeg) => jpeg.segments_by_marker(markers::APP1).find_map(|seg| {
            let contents = seg.contents();
            contents
                .strip_prefix(JPEG_XMP_PREFIX)
                .map(|rest| contents.slice(JPEG_XMP_PREFIX.len()..JPEG_XMP_PREFIX.len() + rest.len()))
        }),
        DynImage::Png(png) => png.chunks_by_type(PNG_ITXT_CHUNK).find_map(|chunk| {
            let data = chunk.contents();
            // iTXt layout: keyword\0 + compression_flag(1) + compression_method(1) + lang\0 + translated\0 + text
            let nul_pos = data.iter().position(|&b| b == 0)?;
            if &data[..nul_pos] != b"XML:com.adobe.xmp" {
                return None;
            }
            let after_kw = data.get(nul_pos + 1..)?;
            if after_kw.len() < 2 || after_kw[0] != 0 {
                // Only uncompressed UTF-8 iTXt XMP packets are extracted here.
                return None;
            }
            let mut rest = &after_kw[2..];
            let lang_nul = rest.iter().position(|&b| b == 0)?;
            rest = &rest[lang_nul + 1..];
            let trans_nul = rest.iter().position(|&b| b == 0)?;
            let text_start = data.len() - (rest.len() - trans_nul - 1);
            Some(data.slice(text_start..))
        }),
        DynImage::WebP(webp) => Some(webp.chunk_by_id(WEBP_XMP_CHUNK)?.content().data()?.clone()),
    }
}

fn set_jpeg_xmp(jpeg: &mut Jpeg, xmp: Option<Bytes>) {
    jpeg.segments_mut().retain(|seg| {
        !(seg.marker() == markers::APP1 && seg.contents().starts_with(JPEG_XMP_PREFIX))
    });
    if let Some(xmp) = xmp {
        let mut payload = Vec::with_capacity(JPEG_XMP_PREFIX.len() + xmp.len());
        payload.extend_from_slice(JPEG_XMP_PREFIX);
        payload.extend_from_slice(&xmp);
        let seg = JpegSegment::new_with_contents(markers::APP1, Bytes::from(payload));
        let insert_idx = jpeg.segments().len().min(3);
        jpeg.segments_mut().insert(insert_idx, seg);
    }
}

fn set_png_xmp(png: &mut Png, xmp: Option<Bytes>) {
    png.chunks_mut().retain(|chunk| {
        !(chunk.kind() == PNG_ITXT_CHUNK && chunk.contents().starts_with(b"XML:com.adobe.xmp\0"))
    });
    if let Some(xmp) = xmp {
        let mut payload = Vec::with_capacity(PNG_XMP_PREFIX.len() + xmp.len());
        payload.extend_from_slice(PNG_XMP_PREFIX);
        payload.extend_from_slice(&xmp);
        let chunk = PngChunk::new(PNG_ITXT_CHUNK, Bytes::from(payload));
        let insert_idx = png.chunks().len().saturating_sub(1);
        png.chunks_mut().insert(insert_idx, chunk);
    }
}

fn sync_webp_vp8x_flags(webp: &mut WebP) {
    let mut needed_flags = 0u8;
    if webp.has_chunk(WEBP_ICCP_CHUNK) {
        needed_flags |= WEBP_VP8X_ICCP_FLAG;
    }
    if webp.has_chunk(WEBP_EXIF_CHUNK) {
        needed_flags |= WEBP_VP8X_EXIF_FLAG;
    }
    if webp.has_chunk(WEBP_XMP_CHUNK) {
        needed_flags |= WEBP_VP8X_XMP_FLAG;
    }
    if needed_flags == 0 {
        return;
    }

    if !webp.has_chunk(WEBP_VP8X_CHUNK) {
        if let Some((w, h)) = webp.dimensions() {
            let mut vp8x_data = [0u8; 10];
            let w_minus_1 = w.saturating_sub(1).to_le_bytes();
            let h_minus_1 = h.saturating_sub(1).to_le_bytes();
            vp8x_data[4..7].copy_from_slice(&w_minus_1[..3]);
            vp8x_data[7..10].copy_from_slice(&h_minus_1[..3]);
            let vp8x = RiffChunk::new(
                WEBP_VP8X_CHUNK,
                RiffContent::Data(Bytes::copy_from_slice(&vp8x_data)),
            );
            webp.chunks_mut().insert(0, vp8x);
        }
    }

    if let Some(vp8x) = webp
        .chunks_mut()
        .iter_mut()
        .find(|c| c.id() == WEBP_VP8X_CHUNK)
    {
        if let Some(data) = vp8x.content().data() {
            if data.len() >= 10 {
                let mut updated = data.to_vec();
                updated[0] |= needed_flags;
                *vp8x = RiffChunk::new(WEBP_VP8X_CHUNK, RiffContent::Data(Bytes::from(updated)));
            }
        }
    }
}

fn set_webp_xmp(webp: &mut WebP, xmp: Option<Bytes>) {
    webp.remove_chunks_by_id(WEBP_XMP_CHUNK);
    if let Some(xmp) = xmp {
        webp.chunks_mut()
            .push(RiffChunk::new(WEBP_XMP_CHUNK, RiffContent::Data(xmp)));
    }
    sync_webp_vp8x_flags(webp);
}

fn apply_jpeg_exif_safe(jpeg: &mut Jpeg, exif: Option<Bytes>) {
    if jpeg.segments().len() >= 3 {
        jpeg.set_exif(exif);
    } else {
        jpeg.segments_mut().retain(|s| {
            !(s.marker() == markers::APP1 && s.contents().starts_with(b"Exif\0\0"))
        });
        if let Some(exif) = exif {
            let mut payload = Vec::with_capacity(6 + exif.len());
            payload.extend_from_slice(b"Exif\0\0");
            payload.extend_from_slice(&exif);
            let idx = jpeg.segments().len().saturating_sub(1);
            jpeg.segments_mut().insert(
                idx,
                JpegSegment::new_with_contents(markers::APP1, Bytes::from(payload)),
            );
        }
    }
}

fn apply_jpeg_icc_safe(jpeg: &mut Jpeg, icc: Option<Bytes>) {
    if jpeg.segments().len() >= 3 {
        jpeg.set_icc_profile(icc);
    } else {
        jpeg.segments_mut().retain(|s| {
            !(s.marker() == markers::APP2 && s.contents().starts_with(b"ICC_PROFILE\0"))
        });
        if let Some(icc) = icc {
            let mut payload = Vec::with_capacity(14 + icc.len());
            payload.extend_from_slice(b"ICC_PROFILE\0\x01\x01");
            payload.extend_from_slice(&icc);
            let idx = jpeg.segments().len().saturating_sub(1);
            jpeg.segments_mut().insert(
                idx,
                JpegSegment::new_with_contents(markers::APP2, Bytes::from(payload)),
            );
        }
    }
}

/// Copies EXIF, ICC profile, and XMP metadata from `src` into `dst` (PNG, JPEG, or WebP).
///
/// If `src` carries no supported metadata, `dst` is left untouched.
pub fn copy_image_metadata(src: &Path, dst: &Path) -> Result<()> {
    let src_bytes = fs::read(src)
        .with_context(|| format!("Failed to read source image for metadata: {}", src.display()))?;
    let src_img = DynImage::from_bytes(Bytes::from(src_bytes))
        .with_context(|| format!("Failed to parse source image container: {}", src.display()))?
        .with_context(|| format!("Unsupported source image format for metadata: {}", src.display()))?;

    let meta = ImageMetadata {
        exif: src_img.exif(),
        icc: src_img.icc_profile(),
        xmp: extract_xmp(&src_img),
    };
    if meta.is_empty() {
        return Ok(());
    }

    let dst_bytes = fs::read(dst)
        .with_context(|| format!("Failed to read destination image for metadata: {}", dst.display()))?;
    let mut dst_img = DynImage::from_bytes(Bytes::from(dst_bytes))
        .with_context(|| format!("Failed to parse destination image container: {}", dst.display()))?
        .with_context(|| {
            format!(
                "Unsupported destination image format for metadata: {}",
                dst.display()
            )
        })?;

    match &mut dst_img {
        DynImage::Jpeg(jpeg) => {
            if let Some(exif) = meta.exif {
                apply_jpeg_exif_safe(jpeg, Some(exif));
            }
            if let Some(icc) = meta.icc {
                apply_jpeg_icc_safe(jpeg, Some(icc));
            }
            if let Some(xmp) = meta.xmp {
                set_jpeg_xmp(jpeg, Some(xmp));
            }
        }
        DynImage::Png(png) => {
            if let Some(exif) = meta.exif {
                png.set_exif(Some(exif));
            }
            if let Some(icc) = meta.icc {
                png.set_icc_profile(Some(icc));
            }
            if let Some(xmp) = meta.xmp {
                set_png_xmp(png, Some(xmp));
            }
        }
        DynImage::WebP(webp) => {
            if let Some(exif) = meta.exif {
                webp.set_exif(Some(exif));
            }
            if let Some(icc) = meta.icc {
                webp.set_icc_profile(Some(icc));
            }
            if let Some(xmp) = meta.xmp {
                set_webp_xmp(webp, Some(xmp));
            }
            sync_webp_vp8x_flags(webp);
        }
    }

    let mut out_buf = Vec::with_capacity(dst_img.len());
    dst_img
        .encoder()
        .write_to(&mut out_buf)
        .context("Failed to encode destination image with copied metadata")?;

    if out_buf.is_empty() {
        bail!("Metadata encoder produced empty output for {}", dst.display());
    }

    fs::write(dst, &out_buf)
        .with_context(|| format!("Failed to write destination image metadata: {}", dst.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};
    use std::io::Cursor;

    fn encode_tiny_image(fmt: ImageFormat) -> Vec<u8> {
        let img = RgbImage::from_pixel(4, 4, image::Rgb([12, 34, 56]));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, fmt).unwrap();
        buf.into_inner()
    }

    fn minimal_exif_bytes() -> Bytes {
        // Minimal valid TIFF LE header + 1 IFD0 ASCII tag (Make = "UpscalePeak\0")
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x010Fu16.to_le_bytes()); // Make
        tiff.extend_from_slice(&2u16.to_le_bytes()); // ASCII
        tiff.extend_from_slice(&8u32.to_le_bytes()); // len
        tiff.extend_from_slice(&26u32.to_le_bytes()); // offset
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        tiff.extend_from_slice(b"UpscalePeak\0");
        Bytes::from(tiff)
    }

    fn minimal_icc_bytes() -> Bytes {
        Bytes::from_static(b"TEST_ICC_PROFILE_BYTES_123456")
    }

    fn minimal_xmp_bytes() -> Bytes {
        Bytes::from_static(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">UpscalePeakXMP</x:xmpmeta>")
    }

    #[test]
    fn test_copy_metadata_jpeg_to_png_and_png_to_jpeg_roundtrip() {
        let dir = std::env::temp_dir().join(format!("upscalepeak_meta_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src_jpg = dir.join("src.jpg");
        let dst_png = dir.join("dst.png");
        let dst_jpg2 = dir.join("dst2.jpg");

        let mut jpg = Jpeg::from_bytes(Bytes::from(encode_tiny_image(ImageFormat::Jpeg))).unwrap();
        jpg.set_exif(Some(minimal_exif_bytes()));
        jpg.set_icc_profile(Some(minimal_icc_bytes()));
        set_jpeg_xmp(&mut jpg, Some(minimal_xmp_bytes()));
        let mut jpg_bytes = Vec::new();
        jpg.encoder().write_to(&mut jpg_bytes).unwrap();
        fs::write(&src_jpg, &jpg_bytes).unwrap();

        fs::write(&dst_png, encode_tiny_image(ImageFormat::Png)).unwrap();
        fs::write(&dst_jpg2, encode_tiny_image(ImageFormat::Jpeg)).unwrap();

        // JPEG -> PNG
        copy_image_metadata(&src_jpg, &dst_png).unwrap();
        let parsed_png = Png::from_bytes(Bytes::from(fs::read(&dst_png).unwrap())).unwrap();
        assert_eq!(parsed_png.exif().as_deref(), Some(minimal_exif_bytes().as_ref()));
        assert_eq!(
            parsed_png.icc_profile().as_deref(),
            Some(minimal_icc_bytes().as_ref())
        );
        assert_eq!(
            extract_xmp(&DynImage::Png(parsed_png)).as_deref(),
            Some(minimal_xmp_bytes().as_ref())
        );

        // PNG -> JPEG
        copy_image_metadata(&dst_png, &dst_jpg2).unwrap();
        let parsed_jpg2 = Jpeg::from_bytes(Bytes::from(fs::read(&dst_jpg2).unwrap())).unwrap();
        assert_eq!(parsed_jpg2.exif().as_deref(), Some(minimal_exif_bytes().as_ref()));
        assert_eq!(
            parsed_jpg2.icc_profile().as_deref(),
            Some(minimal_icc_bytes().as_ref())
        );
        assert_eq!(
            extract_xmp(&DynImage::Jpeg(parsed_jpg2)).as_deref(),
            Some(minimal_xmp_bytes().as_ref())
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_copy_metadata_jpeg_to_webp_and_no_metadata_noop() {
        let dir = std::env::temp_dir().join(format!("upscalepeak_meta_webp_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src_jpg = dir.join("src.jpg");
        let dst_webp = dir.join("dst.webp");
        let plain_jpg = dir.join("plain.jpg");
        let plain_png = dir.join("plain.png");

        let mut jpg = Jpeg::from_bytes(Bytes::from(encode_tiny_image(ImageFormat::Jpeg))).unwrap();
        jpg.set_exif(Some(minimal_exif_bytes()));
        jpg.set_icc_profile(Some(minimal_icc_bytes()));
        set_jpeg_xmp(&mut jpg, Some(minimal_xmp_bytes()));
        let mut jpg_bytes = Vec::new();
        jpg.encoder().write_to(&mut jpg_bytes).unwrap();
        fs::write(&src_jpg, &jpg_bytes).unwrap();
        fs::write(&dst_webp, encode_tiny_image(ImageFormat::WebP)).unwrap();

        copy_image_metadata(&src_jpg, &dst_webp).unwrap();
        let parsed_webp = WebP::from_bytes(Bytes::from(fs::read(&dst_webp).unwrap())).unwrap();
        assert_eq!(parsed_webp.exif().as_deref(), Some(minimal_exif_bytes().as_ref()));
        assert_eq!(
            parsed_webp.icc_profile().as_deref(),
            Some(minimal_icc_bytes().as_ref())
        );
        assert_eq!(
            extract_xmp(&DynImage::WebP(parsed_webp)).as_deref(),
            Some(minimal_xmp_bytes().as_ref())
        );

        // No-metadata source leaves destination bytes untouched
        let png_orig = encode_tiny_image(ImageFormat::Png);
        fs::write(&plain_jpg, encode_tiny_image(ImageFormat::Jpeg)).unwrap();
        fs::write(&plain_png, &png_orig).unwrap();
        copy_image_metadata(&plain_jpg, &plain_png).unwrap();
        assert_eq!(fs::read(&plain_png).unwrap(), png_orig);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_copy_metadata_onto_existing_vp8x_webp_sets_exif_and_icc_flags() {
        let dir = std::env::temp_dir().join(format!(
            "upscalepeak_meta_vp8x_flags_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let src_jpg = dir.join("src_exif_icc.jpg");
        let dst_webp = dir.join("dst_vp8x.webp");

        let mut jpg = Jpeg::from_bytes(Bytes::from(encode_tiny_image(ImageFormat::Jpeg))).unwrap();
        jpg.set_exif(Some(minimal_exif_bytes()));
        jpg.set_icc_profile(Some(minimal_icc_bytes()));
        let mut jpg_bytes = Vec::new();
        jpg.encoder().write_to(&mut jpg_bytes).unwrap();
        fs::write(&src_jpg, &jpg_bytes).unwrap();

        // Build a destination WebP that already has a VP8X chunk (e.g. alpha bit 0x10 set, EXIF/ICC 0).
        let mut webp = WebP::from_bytes(Bytes::from(encode_tiny_image(ImageFormat::WebP))).unwrap();
        let mut vp8x_data = [0u8; 10];
        vp8x_data[0] = 0b0001_0000; // Alpha bit only
        vp8x_data[4..7].copy_from_slice(&3u32.to_le_bytes()[..3]);
        vp8x_data[7..10].copy_from_slice(&3u32.to_le_bytes()[..3]);
        webp.chunks_mut().insert(
            0,
            RiffChunk::new(WEBP_VP8X_CHUNK, RiffContent::Data(Bytes::copy_from_slice(&vp8x_data))),
        );
        let mut webp_bytes = Vec::new();
        webp.encoder().write_to(&mut webp_bytes).unwrap();
        fs::write(&dst_webp, &webp_bytes).unwrap();

        copy_image_metadata(&src_jpg, &dst_webp).unwrap();
        let parsed = WebP::from_bytes(Bytes::from(fs::read(&dst_webp).unwrap())).unwrap();
        assert_eq!(parsed.exif().as_deref(), Some(minimal_exif_bytes().as_ref()));
        assert_eq!(
            parsed.icc_profile().as_deref(),
            Some(minimal_icc_bytes().as_ref())
        );

        let vp8x = parsed.chunk_by_id(WEBP_VP8X_CHUNK).expect("VP8X chunk missing");
        let flags = vp8x.content().data().unwrap()[0];
        assert_ne!(flags & 0x08, 0, "VP8X EXIF flag bit (0x08) must be set, got {flags:#04x}");
        assert_ne!(flags & 0x20, 0, "VP8X ICCP flag bit (0x20) must be set, got {flags:#04x}");
        assert_ne!(flags & 0x10, 0, "Existing VP8X Alpha flag bit (0x10) must be preserved, got {flags:#04x}");

        let _ = fs::remove_dir_all(&dir);
    }
}
