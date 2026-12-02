<div align="center">

<img src="assets/icons/icon-128.png" alt="UpscalePeak Logo" width="96" height="96" />

# UpscalePeak

**Fast, native AI Image Upscaler for 64-bit Windows 10 & 11 — built in pure Rust + GPUI.**

[![Version](https://img.shields.io/badge/Version-1.0.0-C084FC?style=flat-square)](https://github.com/zypherianastrid/upscalepeak/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D4?style=flat-square)](https://github.com/zypherianastrid/upscalepeak/releases/latest)
[![Built with](https://img.shields.io/badge/Built%20with-Rust%20%2B%20GPUI-DEA584?style=flat-square)](https://www.rust-lang.org/)
[![Inference](https://img.shields.io/badge/AI%20Engine-NCNN%20Vulkan%20%2B%20ONNX%20DirectML-A855F7?style=flat-square)](https://github.com/zypherianastrid/upscalepeak)
[![License](https://img.shields.io/badge/License-AGPL--3.0-green?style=flat-square)](LICENSE)

100% Offline · Zero Telemetry · Hardware-Accelerated Vulkan & DirectML · No Electron or WebView

[Download Windows x64 Installer](https://github.com/zypherianastrid/upscalepeak/releases/latest) · [Screenshots](#-screenshots) · [Features](#-features) · [AI Models](#-ai-models) · [Build from Source](#-building-from-source)

</div>

---

## Overview

**UpscalePeak** is a modern, native Windows desktop AI image upscaler engineered from the ground up in **Rust** using Zed's GPU-accelerated **GPUI** framework. It combines local **NCNN Vulkan** neural upscaling (`upscalepeak-bin.exe`) and **ONNX Runtime** (`DirectML` GPU acceleration with automatic CPU fallback) inside a responsive, rounded lavender interface with zero browser runtime overhead.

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

#### Native GPUI Windows x64 Setup (`UpscalePeak-1.0.0-Setup-x64.exe`)

![UpscalePeak Windows x64 Installer](docs/screenshots/installer-setup.png)

</div>

---

## Download & Installation (Windows x64)

Download **`UpscalePeak-1.0.0-Setup-x64.exe`** from the [**GitHub Releases**](https://github.com/zypherianastrid/upscalepeak/releases/latest) page.

### Interactive Setup
1. Run `UpscalePeak-1.0.0-Setup-x64.exe`.
2. Choose your destination folder (defaults to `%LOCALAPPDATA%\Programs\UpscalePeak` — no Administrator rights required).
3. Toggle **Desktop** and **Start Menu** shortcuts and click **Install**.
4. To remove cleanly later, use Windows **Apps & Features** or run `uninstall.exe` from the installation directory.

### Silent & Automated Installer CLI Flags

`UpscalePeak-1.0.0-Setup-x64.exe` and `uninstall.exe` support scripted deployments:

| Flag | Description |
| :--- | :--- |
| `/S` or `--silent` | Run installation or uninstallation silently without opening the GUI |
| `/D=<path>` or `/D <path>` | Override target installation directory |
| `/NO-SHORTCUTS` or `--no-shortcuts` | Skip Desktop and Start Menu `.lnk` shortcut creation |
| `/UNINSTALL` or `--uninstall` | Trigger uninstallation mode |
| `--reg-subkey <subkey>` | Override the `HKCU` Uninstall registry subkey (for isolated testing) |

---

## Features

- **4-Step Studio Workflow**: Select an image or folder, pick an AI model & scale factor, set an output directory (or default to the source path), and run **UpscalePeak**.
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

---

## AI Models

UpscalePeak bundles 5 ready-to-use `4x` neural upscaling models out of the box:

| Model ID | Display Name | Scale | Best Suited For |
| :--- | :--- | :---: | :--- |
| `animesharp-4x` | **AnimeSharp** | `4x` | High-precision 4x model (Kim2091 AnimeSharp) for crisp anime, line art, and illustrations |
| `ultramix-balanced-4x` | **Ultramix (Non-Commercial)** | `4x` | Natural images with a balanced blend of sharpness and fine detail |
| `esrgan-animesharp-4x` | **ESRGAN AnimeSharp 4x** | `4x` | Sharp 4x upscaling tailored for anime, illustrations, and clean line work |
| `esrgan-ultramix-balanced-4x` | **ESRGAN UltraMix Balanced 4x** | `4x` | Balanced 4x ESRGAN model preserving natural textures with clean details |
| `realesr-general-v3-4x` | **RealESR General v3 4x** | `4x` | Fast, lightweight 4x general-purpose upscaler for everyday photos and graphics |

You can also add custom `.param`/`.bin` (NCNN) or `.onnx` (ONNX Runtime) models in **Settings → Add Custom Models**.

---

## Architecture

UpscalePeak is structured as a three-crate Rust workspace:

```text
crates/
├── upscalepeak-core/       # Core engine, CLI args, model registry, NCNN & ONNX DirectML runners, EXIF/ICC/XMP metadata, i18n, settings
├── upscalepeak-ui/         # Native GPUI desktop application, comparison canvas (Slider & 4x Lens), clipboard, drag-drop, themes
└── upscalepeak-installer/  # Self-extracting tar.zst Windows x64 installer, PE stub uninstaller, shortcuts & registry integration
scripts/
├── build_icons.py          # Multi-resolution Windows .ico builder
├── build_installer.py      # Release builder and UPSCPK01 payload packer -> dist/UpscalePeak-1.0.0-Setup-x64.exe
└── capture_screenshots.py  # Native Win32 PrintWindow screenshot automation
tests/python/               # Core CLI, runner/metadata, ONNX, UI smoke, installer E2E, and Playwright visual QA suites
```

---

## Building from Source

### Prerequisites (Windows 10/11 x64)
- **Rust toolchain** (MSVC target `x86_64-pc-windows-msvc`)
- **Python 3.12+** (with `pytest` and `playwright` for running the test suite)
- Bundled NCNN runtime (`resources/win/bin/upscalepeak-bin.exe`) and models (`resources/models/`) included in the repository

### Run & Build Commands

```powershell
# Run the desktop application in development/release mode
cargo run --release -p upscalepeak-ui

# Build the full 64-bit Windows installer -> dist/UpscalePeak-1.0.0-Setup-x64.exe
python scripts/build_installer.py
```

### Running Tests

```powershell
# Rust unit & integration tests (core, UI, installer)
cargo test --workspace --offline

# Python syntax validation
python -m py_compile tests/python/*.py scripts/*.py

# End-to-end, ONNX, installer, and Playwright visual QA suite
python -m pytest tests/python -v
```

---

## License & Credits

- Licensed under the **GNU Affero General Public License v3.0 (`AGPL-3.0-only`)** — see [LICENSE](LICENSE).
- Powered by [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN/) ([Real-ESRGAN_LICENSE.txt](Real-ESRGAN_LICENSE.txt)), [ncnn](https://github.com/Tencent/ncnn), [ONNX Runtime (`ort`)](https://github.com/pykeio/ort), and [GPUI](https://github.com/zed-industries/zed).
- Community model authors including **Kim2091** (`AnimeSharp`, `UltraMix Balanced`) and the Real-ESRGAN research team.
