<div align="center">

<img src="assets/icons/icon-128.png" alt="UpscalePeak Logo" width="96" height="96" />

# UpscalePeak

**Fast, native AI Image Upscaler for 64-bit Windows 10 & 11 (Rust + GPUI) and Android 8+ arm64-v8a (Kotlin + Jetpack Compose + NCNN Vulkan).**

[![Version](https://img.shields.io/badge/Version-1.1.0-C084FC?style=flat-square)](https://github.com/zypherianastrid/upscalepeak/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64%20%7C%20Android%208%2B%20arm64--v8a-0078D4?style=flat-square)](https://github.com/zypherianastrid/upscalepeak/releases/latest)
[![Built with](https://img.shields.io/badge/Built%20with-Rust%20%2B%20GPUI%20%7C%20Kotlin%20Compose-DEA584?style=flat-square)](https://www.rust-lang.org/)
[![Inference](https://img.shields.io/badge/AI%20Engine-NCNN%20Vulkan%20%2B%20ONNX%20DirectML-A855F7?style=flat-square)](https://github.com/zypherianastrid/upscalepeak)
[![License](https://img.shields.io/badge/License-AGPL--3.0-green?style=flat-square)](LICENSE)

100% Offline · Zero Telemetry · Hardware-Accelerated Vulkan & DirectML · No Electron or WebView

[Download Releases (`v1.1.0`)](https://github.com/zypherianastrid/upscalepeak/releases/latest) · [Screenshots](#-screenshots) · [Windows x64](#-download--installation-windows-x64) · [Android](#-android-edition-arm64-v8a) · [AI Models](#-ai-models) · [Build from Source](#-building-from-source)

</div>

---

## Overview

**UpscalePeak** is a modern, offline-first AI image upscaler engineered without Electron or webview bloat:

- **Windows Desktop (`upscalepeak-ui`)**: Built from the ground up in **Rust** using Zed's GPU-accelerated **GPUI** framework, pairing **NCNN Vulkan** (`upscalepeak-bin.exe`) with **ONNX Runtime** (`DirectML` GPU acceleration and automatic CPU fallback).
- **Android Edition (`com.upscalepeak.app`)**: Native **Kotlin + Jetpack Compose (Material 3)** studio backed by a hardened **C++20 JNI + NCNN Vulkan** inference engine (`libupscalepeak_native.so`), running 100% offline with zero network permissions (`INTERNET` omitted).

---

## Screenshots

### Interactive Before / After Comparison (Slider & 4x Lens)

| Split Slider View | 4x Dual-Pane Lens Loupe |
| :---: | :---: |
| ![UpscalePeak Slider Comparison](docs/screenshots/workspace-comparison-slider.png) | ![UpscalePeak 4x Lens Comparison](docs/screenshots/workspace-comparison-lens.png) |

### Midnight Lavender (Dark) & Crisp Light Themes

| Midnight Lavender (Dark) | Crisp Light |
| :---: | :---: |
| ![UpscalePeak Dark Theme](docs/screenshots/workspace-dark-empty.png) | ![UpscalePeak Light Theme](docs/screenshots/workspace-light.png) |

### AI Model Picker, Settings & Windows x64 Installer

| AI Model Picker | Settings & Diagnostics |
| :---: | :---: |
| ![UpscalePeak Model Picker](docs/screenshots/model-picker-dark.png) | ![UpscalePeak Settings Panel](docs/screenshots/settings-dark.png) |

<div align="center">

#### Native GPUI Windows x64 Setup (`UpscalePeak-1.1.0-Setup-x64.exe`)

![UpscalePeak Windows x64 Installer](docs/screenshots/installer-setup.png)

</div>

---

## Download & Installation (Windows x64)

Download **`UpscalePeak-1.1.0-Setup-x64.exe`** from the [**GitHub Releases**](https://github.com/zypherianastrid/upscalepeak/releases/latest) page.

### Interactive Setup
1. Run `UpscalePeak-1.1.0-Setup-x64.exe`.
2. Choose your destination folder (defaults to `%LOCALAPPDATA%\Programs\UpscalePeak` — no Administrator rights required).
3. Toggle **Desktop** and **Start Menu** shortcuts and click **Install**.
4. To remove cleanly later, use Windows **Apps & Features** or run `uninstall.exe` from the installation directory.

### Silent & Automated Installer CLI Flags

`UpscalePeak-1.1.0-Setup-x64.exe` and `uninstall.exe` support scripted deployments:

| Flag | Description |
| :--- | :--- |
| `/S` or `--silent` | Run installation or uninstallation silently without opening the GUI |
| `/D=<path>` or `/D <path>` | Override target installation directory |
| `/NO-SHORTCUTS` or `--no-shortcuts` | Skip Desktop and Start Menu `.lnk` shortcut creation |
| `/UNINSTALL` or `--uninstall` | Trigger uninstallation mode |
| `--reg-subkey <subkey>` | Override the `HKCU` Uninstall registry subkey (for isolated testing) |

---

## Android Edition (`arm64-v8a`)

Download the signed release APK **`UpscalePeak-1.1.0-android-arm64.apk`** from [**GitHub Releases**](https://github.com/zypherianastrid/upscalepeak/releases/latest) (`minSdk 26` / Android 8.0+, `targetSdk 35`, `arm64-v8a`).

### Android Features & Optimizations
- **Native NCNN Vulkan + OpenMP Fallback**: Links directly against `libncnn` via C++20 JNI (`libupscalepeak_native.so`) with automatic Vulkan GPU acceleration and CPU tile fallback.
- **Responsive Compose Studio**: Adaptive portrait/tablet layout with Midnight Lavender & Crisp Light Material 3 palettes, interactive before/after comparison slider & zoomable canvas, model picker bottom sheet (`6 Built-in` models bundled offline), and settings sheet.
- **Tiled Inference & Double Upscale**: Configurable tile size (`0` auto / `64–512 px`), 2-pass TTA toggle, Double Upscale (`16x` for `4x` models), PNG/JPEG/WEBP export, live progress percentage, and instant cancellation.
- **Background Foreground Service**: `UpscaleForegroundService` (`dataSync`) keeps long-running jobs alive reliably when switching apps.
- **Hardened Offline Security**:
  - **Zero `INTERNET` permission** — all models and inference run strictly on-device.
  - `allowBackup="false"`, `usesCleartextTraffic="false"`, and `FileProvider` scoped strictly to `cacheDir/shared/`.
  - `SecurityValidator` guards custom `.param`/`.bin` imports against path traversal, malformed headers, and oversized model/image inputs (`MAX_IMAGE_DIM`, pixel caps), alongside Scoped Storage (`MediaStore`) saving to `Pictures/UpscalePeak`.

---

## Windows Features & v1.1.0 Optimizations

### Core Workflow & UI
- **4-Step Studio Workflow**: Select an image or folder, pick an AI model & scale factor, set an output directory (or default to the source path), and trigger **UpscalePeak** from the **sticky Step 4 footer** pinned cleanly at the bottom of the sidebar (`Step 1–3` scroll independently).
- **Single & Batch Modes**: Upscale single images (`PNG`, `JPG`, `JPEG`, `JFIF`, `WEBP`) or batch-process entire directories in one click.
- **Double Upscale**: Run a two-pass upscale in Single mode (up to `16x` with `4x` models) for extreme enlargements.
- **GPU-Accelerated Comparison Canvas**:
  - **Slider View**: Drag the split divider smoothly between **Original** and **Upscaled**, zoom from `100%` to `1000%` with the scroll wheel, and pan around fine details.
  - **4x Lens View**: Hover anywhere over the image to inspect synchronized `Original 4x` vs `UpscalePeak AI 4x` crops side by side.
- **Seamless Input & Clipboard**: Open via native file picker, OS drag-and-drop, or `Ctrl+V` clipboard paste; copy finished results straight back to the clipboard with **Copy Image**.
- **Custom NCNN & ONNX Models**: Point UpscalePeak to any folder containing custom NCNN (`.param` + `.bin` pairs) or ONNX (`.onnx`) models — scale factors (`2x`, `3x`, `4x`) are inferred automatically.
- **Output & Engine Controls**:
  - Export to **PNG**, **JPG**, or **WEBP** with adjustable compression (`0%–100%`).
  - **Custom Output Width** override with automatic aspect-ratio height calculation.
  - **Copy Image Metadata** (EXIF / ICC / XMP preservation across PNG, JPG, and WebP).
  - **GPU ID** selection (auto-detect, specific Vulkan/DirectML device IDs like `0` or `0,1`, or `cpu` for ONNX CPU fallback), **Custom Tile Size**, and **TTA Mode** (Test Time Augmentation).
- **Bilingual & Dual-Theme UI**: Switch between **Midnight Lavender** (Dark) and **Crisp Light** (Light) themes with Windows DWM titlebar synchronization, and between **English** and **Bahasa Indonesia**.
- **Diagnostics & Local Stats**: Live processing logs with one-click **Copy Logs**, session statistics (total/image/batch/double upscales, average & last duration), system hardware summary, and persistent settings in `%APPDATA%\UpscalePeak\settings.json`.

### Security & Performance Hardening (v1.1.0)
- **Argument & Path Injection Guards**: `sanitize_gpu_id` and `validate_model_id` strictly validate GPU selectors and reject path traversal (`..`, `/`, `\`, `:`, `\0`, leading `-`) across CLI assembly and NCNN/ONNX model lookup.
- **Image Header & Bomb Protection**: `validated_image_dimensions` inspects file magic bytes via `ImageReader::with_guessed_format()` and enforces `MAX_INPUT_IMAGE_DIM` (`32,768 px`) and `MAX_INPUT_IMAGE_PIXELS` (`268 MP`) before decoding.
- **ONNX Session Caching & Faster I/O**: Process-wide `SESSION_CACHE` avoids reloading identical ONNX graphs + DirectML EP state across runs, paired with single-pass RGBA tensor extraction and buffered `BufWriter` image encoding.
- **Atomic Settings Persistence**: `settings.json` writes to a sibling temporary file and atomically renames (`fs::rename`) so crashes never corrupt user preferences.

---

## AI Models

UpscalePeak bundles **6** ready-to-use `4x` neural upscaling models out of the box (shared across both Windows and Android):

| Model ID | Display Name | Scale | Best Suited For |
| :--- | :--- | :---: | :--- |
| `animesharp-4x` | **AnimeSharp** | `4x` | High-precision 4x model (Kim2091 AnimeSharp) for crisp anime, line art, and illustrations |
| `ultramix-balanced-4x` | **Ultramix (Non-Commercial)** | `4x` | Natural images with a balanced blend of sharpness and fine detail |
| `esrgan-animesharp-4x` | **ESRGAN AnimeSharp 4x** | `4x` | Sharp 4x upscaling tailored for anime, illustrations, and clean line work |
| `esrgan-ultramix-balanced-4x` | **ESRGAN UltraMix Balanced 4x** | `4x` | Balanced 4x ESRGAN model preserving natural textures with clean details |
| `realesr-general-v3-4x` | **RealESR General v3 4x** | `4x` | Fast, lightweight 4x general-purpose upscaler for everyday photos and graphics |
| `realesr-general-wdn-v3-4x` | **RealSR General WDN v3 4x** | `4x` | 4x general-purpose upscaler with built-in Wavelet Denoise (WDN) for noisy or compressed photos |

You can also add custom `.param`/`.bin` (NCNN) or `.onnx` (ONNX Runtime, Windows) models in **Settings → Add Custom Models**.

---

## Architecture

```text
crates/
├── upscalepeak-core/       # Core engine, CLI/GPU/model sanitization, NCNN & ONNX DirectML (cached), EXIF/ICC/XMP, i18n, atomic settings
├── upscalepeak-ui/         # Native GPUI desktop app, sticky Step 4 sidebar, Slider & 4x Lens canvas, clipboard, drag-drop, themes
└── upscalepeak-installer/  # Self-extracting tar.zst Windows x64 installer, PE stub uninstaller, shortcuts & registry integration
android/
├── app/src/main/cpp/       # C++20 JNI bridge & tiled NCNN Vulkan + OpenMP upscaler (libupscalepeak_native.so)
└── app/src/main/java/com/upscalepeak/app/
    ├── core/               # ModelRegistry (6 built-ins + custom), SecurityValidator, TilePlanner, NativeUpscaler
    ├── data/               # UpscaleRepository (Scoped Storage MediaStore), UpscaleForegroundService
    └── ui/                 # Jetpack Compose Material 3 studio, Slider/Zoom comparison canvas, sheets, ViewModel
resources/models/           # Single source of truth for the 6 bundled NCNN models (packed by both Windows & Android builds)
scripts/
├── build_icons.py          # Multi-resolution Windows .ico builder
├── build_installer.py      # Windows release builder & UPSCPK01 packer -> dist/UpscalePeak-1.1.0-Setup-x64.exe
├── setup_android_deps.py   # Fetches & verifies NCNN Android Vulkan SDK (SHA-256) -> android/third_party/ncnn
└── capture_screenshots.py  # Native Win32 PrintWindow screenshot automation
tests/python/               # Workspace assets, core logic, runner/metadata, ONNX, UI smoke, installer E2E, Android APK, and Playwright visual QA
```

---

## Building from Source

### Windows x64

#### Prerequisites
- **Rust toolchain** (`x86_64-pc-windows-msvc`)
- **Python 3.12+** (with `pytest` and `playwright` for running tests)
- Bundled NCNN runtime (`resources/win/bin/upscalepeak-bin.exe`) and models (`resources/models/`) included in the repository

```powershell
# Run the desktop application
cargo run --release -p upscalepeak-ui

# Build the 64-bit Windows installer -> dist/UpscalePeak-1.1.0-Setup-x64.exe
python scripts/build_installer.py
```

### Android (`arm64-v8a`)

#### Prerequisites
- **JDK 17+**
- **Android SDK** (`platform-tools`, `platforms;android-35`, `build-tools;35.0.0`, `cmake;3.31.6`, `ndk;30.0.16248370`)

```powershell
# 1. Download & verify NCNN Android Vulkan prebuilt SDK into android/third_party/ncnn
python scripts/setup_android_deps.py

# 2. Configure signing properties / keystore in android/keystore/ (see android/app/build.gradle.kts),
#    then build the release APK (automatically packs ../resources/models into assets/models/)
Push-Location android
.\gradlew.bat testDebugUnitTest lintDebug assembleRelease --no-daemon
Pop-Location
```

### Running Tests

```powershell
# Rust unit & integration tests (core, UI, installer)
cargo test --workspace --offline

# Android JVM unit tests & Android Lint
Push-Location android
.\gradlew.bat testDebugUnitTest lintDebug --no-daemon
Pop-Location

# Python syntax validation (PowerShell)
$pyFiles = (Get-ChildItem tests/python/*.py, scripts/*.py).FullName
python -m py_compile @pyFiles

# End-to-end, ONNX, installer, Android APK, and Playwright visual QA suite
python -m pytest tests/python -v
```

---

## License & Credits

- Licensed under the **GNU Affero General Public License v3.0 (`AGPL-3.0-only`)** — see [LICENSE](LICENSE).
- Powered by [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN/) ([Real-ESRGAN_LICENSE.txt](Real-ESRGAN_LICENSE.txt)), [ncnn](https://github.com/Tencent/ncnn), [ONNX Runtime (`ort`)](https://github.com/pykeio/ort), [GPUI](https://github.com/zed-industries/zed), and [Jetpack Compose](https://developer.android.com/compose).
- Community model authors including **Kim2091** (`AnimeSharp`, `UltraMix Balanced`) and the Real-ESRGAN research team (`RealESR_General_v3`, `RealESRGAN_General_WDN_x4_v3`).
