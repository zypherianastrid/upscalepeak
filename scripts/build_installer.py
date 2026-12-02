#!/usr/bin/env python3
"""Build UpscalePeak release binaries, stage runtime assets, and pack Setup-x64.exe."""

from __future__ import annotations

import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERSION = "1.0.0"
STAGING_DIR = ROOT / "target" / "staging"
DIST_DIR = ROOT / "dist"
OUTPUT_SETUP_EXE = DIST_DIR / f"UpscalePeak-{VERSION}-Setup-x64.exe"
PAYLOAD_MAGIC = b"UPSCPK01"


def run_step(cmd: list[str], label: str) -> None:
    print(f"[build_installer] {label}: {' '.join(cmd)}", flush=True)
    t0 = time.monotonic()
    res = subprocess.run(cmd, cwd=ROOT)
    elapsed = time.monotonic() - t0
    if res.returncode != 0:
        raise RuntimeError(f"{label} failed with exit code {res.returncode}")
    print(f"[build_installer] {label} finished in {elapsed:.2f}s", flush=True)


def stage_runtime_files() -> int:
    if STAGING_DIR.exists():
        shutil.rmtree(STAGING_DIR)
    (STAGING_DIR / "bin").mkdir(parents=True, exist_ok=True)
    (STAGING_DIR / "models").mkdir(parents=True, exist_ok=True)
    (STAGING_DIR / "assets" / "icons").mkdir(parents=True, exist_ok=True)

    ui_exe = ROOT / "target" / "release" / "upscalepeak.exe"
    if not ui_exe.is_file():
        raise FileNotFoundError(f"Missing built UI executable: {ui_exe}")
    shutil.copy2(ui_exe, STAGING_DIR / "upscalepeak.exe")

    # Copy ONNX Runtime / DirectML shared libraries if emitted alongside upscalepeak.exe
    release_dir = ROOT / "target" / "release"
    for dll_path in release_dir.glob("*.dll"):
        name_lower = dll_path.name.lower()
        if "onnxruntime" in name_lower or name_lower == "directml.dll":
            shutil.copy2(dll_path, STAGING_DIR / dll_path.name)

    win_bin_dir = ROOT / "resources" / "win" / "bin"
    for filename in ("upscalepeak-bin.exe", "vcomp140.dll", "vcomp140d.dll"):
        src = win_bin_dir / filename
        if not src.is_file():
            raise FileNotFoundError(f"Missing runtime binary: {src}")
        shutil.copy2(src, STAGING_DIR / "bin" / filename)

    models_src = ROOT / "resources" / "models"
    model_files = sorted(p for p in models_src.iterdir() if p.is_file())
    if not model_files:
        raise RuntimeError(f"No model files found in {models_src}")
    for model_file in model_files:
        shutil.copy2(model_file, STAGING_DIR / "models" / model_file.name)

    ico_src = ROOT / "assets" / "icons" / "upscalepeak.ico"
    if not ico_src.is_file():
        raise FileNotFoundError(f"Missing application icon: {ico_src}")
    shutil.copy2(ico_src, STAGING_DIR / "assets" / "icons" / "upscalepeak.ico")

    return sum(1 for p in STAGING_DIR.rglob("*") if p.is_file())


def verify_setup_trailer(setup_exe: Path) -> tuple[int, int]:
    total_size = setup_exe.stat().st_size
    if total_size <= 16:
        raise RuntimeError(f"Setup executable too small: {total_size}")
    with setup_exe.open("rb") as f:
        f.seek(total_size - 16)
        footer = f.read(16)
    payload_len = struct.unpack_from("<Q", footer, 0)[0]
    magic = footer[8:16]
    if magic != PAYLOAD_MAGIC:
        raise RuntimeError(f"Invalid payload trailer magic: {magic!r}")
    return total_size, payload_len


def main() -> int:
    t_start = time.monotonic()

    run_step(
        ["cargo", "build", "--release", "-p", "upscalepeak-ui", "--offline"],
        "Build upscalepeak-ui (release)",
    )
    run_step(
        ["cargo", "build", "--release", "-p", "upscalepeak-installer", "--offline"],
        "Build upscalepeak-installer (release)",
    )

    staged_count = stage_runtime_files()
    print(f"[build_installer] Staged {staged_count} files in {STAGING_DIR}", flush=True)

    DIST_DIR.mkdir(parents=True, exist_ok=True)
    installer_exe = ROOT / "target" / "release" / "upscalepeak-installer.exe"
    if not installer_exe.is_file():
        raise FileNotFoundError(f"Missing built installer executable: {installer_exe}")

    run_step(
        [
            str(installer_exe),
            "--pack-payload",
            str(STAGING_DIR),
            str(OUTPUT_SETUP_EXE),
        ],
        "Pack tar.zst payload into Setup-x64.exe",
    )

    total_size, payload_len = verify_setup_trailer(OUTPUT_SETUP_EXE)
    total_mb = total_size / (1024 * 1024)
    payload_mb = payload_len / (1024 * 1024)
    elapsed = time.monotonic() - t_start
    print(
        f"[build_installer] Built {OUTPUT_SETUP_EXE} ({total_mb:.2f} MiB, "
        f"compressed payload {payload_mb:.2f} MiB) in {elapsed:.2f}s",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"[build_installer] ERROR: {exc}", file=sys.stderr, flush=True)
        raise SystemExit(1)
