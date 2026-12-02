# UpscalePeak GitHub Repository, README & Windows x64 Release Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` and `superpowers:verification-before-completion`. Every Python file created/modified must pass `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py` before running `pytest`.

**Goal:** Finalize UpscalePeak with genuine application screenshots and a complete `README.md`, verify all Rust + Python/Playwright tests and the 64-bit Windows installer, push to public `zypherianastrid/upscalepeak` on `main`, and publish the `v1.0.0` GitHub Release with `UpscalePeak-1.0.0-Setup-x64.exe`.

**Architecture:** Native Rust + GPUI desktop workspace (`upscalepeak-core`, `upscalepeak-ui`, `upscalepeak-installer`) supporting NCNN Vulkan (`upscalepeak-bin.exe`) and ONNX Runtime DirectML/CPU custom models, packaged into a self-extracting `tar.zst` Windows x64 setup executable (`dist/UpscalePeak-1.0.0-Setup-x64.exe`).

**Tech Stack:** Rust (GPUI, `ort`/DirectML, `zstd`, `tar`, Win32), Python (`pytest`, `playwright`), GitHub CLI (`gh`).

## Global Constraints
- Preserve all existing passing tests and runtime assets required by `tests/python/*` and `scripts/build_installer.py`.
- Target repository: `zypherianastrid/upscalepeak` (public), default branch `main` (merge `feat/rust-gpui` into `main`).
- Release asset: `dist/UpscalePeak-1.0.0-Setup-x64.exe` attached to tag `v1.0.0`.
- Only state observed command outputs, file paths, and verified screenshot contents.

---

### Task 1: Baseline Verification
- [ ] Run `cargo test --workspace --offline` and verify 0 failures.
- [ ] Run `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/*.py scripts/*.py`.
- [ ] Run `python -m pytest tests/python -v` and verify all tests pass.

### Task 2: Capture Genuine Application Screenshots
- [ ] Write a Python screenshot helper script in `scripts/capture_screenshots.py` (using Win32 `PrintWindow` / `ctypes` and `%APPDATA%\UpscalePeak\settings.json` backup/restore) to capture real rendered windows of `upscalepeak.exe` (Dark *Midnight Lavender* theme, Light *Crisp Light* theme, and/or Settings) and `upscalepeak-installer.exe` into `docs/screenshots/`.
- [ ] Run `check_syntax.py` on `scripts/capture_screenshots.py`, execute it, and visually inspect every generated PNG via `read_file` to verify non-blank, crisp UI rendering.

### Task 3: Author Complete `README.md` & Clean Obsolete Root Artifacts
- [ ] Replace the legacy Electron `README.md` with a comprehensive `README.md` for **UpscalePeak v1.0.0** covering: Overview, Key Features, Screenshots gallery (`docs/screenshots/*.png`), Built-in & Custom AI Models (NCNN Vulkan & ONNX DirectML/CPU), 64-bit Windows Installation (GUI & Silent CLI flags), Keyboard Shortcuts, Build from Source & Testing, Architecture, and License (`AGPL-3.0-only`).
- [ ] Clean up any obsolete legacy Electron/Upscayl image files if unused, while keeping `to_upscale.jpeg`, `LICENSE`, `Real-ESRGAN_LICENSE.txt`, and all test/runtime dependencies intact.

### Task 4: Full Verification Before Commit & Release
- [ ] Run `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py` on all Python scripts/tests.
- [ ] Run `cargo test --workspace --offline`.
- [ ] Run `python -m pytest tests/python -v` (including `test_visual_qa_playwright.py` and `test_installer_e2e.py`).
- [ ] Verify `dist/UpscalePeak-1.0.0-Setup-x64.exe` exists and passes trailer/installer verification (rebuild via `python scripts/build_installer.py` if any source changed).

### Task 5: Commit, Merge to `main`, Push & Publish Release
- [ ] Stage and commit all UpscalePeak changes on `feat/rust-gpui`.
- [ ] Fetch/reconcile remote `zypherianastrid/upscalepeak` (preserving or superseding its empty `.gitattributes` initial commit cleanly on `main`), merge `feat/rust-gpui` into `main`, set repo visibility to `public`, push `main` and set `main` as default branch.
- [ ] Create GitHub Release `v1.0.0` via `gh release create v1.0.0 dist/UpscalePeak-1.0.0-Setup-x64.exe` with complete release notes and verify via `gh release view v1.0.0`.
