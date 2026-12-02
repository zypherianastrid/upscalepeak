import json
import struct
import subprocess
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CLI_DEBUG = ROOT / "target" / "debug" / "upscalepeak-core-cli.exe"
CLI_RELEASE = ROOT / "target" / "release" / "upscalepeak-core-cli.exe"


def resolve_cli() -> Path:
    if CLI_DEBUG.is_file():
        return CLI_DEBUG
    if CLI_RELEASE.is_file():
        return CLI_RELEASE
    raise FileNotFoundError(f"Missing upscalepeak-core-cli.exe at {CLI_DEBUG} or {CLI_RELEASE}")


def _pb_varint(v: int) -> bytes:
    out = bytearray()
    while True:
        b = v & 0x7F
        v >>= 7
        if v == 0:
            out.append(b)
            break
        out.append(b | 0x80)
    return bytes(out)


def _pb_bytes(field: int, data: bytes) -> bytes:
    return _pb_varint((field << 3) | 2) + _pb_varint(len(data)) + data


def _pb_varint_field(field: int, v: int) -> bytes:
    return _pb_varint(field << 3) + _pb_varint(v)


def build_minimal_2x_onnx_bytes() -> bytes:
    """Builds a valid opset-13 ONNX ModelProto with a 2x spatial Resize node."""
    attr_mode = _pb_bytes(1, b"mode") + _pb_bytes(4, b"nearest") + _pb_varint_field(20, 3)
    node = (
        _pb_bytes(1, b"input")
        + _pb_bytes(1, b"")
        + _pb_bytes(1, b"scales")
        + _pb_bytes(2, b"output")
        + _pb_bytes(4, b"Resize")
        + _pb_bytes(5, attr_mode)
    )

    scales = (
        _pb_varint_field(1, 4)
        + _pb_varint_field(2, 1)
        + _pb_bytes(9, struct.pack("<4f", 1.0, 1.0, 2.0, 2.0))
        + _pb_bytes(8, b"scales")
    )

    def make_vi(name: bytes) -> bytes:
        dims = b""
        for idx, val in [(0, 1), (1, 3), (2, None), (3, None)]:
            d = _pb_varint_field(1, val) if val is not None else _pb_bytes(2, b"H" if idx == 2 else b"W")
            dims += _pb_bytes(1, d)
        tensor_type = _pb_varint_field(1, 1) + _pb_bytes(2, dims)
        type_proto = _pb_bytes(1, tensor_type)
        return _pb_bytes(1, name) + _pb_bytes(2, type_proto)

    graph = (
        _pb_bytes(1, node)
        + _pb_bytes(2, b"upscalepeak_py_test_2x")
        + _pb_bytes(5, scales)
        + _pb_bytes(11, make_vi(b"input"))
        + _pb_bytes(12, make_vi(b"output"))
    )
    opset = _pb_varint_field(2, 13)
    return _pb_varint_field(1, 7) + _pb_bytes(7, graph) + _pb_bytes(8, opset)


def write_test_png(path: Path, width: int, height: int) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    raw_rows = b"".join(b"\x00" + (b"\x40\x80\xc0" * width) for _ in range(height))
    idat = zlib.compress(raw_rows)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b""))


def parse_png_dimensions(data: bytes) -> tuple[int, int]:
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    length = struct.unpack(">I", data[8:12])[0]
    assert data[12:16] == b"IHDR" and length == 13
    return struct.unpack(">II", data[16:24])


def test_onnx_scan_single_double_and_batch(tmp_path: Path):
    cli = resolve_cli()
    models_dir = tmp_path / "models"
    models_dir.mkdir()
    (models_dir / "tiny-2x.onnx").write_bytes(build_minimal_2x_onnx_bytes())

    scan_res = subprocess.run(
        [str(cli), "--scan-models", str(models_dir)],
        capture_output=True,
        text=True,
        check=True,
    )
    scan_json = json.loads(scan_res.stdout)
    assert "tiny-2x" in scan_json["models"]

    in_img = tmp_path / "sample.png"
    write_test_png(in_img, 16, 12)
    out_single = tmp_path / "out_single"
    res_single = subprocess.run(
        [
            str(cli),
            "--run-single",
            "--input",
            str(in_img),
            "--output-dir",
            str(out_single),
            "--model",
            "tiny-2x",
            "--models-dir",
            str(models_dir),
            "--scale",
            "2",
            "--format",
            "png",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    events_single = [json.loads(l) for l in res_single.stdout.splitlines() if l.strip()]
    assert events_single[-1]["type"] == "done"
    single_out_file = Path(events_single[-1]["data"])
    assert single_out_file.is_file()
    assert parse_png_dimensions(single_out_file.read_bytes()) == (32, 24)

    out_double = tmp_path / "out_double"
    res_double = subprocess.run(
        [
            str(cli),
            "--run-double",
            "--input",
            str(in_img),
            "--output-dir",
            str(out_double),
            "--model",
            "tiny-2x",
            "--models-dir",
            str(models_dir),
            "--scale",
            "2",
            "--format",
            "png",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    events_double = [json.loads(l) for l in res_double.stdout.splitlines() if l.strip()]
    assert events_double[-1]["type"] == "done"
    double_out_file = Path(events_double[-1]["data"])
    assert double_out_file.is_file()
    assert parse_png_dimensions(double_out_file.read_bytes()) == (64, 48)

    batch_in = tmp_path / "batch_in"
    batch_in.mkdir()
    write_test_png(batch_in / "a.png", 10, 8)
    write_test_png(batch_in / "b.png", 14, 10)
    out_batch = tmp_path / "out_batch"
    res_batch = subprocess.run(
        [
            str(cli),
            "--run-batch",
            "--input",
            str(batch_in),
            "--output-dir",
            str(out_batch),
            "--model",
            "tiny-2x",
            "--models-dir",
            str(models_dir),
            "--scale",
            "2",
            "--format",
            "png",
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    events_batch = [json.loads(l) for l in res_batch.stdout.splitlines() if l.strip()]
    assert events_batch[-1]["type"] == "done"
    batch_out_dir = Path(events_batch[-1]["data"])
    assert parse_png_dimensions((batch_out_dir / "a.png").read_bytes()) == (20, 16)
    assert parse_png_dimensions((batch_out_dir / "b.png").read_bytes()) == (28, 20)
