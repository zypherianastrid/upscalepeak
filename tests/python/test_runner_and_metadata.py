import json
import struct
import subprocess
from pathlib import Path
import pytest

ROOT = Path(__file__).resolve().parents[2]
CLI = ROOT / "target" / "debug" / "upscalepeak-core-cli.exe"
SAMPLE_JPEG = ROOT / "to_upscale.jpeg"


def parse_png_dimensions_and_chunks(data: bytes) -> tuple[int, int, list[tuple[bytes, bytes]]]:
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "Invalid PNG signature"
    pos = 8
    chunks: list[tuple[bytes, bytes]] = []
    width = height = 0
    while pos + 8 <= len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        ctype = data[pos + 4 : pos + 8]
        payload = data[pos + 8 : pos + 8 + length]
        chunks.append((ctype, payload))
        if ctype == b"IHDR":
            width, height = struct.unpack(">II", payload[:8])
        pos += 12 + length
        if ctype == b"IEND":
            break
    assert width > 0 and height > 0, "Missing PNG IHDR"
    return width, height, chunks


def parse_jpeg_dimensions_and_segments(data: bytes) -> tuple[int, int, list[tuple[int, bytes]]]:
    assert data[:2] == b"\xff\xd8", "Invalid JPEG SOI"
    pos = 2
    segments: list[tuple[int, bytes]] = []
    width = height = 0
    while pos + 2 <= len(data):
        if data[pos] != 0xFF:
            break
        while pos < len(data) and data[pos] == 0xFF:
            pos += 1
        if pos >= len(data):
            break
        marker = data[pos]
        pos += 1
        if marker == 0xD9:  # EOI
            break
        if marker == 0xDA:  # SOS
            break
        if 0xD0 <= marker <= 0xD7 or marker == 0x01:
            continue
        seg_len = struct.unpack(">H", data[pos : pos + 2])[0]
        payload = data[pos + 2 : pos + seg_len]
        segments.append((marker, payload))
        if marker in (0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF):
            height, width = struct.unpack(">HH", payload[1:5])
        pos += seg_len
    assert width > 0 and height > 0, "Missing JPEG SOF dimensions"
    return width, height, segments


def inject_synthetic_exif_into_jpeg(src_jpeg: Path, dst_jpeg: Path, marker_text: bytes = b"UpscalePeakTest") -> None:
    raw = src_jpeg.read_bytes()
    assert raw[:2] == b"\xff\xd8"
    # Minimal valid TIFF little-endian IFD0 with 1 ASCII tag (Make = 0x010F)
    value_bytes = marker_text + b"\x00"
    if len(value_bytes) % 2 == 1:
        value_bytes += b"\x00"
    tiff_header = b"II" + struct.pack("<HI", 42, 8)
    ifd_count = struct.pack("<H", 1)
    value_offset = 8 + 2 + 12 + 4
    ifd_entry = struct.pack("<HHII", 0x010F, 2, len(marker_text) + 1, value_offset)
    next_ifd = struct.pack("<I", 0)
    exif_payload = b"Exif\x00\x00" + tiff_header + ifd_count + ifd_entry + next_ifd + value_bytes
    app1_segment = b"\xff\xe1" + struct.pack(">H", len(exif_payload) + 2) + exif_payload
    dst_jpeg.write_bytes(raw[:2] + app1_segment + raw[2:])


def parse_event_lines(stdout: str) -> list[dict]:
    return [json.loads(line) for line in stdout.splitlines() if line.strip()]


def test_run_single_upscale_dimensions_and_skip_when_exists(tmp_path):
    orig_w, orig_h, _ = parse_jpeg_dimensions_and_segments(SAMPLE_JPEG.read_bytes())
    assert (orig_w, orig_h) == (256, 256)

    out_dir = tmp_path / "out_png"
    res = subprocess.run(
        [
            str(CLI), "--run-single",
            "--input", str(SAMPLE_JPEG),
            "--output-dir", str(out_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "png",
        ],
        capture_output=True, text=True, check=True,
    )
    events = parse_event_lines(res.stdout)
    event_types = [e["type"] for e in events]
    assert event_types[0] == "started"
    assert "progress" in event_types
    assert event_types[-1] == "done"

    out_file = Path(events[-1]["data"])
    assert out_file.is_file()
    up_w, up_h, _ = parse_png_dimensions_and_chunks(out_file.read_bytes())
    assert up_w == orig_w * 4
    assert up_h == orig_h * 4

    # Without --overwrite, existing output file must be skipped without overwriting
    out_file.write_bytes(b"SENTINEL_UNTOUCHED")
    res_skip = subprocess.run(
        [
            str(CLI), "--run-single",
            "--input", str(SAMPLE_JPEG),
            "--output-dir", str(out_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "png",
        ],
        capture_output=True, text=True, check=True,
    )
    skip_events = parse_event_lines(res_skip.stdout)
    assert any(e["type"] == "warning" for e in skip_events)
    assert skip_events[-1]["type"] == "done"
    assert out_file.read_bytes() == b"SENTINEL_UNTOUCHED"

    # With --overwrite, file is regenerated cleanly
    res_over = subprocess.run(
        [
            str(CLI), "--run-single",
            "--input", str(SAMPLE_JPEG),
            "--output-dir", str(out_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "png",
            "--overwrite",
        ],
        capture_output=True, text=True, check=True,
    )
    over_events = parse_event_lines(res_over.stdout)
    assert over_events[-1]["type"] == "done"
    up_w2, up_h2, _ = parse_png_dimensions_and_chunks(out_file.read_bytes())
    assert (up_w2, up_h2) == (orig_w * 4, orig_h * 4)


def test_run_single_copy_metadata_preserves_exif_to_jpg_and_png(tmp_path):
    exif_src = tmp_path / "with_exif.jpeg"
    inject_synthetic_exif_into_jpeg(SAMPLE_JPEG, exif_src, b"UpscalePeakCamera")

    # 1) Without --copy-metadata -> upscalepeak-bin strips EXIF
    no_meta_dir = tmp_path / "no_meta"
    subprocess.run(
        [
            str(CLI), "--run-single",
            "--input", str(exif_src),
            "--output-dir", str(no_meta_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "jpg",
        ],
        capture_output=True, text=True, check=True,
    )
    no_meta_out = no_meta_dir / "with_exif_upscalepeak_4x_realesr-general-v3-4x.jpg"
    _, _, no_meta_segs = parse_jpeg_dimensions_and_segments(no_meta_out.read_bytes())
    assert not any(m == 0xE1 and p.startswith(b"Exif\x00\x00") for m, p in no_meta_segs)

    # 2) With --copy-metadata -> JPG receives APP1 Exif
    jpg_dir = tmp_path / "with_meta_jpg"
    res_jpg = subprocess.run(
        [
            str(CLI), "--run-single",
            "--input", str(exif_src),
            "--output-dir", str(jpg_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "jpg",
            "--copy-metadata",
        ],
        capture_output=True, text=True, check=True,
    )
    jpg_events = parse_event_lines(res_jpg.stdout)
    assert not any(e["type"] == "metadata_warning" for e in jpg_events)
    jpg_out = Path(jpg_events[-1]["data"])
    jw, jh, jpg_segs = parse_jpeg_dimensions_and_segments(jpg_out.read_bytes())
    assert (jw, jh) == (1024, 1024)
    exif_segs = [p for m, p in jpg_segs if m == 0xE1 and p.startswith(b"Exif\x00\x00")]
    assert len(exif_segs) == 1
    assert b"UpscalePeakCamera" in exif_segs[0]

    # 3) With --copy-metadata -> PNG receives eXIf chunk
    png_dir = tmp_path / "with_meta_png"
    res_png = subprocess.run(
        [
            str(CLI), "--run-single",
            "--input", str(exif_src),
            "--output-dir", str(png_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "png",
            "--copy-metadata",
        ],
        capture_output=True, text=True, check=True,
    )
    png_events = parse_event_lines(res_png.stdout)
    assert not any(e["type"] == "metadata_warning" for e in png_events)
    png_out = Path(png_events[-1]["data"])
    pw, ph, png_chunks = parse_png_dimensions_and_chunks(png_out.read_bytes())
    assert (pw, ph) == (1024, 1024)
    exif_chunks = [payload for ctype, payload in png_chunks if ctype == b"eXIf"]
    assert len(exif_chunks) == 1
    assert b"UpscalePeakCamera" in exif_chunks[0]


def test_run_batch_copies_metadata_and_skips_sidecar_files(tmp_path):
    batch_in = tmp_path / "batch_in"
    batch_in.mkdir()
    src_img = batch_in / "photo.jpeg"
    inject_synthetic_exif_into_jpeg(SAMPLE_JPEG, src_img, b"BatchSidecarCam")

    # Sidecars whose stem matches `photo` must be ignored when pairing metadata
    (batch_in / "photo.xmp").write_text("<x:xmpmeta/>", encoding="utf-8")
    (batch_in / "photo.txt").write_text("notes", encoding="utf-8")
    (batch_in / "photo.json").write_text("{}", encoding="utf-8")
    (batch_in / "photo.aae").write_text("aae", encoding="utf-8")

    batch_out_parent = tmp_path / "batch_out"
    res = subprocess.run(
        [
            str(CLI), "--run-batch",
            "--input", str(batch_in),
            "--output-dir", str(batch_out_parent),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--format", "png",
            "--copy-metadata",
        ],
        capture_output=True, text=True, check=True,
    )
    events = parse_event_lines(res.stdout)
    event_types = [e["type"] for e in events]
    assert event_types[0] == "started"
    assert "batch_file_done" in event_types
    assert not any(e["type"] == "metadata_warning" for e in events), events
    assert event_types[-1] == "done"

    out_dir = Path(events[-1]["data"])
    assert out_dir.is_dir()
    out_pngs = list(out_dir.glob("*.png"))
    assert len(out_pngs) == 1
    pw, ph, png_chunks = parse_png_dimensions_and_chunks(out_pngs[0].read_bytes())
    assert (pw, ph) == (1024, 1024)
    exif_chunks = [payload for ctype, payload in png_chunks if ctype == b"eXIf"]
    assert len(exif_chunks) == 1
    assert b"BatchSidecarCam" in exif_chunks[0]


def test_run_double_upscales_two_passes_and_preserves_metadata(tmp_path):
    exif_src = tmp_path / "double_src.jpeg"
    inject_synthetic_exif_into_jpeg(SAMPLE_JPEG, exif_src, b"DoublePassCam")

    out_dir = tmp_path / "double_out"
    res = subprocess.run(
        [
            str(CLI), "--run-double",
            "--input", str(exif_src),
            "--output-dir", str(out_dir),
            "--model", "realesr-general-v3-4x",
            "--scale", "2",
            "--format", "jpg",
            "--copy-metadata",
        ],
        capture_output=True, text=True, check=True,
    )
    events = parse_event_lines(res.stdout)
    event_types = [e["type"] for e in events]
    assert event_types[0] == "started"
    phases = [e["data"] for e in events if e["type"] == "phase"]
    assert "pass1" in phases and "pass2" in phases
    assert not any(e["type"] == "metadata_warning" for e in events), events
    assert event_types[-1] == "done"

    out_file = Path(events[-1]["data"])
    assert out_file.is_file()
    jw, jh, jpg_segs = parse_jpeg_dimensions_and_segments(out_file.read_bytes())
    assert (jw, jh) == (1024, 1024)
    exif_segs = [p for m, p in jpg_segs if m == 0xE1 and p.startswith(b"Exif\x00\x00")]
    assert len(exif_segs) == 1
    assert b"DoublePassCam" in exif_segs[0]
