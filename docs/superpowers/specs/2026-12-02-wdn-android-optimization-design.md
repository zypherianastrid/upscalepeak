# UpscalePeak v1.1.0 Design Spec: RealSR-WDN Model, Android App (NCNN Vulkan), and Cross-Platform Optimizations

**Date:** 2026-12-02
**Status:** Proposed (Awaiting User Approval)

---

## 1. Intent & Scope

Extend **UpscalePeak** across three coordinated workstreams:
1. **Add RealSR-WDN (`realesr-general-wdn-v3-4x`)** as a built-in `4x` denoising + super-resolution model (`RealESRGAN_General_WDN_x4_v3.bin` + `.param` from `upscayl/custom-models`).
2. **Optimize UpscalePeak Windows Desktop (Rust + GPUI)** across **Layout**, **Performance**, and **Security**.
3. **Build UpscalePeak Android (`android/`)** using **Kotlin + Jetpack Compose + Material 3 + C++20 JNI (`ncnn-20261020-android-vulkan`, `arm64-v8a`)**, optimized for mobile **Layout**, **Performance**, and **Security**, and package an installable release `.apk` alongside the updated Windows `Setup-x64.exe` and `README.md`.

---

## 2. Approaches Considered & Selected

- **Android Inference Engine**:
  - **Selected — Option A (Native C++ NCNN Vulkan via Android NDK + `ncnn-android-vulkan`)**: Shares the exact `.param` + `.bin` model format with Windows, unlocks GPU Vulkan acceleration (with automatic OpenMP CPU fallback when Vulkan is absent), and runs all 6 built-in models plus user-imported `.param`/`.bin` pairs completely offline. Trade-off: requires installing Android NDK (`ndk;28.2.13676358` or `29.0.14206865`) and CMake (`cmake;3.31.6`) via `sdkmanager`.
  - **Rejected — Option B (ONNX Runtime Android)**: Requires converting all NCNN models to `.onnx` and loses native `.param`/`.bin` parity with Windows.
- **Model Identifier (`realesr-general-wdn-v3-4x`)**:
  - Normalized to match existing `realesr-general-v3-4x` naming in `BUILT_IN_MODELS`, i18n (`EN` / `ID`), and `resources/models/`.

---

## 3. Workstream 1: RealSR-WDN Model Integration

- Download and verify `RealESRGAN_General_WDN_x4_v3.bin` (2,435,272 bytes) and `.param` (5,019 bytes, `7767517` NCNN magic, `data` → `output`, `4x` scale) into `resources/models/realesr-general-wdn-v3-4x.{bin,param}`.
- Register `"realesr-general-wdn-v3-4x"` in `upscalepeak_core::models::BUILT_IN_MODELS` (increasing built-in count from 5 to 6).
- Add English and Indonesian display names & descriptions in `crates/upscalepeak-core/src/i18n.rs`:
  - EN: `"RealSR General WDN v3 4x"` — `"4x general-purpose upscaler with built-in Wavelet Denoise (WDN) for noisy or compressed photos."`
  - ID: `"RealSR General WDN v3 4x"` — `"Upscaler serbaguna 4x dengan Wavelet Denoise (WDN) bawaan untuk foto berbintik atau terkompresi."`
- Update `ModelPickerModal` badge (`"6 Built-in"`), `scripts/build_installer.py` (auto-stages all `resources/models/*`), and `tests/python/test_workspace_assets.py` + Rust unit tests.

---

## 4. Workstream 2: Windows Desktop Optimization (Layout, Performance, Security)

### 4.1 Layout Optimization (`crates/upscalepeak-ui`)
- **Sticky Step 4 CTA Footer**: Split `render_workflow_sidebar` (`sidebar.rs`) into a scrollable container (`Step 1`–`Step 3`) plus a non-scrolling pinned footer card (`Step 4` — `UpscalePeak` / `STOP` button) so loading an image never pushes the primary CTA off-screen at `1240×820` or minimum `1024×680`.
- **Responsive Spacing & Overflow Polish**: Tighten card gaps slightly (`gap_3`, `p_3p5`), keep model/output badges wrapped cleanly without clipping, and preserve `CompareCanvas` aspect-ratio centering.

### 4.2 Performance Optimization (`crates/upscalepeak-core` & `crates/upscalepeak-ui`)
- **ONNX Session Cache (`onnx_engine.rs`)**: Cache compiled `ort::Session` instances (keyed by canonical path, `gpu_id`, and file modified timestamp) in a process-wide `Mutex` / LRU-1 cache so Batch mode and Double Upscale skip repeated model loading and DirectML shader compilation.
- **Zero-Allocation / Slice-Based Pixel Loops (`onnx_engine.rs`)**:
  - Decode once to `DynamicImage`; extract RGB and optional alpha from a single `to_rgba8()` pass when `has_alpha` is true (avoiding double decode).
  - Replace per-pixel `get_pixel`/`put_pixel` and nested scalar TTA flip loops with slice/row-stride memory copies and `BufWriter` I/O for PNG/WebP encoding.
- **Compiler Hygiene**: Clean up the unused `pb_tensor_value_info` warning in `onnx_engine.rs`.

### 4.3 Security Optimization (`crates/upscalepeak-core`, `crates/upscalepeak-ui`, `crates/upscalepeak-installer`)
- **CLI Argument & Path Traversal Hardening (`args.rs`, `models.rs`)**:
  - Sanitize `gpu_id` so only empty, `"cpu"`, or comma-separated non-negative ASCII digits (`0`, `0,1`) are forwarded to `upscalepeak-bin.exe` (rejecting arbitrary flags or malformed tokens).
  - Reject model identifiers containing `/`, `\`, `:`, null bytes, or `..` traversal components in `detect_model_format` / `find_onnx_model_file` / `build_*_args`.
- **Image Header & Decompression-Bomb Guard (`state.rs`, `onnx_engine.rs`)**:
  - Verify image magic bytes via `ImageReader::open(&path)?.with_guessed_format()?.into_dimensions()` on load, rejecting non-image or corrupt payloads renamed with `.png`/`.jpg` extensions.
  - Enforce explicit pixel-count and dimension bounds (`max_side <= 32_768`, `width * height <= 268_435_456` pixels) before allocating full raster buffers.
- **Atomic Settings Persistence (`settings.rs`)**: Write `settings.json` to a temporary sibling file (`settings.json.tmp.<pid>`) and rename/replace atomically to avoid corruption on unexpected exit.

---

## 5. Workstream 3: UpscalePeak Android App (`android/`)

### 5.1 Project & Native Architecture
- **Location**: `android/` Gradle project (Kotlin 2.x, AGP 8.7+, `minSdk = 26`, `targetSdk = 35`, `compileSdk = 35`, `abiFilters = ["arm64-v8a"]`).
- **Native Engine (`android/app/src/main/cpp/`)**:
  - `CMakeLists.txt` linking prebuilt `ncnn-20261020-android-vulkan` static libs + `vulkan` + `jnigraphics` + `android` + `log`.
  - `upscale_jni.cpp`: Tiled NCNN inference (`tile_size` adaptive by device RAM / user setting, `10px` tile overlap padding to eliminate seams, optional 2-pass TTA mode, automatic Vulkan GPU detection with graceful OpenMP CPU fallback).
  - Reads `.param`/`.bin` directly from `AssetManager` (for the 6 bundled models) or validated app-private storage (for custom models), streams progress percentages and cancellation checks via `std::atomic<bool>` back to Kotlin.
  - Note on APK packaging: Bundling all 6 models (~165 MB) in `assets/models/` with `androidResources.noCompress += listOf("bin", "param")` allows zero-extraction memory-mapped/streamed asset loading and standalone APK distribution on GitHub Releases (`UpscalePeak-1.1.0-android-arm64.apk`).

### 5.2 Android UI & Layout Optimization (Jetpack Compose + Material 3)
- **Brand & Theme Parity**: Exact **Midnight Lavender** (Dark) and **Crisp Light** (Light) color tokens + geometric peak vector icon (`ic_launcher`).
- **Adaptive Single-Screen Studio**:
  - Top App Bar: App title, **Theme Toggle**, **Language Toggle (EN/ID)**, and **Settings** sheet trigger.
  - Interactive **Before / After Canvas**: Drag split divider, pinch-to-zoom (`1x–8x`) & pan, plus **4x Lens** hold-to-inspect loupe.
  - Compact **Sticky Bottom Control Dock**: Image Picker (Android Photo Picker / SAF), Model Selector bottom sheet (showing all 6 built-in models + custom imported `.param`/`.bin`), Scale / WDN / TTA quick chips, and **Upscale / Save to Gallery / Share** actions.
  - Responsive tablet/landscape two-pane layout (`LocalConfiguration` width breakpoint `>= 600dp`).

### 5.3 Android Performance Optimization
- **Bounded Memory Preview**: Decode UI preview bitmaps with `inJustDecodeBounds` + `inSampleSize` capped at `<= 2048px` (display) while saving full-resolution upscaled output directly to disk/MediaStore, preventing `OutOfMemoryError` on 12MP–50MP phone photos.
- **Adaptive Tiling & Background Execution**: Default mobile tile size (`192` or `256` based on `ActivityManager.MemoryInfo`), `Dispatchers.Default` worker with `ForegroundService` notification (`dataSync`) for long jobs, and immediate cancellation support.
- **R8 / ProGuard**: Enable `isMinifyEnabled = true` and `isShrinkResources = true` for release APK builds.

### 5.4 Android Security Optimization
- **100% Offline, Zero Network**: No `android.permission.INTERNET` in `AndroidManifest.xml`.
- **Scoped Storage Only**: Android Photo Picker + SAF (`ACTION_OPEN_DOCUMENT`) for input & custom models; `MediaStore.Images.Media` (`Pictures/UpscalePeak`) for saving outputs — no legacy `READ_EXTERNAL_STORAGE` / `MANAGE_EXTERNAL_STORAGE`.
- **Manifest & Storage Hardening**: `android:allowBackup="false"`, `android:usesCleartextTraffic="false"`, `FileProvider` restricted to `cacheDir/shared/`.
- **Custom Model & Input Validation**: Validate `.param` header (`7767517`), sanitize filenames (`[a-zA-Z0-9._-]+`), cap custom model size (`<= 256 MB`), verify image header & cap input dimensions (`<= 4096×4096` / `16 MP` safe mobile input guard with clear user warning).

---

## 6. Verification & Release Plan

- **Windows**: `check_syntax.py`, `cargo test --workspace --offline`, `pytest tests/python -v` (including `test_visual_qa_playwright.py` and `test_installer_e2e.py`), fresh `UpscalePeak-1.1.0-Setup-x64.exe` build, updated screenshots.
- **Android**: Install `ndk;28.2.13676358` + `cmake;3.31.6` + `ncnn-20261020-android-vulkan`, run `./gradlew testDebugUnitTest lintDebug assembleRelease`, verify signed/aligned APK (`apkanalyzer` / `aapt2` check) and Python verification suite.
- **Note**: No physical device or AVD emulator is currently attached (`adb devices` empty); if an emulator/device isn't connected, Android runtime/JNI verification covers Gradle JVM unit tests, lint, C++ native compilation for `arm64-v8a`, and APK inspection (unless an emulator is requested/installed).
- **GitHub**: Bump workspace & Android version to `1.1.0` (or update `README.md`), commit & push to `main`, and publish Release `v1.1.0` with both `UpscalePeak-1.1.0-Setup-x64.exe` and `UpscalePeak-1.1.0-android-arm64.apk`.
