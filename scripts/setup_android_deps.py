#!/usr/bin/env python3
"""Download and extract Tencent ncnn Android Vulkan prebuilt SDK for arm64-v8a."""

from __future__ import annotations

import hashlib
from pathlib import Path
import shutil
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
NCNN_VERSION = "20261020"
NCNN_URL = (
    f"https://github.com/Tencent/ncnn/releases/download/{NCNN_VERSION}/"
    f"ncnn-{NCNN_VERSION}-android-vulkan.zip"
)
THIRD_PARTY_DIR = ROOT / "android" / "third_party"
TARGET_DIR = THIRD_PARTY_DIR / "ncnn"
ZIP_PATH = THIRD_PARTY_DIR / f"ncnn-{NCNN_VERSION}-android-vulkan.zip"


def setup_ncnn() -> Path:
    arm64_lib = TARGET_DIR / "arm64-v8a" / "lib" / "libncnn.a"
    if arm64_lib.is_file():
        print(f"[setup_android_deps] NCNN already ready at {TARGET_DIR}")
        return TARGET_DIR

    THIRD_PARTY_DIR.mkdir(parents=True, exist_ok=True)
    if not ZIP_PATH.is_file():
        print(f"[setup_android_deps] Downloading {NCNN_URL} ...")
        urllib.request.urlretrieve(NCNN_URL, ZIP_PATH)

    digest = hashlib.sha256(ZIP_PATH.read_bytes()).hexdigest()
    print(f"[setup_android_deps] Downloaded zip SHA-256: {digest}")

    extract_tmp = THIRD_PARTY_DIR / "_extract_tmp"
    if extract_tmp.exists():
        shutil.rmtree(extract_tmp)
    with zipfile.ZipFile(ZIP_PATH, "r") as zf:
        zf.extractall(extract_tmp)

    inner = extract_tmp / f"ncnn-{NCNN_VERSION}-android-vulkan"
    if not inner.is_dir():
        candidates = [p for p in extract_tmp.iterdir() if p.is_dir()]
        if not candidates:
            raise RuntimeError(f"Unexpected NCNN archive structure in {extract_tmp}")
        inner = candidates[0]

    if TARGET_DIR.exists():
        shutil.rmtree(TARGET_DIR)
    shutil.move(str(inner), str(TARGET_DIR))
    shutil.rmtree(extract_tmp, ignore_errors=True)
    ZIP_PATH.unlink(missing_ok=True)

    if not arm64_lib.is_file():
        raise FileNotFoundError(f"Missing expected static library: {arm64_lib}")
    print(f"[setup_android_deps] Extracted NCNN Android Vulkan SDK to {TARGET_DIR}")
    return TARGET_DIR


if __name__ == "__main__":
    setup_ncnn()
