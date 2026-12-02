# UpscalePeak v1.1.0 Implementation Plan: RealSR-WDN, Windows Optimizations, and Android App

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans`, `superpowers:test-driven-development`, and `superpowers:verification-before-completion`. Every Python file created/modified must pass `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py` before running `pytest`.

**Goal:** Add `realesr-general-wdn-v3-4x` (`RealESRGAN_General_WDN_x4_v3`), optimize UpscalePeak Windows (sticky Step 4 layout, ONNX session caching & slice pixel processing, CLI/image/path security hardening), build the Android `arm64-v8a` app (`android/`, Kotlin + Jetpack Compose + NCNN Vulkan C++ JNI), and publish `v1.1.0` to GitHub Releases with both Windows x64 installer and signed Android APK.

**Architecture:** Three-part extension of the existing Rust/GPUI workspace plus a sibling `android/` Gradle project sharing the 6 bundled NCNN `.bin`/`.param` models and Midnight Lavender / Crisp Light brand design.

**Tech Stack:** Rust (`upscalepeak-core`, `upscalepeak-ui`, `upscalepeak-installer`), Python (`pytest`, `playwright`), Android SDK 35, Android NDK (`28.2.13676358`), CMake (`3.31.6`), `ncnn-20261020-android-vulkan`, Kotlin, Jetpack Compose Material 3.

**Spec:** [2026-12-02-wdn-android-optimization-design.md](file:///c:/Users/Administrator/Documents/upscayl-main/upscayl-main/docs/superpowers/specs/2026-12-02-wdn-android-optimization-design.md)

## Global Constraints
- Version across `Cargo.toml`, `scripts/build_installer.py`, `header.rs`, `installer/ui.rs`, and `android/app/build.gradle.kts`: `1.1.0`.
- All 6 built-in models must remain valid NCNN `.param` (`7767517` magic) + `.bin` pairs in `resources/models/` and `android/app/src/main/assets/models/`.
- Zero `INTERNET` permission in Android manifest; Scoped Storage (`Photo Picker` / `SAF` / `MediaStore`) only.
- Preserve all existing passing Rust (`80/80`) and Python/Playwright (`16/16`) tests and add new tests for every security, layout, performance, WDN, and Android module change.

---

### Task 1: Add RealSR-WDN (`realesr-general-wdn-v3-4x`) Model & Bump Version to `1.1.0`
- **Files:** `resources/models/realesr-general-wdn-v3-4x.{bin,param}`, `crates/upscalepeak-core/src/models.rs`, `crates/upscalepeak-core/src/i18n.rs`, `crates/upscalepeak-ui/src/views/model_picker.rs`, `Cargo.toml`, `crates/upscalepeak-ui/src/views/header.rs`, `crates/upscalepeak-installer/src/ui.rs`, `scripts/build_installer.py`, `tests/python/test_workspace_assets.py`.
- [ ] Write failing unit & Python asset tests asserting `BUILT_IN_MODELS` has 6 models including `"realesr-general-wdn-v3-4x"`, i18n EN/ID keys exist with parity, and model files exist in `resources/models/`.
- [ ] Download `RealESRGAN_General_WDN_x4_v3.{bin,param}` from `upscayl/custom-models`, verify NCNN `7767517` magic + byte sizes, register in `models.rs` and `i18n.rs`, and bump version strings to `1.1.0`.
- [ ] Run `cargo test --workspace --offline` and `pytest tests/python/test_workspace_assets.py tests/python/test_core_logic.py -v` -> PASS.

### Task 2: Windows Security & Performance Hardening (`upscalepeak-core` & `upscalepeak-ui`)
- **Files:** `crates/upscalepeak-core/src/args.rs`, `crates/upscalepeak-core/src/models.rs`, `crates/upscalepeak-core/src/settings.rs`, `crates/upscalepeak-core/src/onnx_engine.rs`, `crates/upscalepeak-ui/src/state.rs`.
- [ ] Write failing tests (TDD RED):
  - `gpu_id` sanitizer rejects flag injection (`"0 --help"`, `"-i evil"`) and keeps valid selectors (`""`, `"cpu"`, `"0"`, `"0, 1"`).
  - Model ID validator rejects path traversal (`"../evil"`, `"foo\\bar"`, `"a/b"`).
  - Image loader validates magic bytes (rejects text file renamed to `.png`) and enforces dimension/pixel limits.
  - Atomic settings save writes cleanly without leaving `.tmp` residue.
  - ONNX session cache reuses cached session across consecutive runs.
- [ ] Run tests to confirm FAIL, then implement:
  - `sanitize_gpu_id` & `validate_model_id` in `args.rs` / `models.rs` / `runner.rs`.
  - Magic-byte header check (`ImageReader::open(...).with_guessed_format()?.into_dimensions()`) + max pixel/dimension guard in `state.rs` and `onnx_engine.rs`.
  - Atomic `save_to` temp-file + replace in `settings.rs`.
  - Process-wide ONNX session cache + single-pass RGBA/alpha extraction + slice-based TTA/output loops + clean `pb_tensor_value_info` warning in `onnx_engine.rs`.
- [ ] Run `cargo test --workspace --offline` and `pytest tests/python/test_onnx_support.py tests/python/test_runner_and_metadata.py -v` -> PASS.

### Task 3: Windows Layout Optimization (Sticky Step 4 CTA & Responsive Sidebar)
- **Files:** `crates/upscalepeak-ui/src/views/sidebar.rs`, `crates/upscalepeak-ui/src/main.rs` (if needed).
- [ ] Write unit test verifying sidebar layout split helper / sticky Step 4 configuration and zero-clipping invariants.
- [ ] Refactor `render_workflow_sidebar` in `sidebar.rs` to return a flex column with a scrollable `Step 1–3` body (`flex_1().min_h_0().overflow_y_scroll()`) and a non-scrolling sticky `Step 4` footer (`flex_none()`), tightening spacing so `UpscalePeak` CTA is always visible at `1240×820` and `1024×680`.
- [ ] Run `cargo test --workspace --offline` and `pytest tests/python/test_ui_smoke.py -v` -> PASS.

### Task 4: Install Android NDK, CMake & Prebuilt `ncnn-20261020-android-vulkan`
- [ ] Install `ndk;28.2.13676358` and `cmake;3.31.6` via `sdkmanager.bat` (`yes` licenses accepted).
- [ ] Download and extract `ncnn-20261020-android-vulkan.zip` into `android/third_party/ncnn/` (or `.gradle`/ignored cache + documented fetch script `scripts/setup_android_deps.py` so GitHub repo stays lean without committing 40MB+ SDK headers/libs!).
- [ ] Verify `ndk`, `cmake`, and `arm64-v8a/libncnn.a` are present on disk.

### Task 5: Build UpscalePeak Android (`android/`) — Native NCNN Vulkan JNI + Compose UI + Security/Perf
- **Files:** `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`, `android/app/build.gradle.kts`, `android/app/proguard-rules.pro`, `android/app/src/main/AndroidManifest.xml`, `android/app/src/main/res/xml/file_paths.xml`, `android/app/src/main/cpp/CMakeLists.txt`, `android/app/src/main/cpp/upscale_jni.cpp`, `android/app/src/main/java/com/upscalepeak/app/...`, `android/app/src/test/java/com/upscalepeak/app/...`.
- [ ] Scaffold Gradle wrapper (`gradle-8.11.1-all` already cached) and project configs with `minSdk = 26`, `targetSdk = 35`, `abiFilters += "arm64-v8a"`, R8 minification & resource shrinking, and local release keystore config (in `android/keystore/`, git-ignored).
- [ ] Write failing JVM unit tests (`ModelRegistryTest`, `SecurityValidatorTest`, `TilePlannerTest`) covering:
  - 6 built-in models + WDN metadata + EN/ID localization.
  - `.param` magic (`7767517`), filename sanitization (`^[a-zA-Z0-9._-]+$`), max file size (`<= 256 MB`), input dimension cap (`<= 4096×4096` / `16 MP`), output filename sanitization.
  - Adaptive tile sizing (`tileSize`, overlap padding, `inSampleSize` preview downsampling).
- [ ] Implement Kotlin domain, security, and ViewModel layers to pass all JVM unit tests.
- [ ] Implement C++20 JNI engine (`upscale_jni.cpp`): NCNN Vulkan GPU init (with automatic CPU OpenMP fallback), `AssetManager` + custom file model loading, overlap-padded tiled inference (`10px` pad, reusable tile buffers), optional 2-pass TTA, live progress callback, and atomic cancellation.
- [ ] Implement Jetpack Compose Material 3 UI:
  - Midnight Lavender & Crisp Light themes + geometric peak app icon.
  - Edge-to-edge adaptive Studio Workspace (portrait single-column + `>= 600dp` tablet/landscape two-pane).
  - Interactive Before/After Split Slider, pinch-to-zoom (`1x–8x`) & pan, and 4x Lens hold-to-inspect loupe.
  - Model Picker sheet (all 6 built-in models + custom `.param`/`.bin` import via SAF), Settings sheet (format PNG/JPG/WEBP, compression, tile size, TTA, GPU/CPU toggle, theme, EN/ID language), MediaStore gallery saving (`Pictures/UpscalePeak`), and Share via `FileProvider`.
- [ ] Run `./gradlew testDebugUnitTest lintDebug assembleRelease` and verify signed `UpscalePeak-1.1.0-android-arm64.apk` via `apkanalyzer` / `aapt2`.

### Task 6: Rebuild Windows Installer, Capture Screenshots, Update `README.md`, Test & Publish `v1.1.0`
- [ ] Run `python scripts/build_installer.py` to build `dist/UpscalePeak-1.1.0-Setup-x64.exe` and copy signed Android APK to `dist/UpscalePeak-1.1.0-android-arm64.apk`.
- [ ] Update `scripts/capture_screenshots.py` if needed and capture fresh Windows screenshots showing sticky Step 4 CTA and 6-model picker (`realesr-general-wdn-v3-4x`).
- [ ] Run full verification: `check_syntax.py`, `cargo test --workspace --offline`, `pytest tests/python -v`, and Android `./gradlew testDebugUnitTest lintDebug`.
- [ ] Update `README.md` with `v1.1.0`, RealSR-WDN model, Windows optimizations, and Android section (build, features, APK download, permissions/security).
- [ ] Commit, merge/push to `main` on `zypherianastrid/upscalepeak`, and publish GitHub Release `v1.1.0` with both `UpscalePeak-1.1.0-Setup-x64.exe` and `UpscalePeak-1.1.0-android-arm64.apk`.
