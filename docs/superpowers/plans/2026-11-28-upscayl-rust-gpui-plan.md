# Upscayl Rust + GPUI & 64-bit Windows Installer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Upscayl's Electron + Next.js wrapper with a native 64-bit Rust + GPUI (`zed-industries/zed` `main`) desktop application (`upscayl.exe`) and build a self-contained 64-bit Windows `.exe` setup installer (`dist/Upscayl-2.15.0-Setup-x64.exe`).

**Architecture:** A three-crate Cargo workspace (`upscayl-core`, `upscayl-ui`, `upscayl-installer`) separates pure upscaling/process/metadata/settings logic from the DirectX 11 GPUI studio interface and the PE-trailer self-extracting Windows installer. The existing native C++/NCNN engine (`resources/win/bin/upscayl-bin.exe` + `vcomp140*.dll`) and 7 built-in models (`resources/models/*`) remain the AI inference backend, while Electron, Node.js, Next.js, and non-Windows platform files are removed after migrating shared fonts, icons, and model comparison images into `assets/`.

**Tech Stack:** Python 3.14, pytest, Playwright (`playwright`), Playwright MCP, Rust 1.100.0 (`x86_64-pc-windows-msvc`), GPUI & `gpui_platform` (`https://github.com/zed-industries/zed`), `windows` crate, `zstd`, `tar`, `img-parts`, `image`, `serde`, `serde_json`, `flume`, `sysinfo`.

**Spec:** [2026-11-28-upscayl-rust-gpui-design.md](file:///c:/Users/Administrator/Documents/upscayl-main/upscayl-main/docs/superpowers/specs/2026-11-28-upscayl-rust-gpui-design.md)

---

## Global Constraints

1. **Pure Native Desktop Stack**: Zero WebView2, CEF, Electron, or Node.js dependencies in runtime app or installer.
2. **Testing & Syntax Discipline**:
   - Every Python script and test file MUST pass `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py <files>` (0 errors) BEFORE execution in both RED and GREEN TDD stages.
   - Verification MUST combine Rust (`cargo test --workspace`, `cargo build --release`) AND Python `pytest`, Python `playwright`, and Playwright MCP verification.
   - Note: Python environment has `pytest` and `playwright` installed (no `Pillow`); parse PNG/JPG/WEBP headers in Python tests with `struct` or use `upscayl-core-cli` helpers.
3. **Workspace Status**: This folder has no `.git` repository; track milestones via passing task checks and file verification instead of git commits.
4. **Windows Target Only**: Target `x86_64-pc-windows-msvc` with MSVC `14.44.35207` and Windows SDK `10.0.26100.0` (`fxc.exe` required for GPUI release shaders).

## Review Focus

1. **Windows Path & Special Character Handling**: Spaces, Unicode characters, and paths `>= 255` characters passed to `upscayl-bin.exe` without console popup (`CREATE_NO_WINDOW`) or truncated output names.
2. **Double Upscayl & Process Cancellation**: Exact pass-1 (`no -w/-c/-x`) vs pass-2 (`-i out -o out` with `-w/-c/-x`) argument fidelity, plus immediate process-tree kill on `Stop` or window close without emitting false completion events.
3. **Custom Model Discovery & Scale Inference**: Correct validation of `.param` + `.bin` files in custom folders and `2x`/`3x`/`4x` scale inference from model filenames.
4. **Comparison Canvas & Clipboard Edge Cases**: Exact coordinate mapping for letterboxed/zoomed Split Slider and 4x Lens Views, plus `Ctrl+V` clipboard handling across `ClipboardEntry::Image` and `ClipboardEntry::ExternalPaths`.
5. **PE-Trailer Installer & Clean Uninstall**: Streaming `tar.zst` payload via footer trailer (`UPSCAYL1`) regardless of install path, Win32 `IShellLinkW` shortcuts, Registry uninstall keys, and self-deleting `uninstall.exe /S`.

---

## File Structure Map

- `Cargo.toml` — Workspace manifest (`crates/upscayl-core`, `crates/upscayl-ui`, `crates/upscayl-installer`)
- `assets/fonts/poppins/*.ttf` — Embedded Poppins font family
- `assets/icons/{upscayl.ico,icon-128.png,icon-512.png}` — Windows EXE icon + app icons
- `assets/model-comparison/<model-id>/{before,after}.webp` — 7 built-in model preview pairs
- `crates/upscayl-core/src/{lib.rs,models.rs,paths.rs,args.rs,runner.rs,metadata.rs,settings.rs,i18n.rs,sysinfo.rs,bin/upscayl_core_cli.rs}`
- `crates/upscayl-ui/{build.rs,resources/app.rc,resources/app.manifest,src/{main.rs,assets.rs,theme.rs,state.rs,clipboard.rs,notifications.rs,components/{mod.rs,widgets.rs},views/{mod.rs,header.rs,sidebar.rs,model_picker.rs,settings_view.rs,workspace.rs,compare_canvas.rs}}}`
- `crates/upscayl-installer/{build.rs,resources/installer.rc,resources/installer.manifest,src/{main.rs,payload.rs,cli.rs,win_integration.rs,ui.rs}}`
- `scripts/{build_icons.py,build_installer.py}` — ICO generator and full release staging + PE-trailer installer bundler
- `tests/python/{conftest.py,test_workspace_assets.py,test_core_logic.py,test_runner_and_metadata.py,test_ui_smoke.py,test_visual_qa_playwright.py,test_installer_e2e.py}`

---

### Task 1: Asset Migration, Electron Cleanup & Cargo Workspace Bootstrap

**Files:**
- Create: `Cargo.toml`, `scripts/build_icons.py`, `crates/upscayl-core/Cargo.toml`, `crates/upscayl-core/src/lib.rs`, `crates/upscayl-ui/Cargo.toml`, `crates/upscayl-ui/src/main.rs`, `crates/upscayl-installer/Cargo.toml`, `crates/upscayl-installer/src/main.rs`
- Test: `tests/python/test_workspace_assets.py`
- Migrate to `assets/`: `renderer/fonts/poppins/*.ttf`, `renderer/public/model-comparison/*`, `build/icon.png`, `resources/icons/{128x128,512x512}.png`
- Delete legacy Electron/Next/non-Windows files: `electron/`, `renderer/`, `common/`, `apis/`, `flatpak/`, `resources/linux/`, `resources/mac/`, `package.json`, `package-lock.json`, `next.config.js`, `tailwind.config.js`, `postcss.config.js`, `tsconfig.json`, `components.json`, `mac-dev.json`, `mas.json`, `mas-dev.json`, `notarize.js`, `news.md`, `upscayl.mp4`, `scripts/generate-schema.js`, `scripts/validate-schema.js`, `scripts/test.py`, `scripts/baboon.png`, `scripts/baboon_upscaled.png`

**Interfaces:**
- Produces: Workspace members `upscayl-core`, `upscayl-ui`, `upscayl-installer`; valid `assets/icons/upscayl.ico`, `assets/fonts/poppins/*.ttf`, `assets/model-comparison/*`.

- [ ] **Step 1: Write the failing Python test for migrated assets, removed Electron files, and Cargo workspace**

```python
# tests/python/test_workspace_assets.py
from pathlib import Path
import tomllib

ROOT = Path(__file__).resolve().parents[2]

def test_assets_and_binaries_present():
    assert (ROOT / "resources" / "win" / "bin" / "upscayl-bin.exe").is_file()
    assert (ROOT / "resources" / "win" / "bin" / "vcomp140.dll").is_file()
    assert (ROOT / "assets" / "icons" / "upscayl.ico").is_file()
    assert len(list((ROOT / "assets" / "fonts" / "poppins").glob("*.ttf"))) >= 6
    models = [
        "upscayl-standard-4x", "upscayl-lite-4x", "high-fidelity-4x",
        "remacri-4x", "ultramix-balanced-4x", "ultrasharp-4x", "digital-art-4x",
    ]
    for m in models:
        assert (ROOT / "resources" / "models" / f"{m}.bin").is_file()
        assert (ROOT / "resources" / "models" / f"{m}.param").is_file()
        assert (ROOT / "assets" / "model-comparison" / m / "before.webp").is_file()
        assert (ROOT / "assets" / "model-comparison" / m / "after.webp").is_file()

def test_electron_removed_and_cargo_workspace_valid():
    for legacy in ["electron", "renderer", "common", "package.json", "next.config.js"]:
        assert not (ROOT / legacy).exists(), f"Legacy path still exists: {legacy}"
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    assert set(cargo["workspace"]["members"]) == {
        "crates/upscayl-core",
        "crates/upscayl-ui",
        "crates/upscayl-installer",
    }
```

- [ ] **Step 2: Check syntax of the test file**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_workspace_assets.py`
Expected: `[OK] Python syntax valid`

- [ ] **Step 3: Run test to verify it fails**

Run: `python -m pytest tests/python/test_workspace_assets.py -v`
Expected: FAIL (`AssertionError` because `assets/` and `Cargo.toml` do not exist yet and `electron/` still exists).

- [ ] **Step 4: Migrate assets, build `upscayl.ico`, remove Electron files, and create Cargo workspace**

1. Copy `renderer/fonts/poppins/*` -> `assets/fonts/poppins/`, `renderer/public/model-comparison/*` -> `assets/model-comparison/`, `resources/icons/128x128.png` -> `assets/icons/icon-128.png`, `resources/icons/512x512.png` -> `assets/icons/icon-512.png`.
2. Write `scripts/build_icons.py` (pure Python wrapping PNG payloads inside a valid multi-size Windows `.ico` container containing `128x128` PNG & `256x256`/`512x512` PNG header entries—wait: Windows Vista+ supports PNG-compressed 256x256/128x128 icons inside `.ico`; let's generate standard PNG-encoded `.ico` from `icon-128.png` and resized/raw PNG or `image` crate in build script!) — actually, a 30-line `scripts/build_icons.py` using `icon-128.png` (128x128) + Rust `image` crate (`upscayl-ui` dev/build or `scripts/build_icons.py` writing a 128x128 PNG-in-ICO entry + 48x48/32x32 BMP/PNG) works reliably with `rc.exe`. Even better: use `rc.exe` + `image` crate in a small helper or write a valid 128x128 PNG-in-ICO in `scripts/build_icons.py` and verify `rc.exe` compiles it cleanly!
3. Check `check_syntax.py scripts/build_icons.py`, run `python scripts/build_icons.py`.
4. Delete legacy Electron/Next/non-Windows files listed above.
5. Create `Cargo.toml` with workspace dependencies:
   - `gpui = { git = "https://github.com/zed-industries/zed", branch = "main", default-features = false }`
   - `gpui_platform = { git = "https://github.com/zed-industries/zed", branch = "main", default-features = false }`
   - `serde`, `serde_json`, `anyhow`, `thiserror`, `flume`, `image`, `img-parts`, `zstd`, `tar`, `sysinfo`, `winreg`, `embed-resource`, `windows` (with Shell/Win32/Dwm/Clipboard/Dialog features).
6. Create minimal skeleton crates (`upscayl-core`, `upscayl-ui`, `upscayl-installer`) and run `cargo check --workspace` to fetch Zed GPUI and confirm clean Windows compilation.

- [ ] **Step 5: Check syntax and run Cargo + Python tests**

Run:
`python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py scripts/build_icons.py tests/python/test_workspace_assets.py`
`cargo check --workspace`
`python -m pytest tests/python/test_workspace_assets.py -v`
Expected: `All syntax checks PASSED`, `cargo check` exits 0, `2 passed`.

---

### Task 2: `upscayl-core` Domain Models, CLI Args, Paths, Settings, i18n & System Info

**Files:**
- Create: `crates/upscayl-core/src/{models.rs,paths.rs,args.rs,settings.rs,i18n.rs,sysinfo.rs,bin/upscayl_core_cli.rs}`
- Modify: `crates/upscayl-core/Cargo.toml`, `crates/upscayl-core/src/lib.rs`
- Test: `tests/python/test_core_logic.py`

**Interfaces:**
- Produces:
  - `pub struct RuntimePaths { pub bin_path: PathBuf, pub models_dir: PathBuf, pub is_installed: bool }`
  - `pub fn resolve_runtime_paths() -> Result<RuntimePaths>`
  - `pub fn infer_model_scale(model: &str) -> u8`
  - `pub fn scan_custom_models(dir: &Path) -> Result<Vec<String>>`
  - `pub fn build_output_file_path(image_path: &Path, output_dir: &Path, model: &str, scale: u8, custom_width: Option<u32>, format: SaveFormat) -> PathBuf`
  - `pub fn build_batch_output_dir(output_dir: &Path, model: &str, scale: u8, custom_width: Option<u32>, format: SaveFormat) -> PathBuf`
  - `pub fn build_single_args(job: &SingleJobConfig, models_dir: &Path, out_file: &Path) -> Vec<String>`
  - `pub fn build_double_pass1_args(job: &DoubleJobConfig, models_dir: &Path, out_file: &Path) -> Vec<String>`
  - `pub fn build_double_pass2_args(job: &DoubleJobConfig, models_dir: &Path, out_file: &Path) -> Vec<String>`
  - `pub fn build_batch_args(job: &BatchJobConfig, models_dir: &Path, out_dir: &Path) -> Vec<String>`
  - `pub struct AppSettings` (load/save/reset in `%APPDATA%\Upscayl\settings.json`)
  - `pub fn tr(lang: Language, key: &str) -> &'static str`
  - `pub fn collect_system_info() -> SystemSpecs`
  - Binary `upscayl-core-cli` (`--dump-args`, `--scan-models`, `--check-i18n`, `--sysinfo`)

- [ ] **Step 1: Write failing Rust unit tests and Python `pytest` test (`tests/python/test_core_logic.py`)**

```python
# tests/python/test_core_logic.py
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CLI = ROOT / "target" / "debug" / "upscayl-core-cli.exe"

def test_core_cli_single_double_batch_args_and_i18n(tmp_path):
    res = subprocess.run(
        [
            str(CLI), "--dump-args",
            "--mode", "double",
            "--input", str(ROOT / "to_upscale.jpeg"),
            "--output-dir", str(tmp_path),
            "--model", "upscayl-standard-4x",
            "--scale", "4",
            "--format", "png",
            "--compression", "20",
            "--tile-size", "128",
            "--tta",
        ],
        capture_output=True, text=True, check=True,
    )
    data = json.loads(res.stdout)
    # Pass 1 omits -w, -c, -x; Pass 2 takes outFile -> outFile with -c and -x
    assert "-c" not in data["pass1"] and "-x" not in data["pass1"]
    assert "-c" in data["pass2"] and "-x" in data["pass2"]
    assert data["out_file"].endswith("to_upscale_upscayl_4x_upscayl-standard-4x.png")

    i18n = subprocess.run([str(CLI), "--check-i18n"], capture_output=True, text=True, check=True)
    i18n_data = json.loads(i18n.stdout)
    assert i18n_data["en_count"] == i18n_data["id_count"] and i18n_data["en_count"] >= 45
```

- [ ] **Step 2: Check syntax of Python test**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_core_logic.py`
Expected: `[OK] Python syntax valid`

- [ ] **Step 3: Run test to verify it fails**

Run: `python -m pytest tests/python/test_core_logic.py -v`
Expected: FAIL (`FileNotFoundError` because `upscayl-core-cli.exe` is not yet built).

- [ ] **Step 4: Implement `upscayl-core` domain modules, `upscayl-core-cli`, and Rust unit tests**

Implement `models.rs`, `paths.rs`, `args.rs`, `settings.rs`, `i18n.rs`, `sysinfo.rs`, and `src/bin/upscayl_core_cli.rs` matching all signatures above and exact parity with `electron/utils/get-arguments.ts` and `common/check-model-scale.ts`. Include unit tests inside each module (`#[cfg(test)]`).

- [ ] **Step 5: Check syntax, run Rust unit tests, build CLI, and run Python tests**

Run:
`python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_core_logic.py`
`cargo test -p upscayl-core`
`cargo build -p upscayl-core --bin upscayl-core-cli`
`python -m pytest tests/python/test_core_logic.py -v`
Expected: All syntax checks pass, `cargo test` passes, `pytest` passes.

---

### Task 3: `upscayl-core` Async Process Runner, Cancellation & EXIF/ICC/XMP Metadata Copier

**Files:**
- Create: `crates/upscayl-core/src/{runner.rs,metadata.rs}`
- Modify: `crates/upscayl-core/src/lib.rs`, `crates/upscayl-core/src/bin/upscayl_core_cli.rs`
- Test: `tests/python/test_runner_and_metadata.py`

**Interfaces:**
- Consumes: `RuntimePaths`, `args::*` from Task 2
- Produces:
  - `pub enum UpscaleEvent { Started, Progress(f32), Phase(String), BatchFileDone, Warning(String), MetadataWarning(String), Done(PathBuf), Error(String), Cancelled }`
  - `pub struct UpscaylRunner` (`start_single`, `start_double`, `start_batch`, `stop`, `is_running`, `Drop` kills child)
  - `pub fn copy_image_metadata(src: &Path, dst: &Path) -> Result<()>`
  - `upscayl-core-cli` subcommand `--run-single` (runs real `upscayl-bin.exe` + optional `--copy-metadata` and streams JSON events)

- [ ] **Step 1: Write failing Python test (`tests/python/test_runner_and_metadata.py`) and Rust unit tests**

Use pure-Python PNG/JPEG header parser (`struct`) to verify upscaled image dimensions (`width == orig_w * 4`, `height == orig_h * 4` on `to_upscale.jpeg` with `upscayl-lite-4x` for fast execution), JPEG `APP1` EXIF preservation when `--copy-metadata` is set, and skip-when-exists behavior when `--overwrite` is false.

- [ ] **Step 2: Check syntax of Python test**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_runner_and_metadata.py`
Expected: `[OK] Python syntax valid`

- [ ] **Step 3: Run test to verify it fails**

Run: `python -m pytest tests/python/test_runner_and_metadata.py -v`
Expected: FAIL (`--run-single` not implemented yet).

- [ ] **Step 4: Implement `runner.rs` and `metadata.rs` (`img-parts` EXIF/ICC/XMP copy)**

- Spawn `upscayl-bin.exe` with `creation_flags(0x08000000)` (`CREATE_NO_WINDOW`).
- Parse `stderr` incrementally (handling `\r` and `\n` progress lines like `12.50%`, `"Resizing"`, `"converting"`, `"Successful"`, `"Invalid GPU"`, `"tile size"`, `"failed"`, `"Error"`).
- Implement `copy_image_metadata(src, dst)` using `img_parts::DynImage`: read source EXIF/ICC/XMP bytes and inject into destination `Png`, `Jpeg`, or `WebP` container cleanly.
- Add Rust unit tests for progress line parsing and synthetic PNG/JPEG EXIF copy round-trip.

- [ ] **Step 5: Check syntax, run Rust unit tests, rebuild CLI, and run Python integration test**

Run:
`python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_runner_and_metadata.py`
`cargo test -p upscayl-core`
`cargo build -p upscayl-core --bin upscayl-core-cli`
`python -m pytest tests/python/test_runner_and_metadata.py -v`
Expected: Syntax valid, all Rust tests pass, real `upscayl-bin.exe` upscale of `to_upscale.jpeg` produces 4x PNG/JPG with copied EXIF!

---

### Task 4: `upscayl-ui` Foundation, Assets, Studio Theme, Window & State Store

**Files:**
- Create: `crates/upscayl-ui/build.rs`, `crates/upscayl-ui/resources/{app.rc,app.manifest}`, `crates/upscayl-ui/src/{assets.rs,theme.rs,state.rs,components/mod.rs,components/widgets.rs}`
- Modify: `crates/upscayl-ui/Cargo.toml`, `crates/upscayl-ui/src/main.rs`
- Test: `tests/python/test_ui_smoke.py`

**Interfaces:**
- Consumes: `upscayl-core::{AppSettings, UpscaylRunner, UpscaleEvent, SystemSpecs, Language}`
- Produces:
  - `EmbeddedAssets` implementing GPUI `AssetSource` (serves `fonts/poppins/*`, `icons/*`, `model-comparison/*`)
  - `StudioTheme` (`ThemeColors` for Dark Midnight Studio and Crisp Light)
  - `UpscaylState` GPUI `Entity` managing active inputs, runner channel receiver, logs, stats, toasts, and `Settings` persistence
  - Studio primitives: `studio_button`, `studio_toggle`, `studio_slider`, `studio_badge`, `StudioTextInput` (implementing GPUI `EntityInputHandler`), `toast_banner`
  - CLI smoke-test mode `--smoke-test` (initializes GPUI `Application` + opens window + registers fonts + exits cleanly with code 0 after first frame render for automated headless/CI verification)

- [ ] **Step 1: Write failing Python smoke test (`tests/python/test_ui_smoke.py`)**

Tests launching `target/release/upscayl.exe --smoke-test` (or debug build) verifying exit code 0 within 10s, zero stderr panics, and verifying `upscayl.exe` links cleanly as a 64-bit Windows GUI subsystem binary without console popups.

- [ ] **Step 2: Check syntax of Python smoke test**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_ui_smoke.py`
Expected: `[OK] Python syntax valid`

- [ ] **Step 3: Run test to verify it fails**

Run: `python -m pytest tests/python/test_ui_smoke.py -v`
Expected: FAIL (`upscayl.exe` not built / `--smoke-test` unsupported).

- [ ] **Step 4: Implement `build.rs`, Windows manifest/icon resource, `assets.rs`, `theme.rs`, `state.rs`, `components/widgets.rs`, and `main.rs` shell**

- Configure `#![windows_subsystem = "windows"]` in release mode (or handle `--smoke-test` stdout cleanly), embed `assets/icons/upscayl.ico`, register embedded Poppins fonts via `cx.text_system().add_fonts(...)`, apply `DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE)` on the HWND, and wire `UpscaylState`.
- Implement unit tests for `StudioTheme` contrast tokens and `StudioTextInput` cursor/editing logic.

- [ ] **Step 5: Check syntax, run Rust tests, build `upscayl-ui`, and run smoke test**

Run:
`python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_ui_smoke.py`
`cargo test -p upscayl-ui`
`cargo build -p upscayl-ui`
`python -m pytest tests/python/test_ui_smoke.py -v`
Expected: Syntax valid, Rust tests pass, GPUI window opens & renders first frame cleanly, `pytest` passes.

---

### Task 5: `upscayl-ui` Studio Sidebar, Model Picker Modal, Settings View, Drag & Drop & Clipboard

**Files:**
- Create: `crates/upscayl-ui/src/{clipboard.rs,notifications.rs,views/mod.rs,views/header.rs,views/sidebar.rs,views/model_picker.rs,views/settings_view.rs}`
- Modify: `crates/upscayl-ui/src/main.rs`, `crates/upscayl-ui/src/state.rs`

**Interfaces:**
- Consumes: `UpscaylState`, `StudioTheme`, `EmbeddedAssets`, `upscayl-core`
- Produces:
  - `HeaderBar` (Mode switch `Single | Batch`, Compare switch `Slider | Lens`, Sidebar toggle, Settings/Logs toggle)
  - `ControlSidebar` (4-step workflow: File/Folder picker via `cx.prompt_for_paths`, Model Picker trigger, Double Upscayl checkbox, Scale `1x-16x` slider, Output Folder picker, Start CTA)
  - `ModelPickerModal` (7 built-in models with Before/After `.webp` previews + zoom preview overlay + Custom Models section)
  - `SettingsView` (Format `PNG/JPG/WEBP`, Compression `0-100`, Custom Width, GPU ID, Tile Size, Custom Models folder, TTA, Overwrite, Save Output Folder, Copy Metadata + JPG warning dialog, Notifications toggle, Theme Dark/Light, Language EN/ID, Reset, Live Logs + Copy to clipboard, Stats, System Info)
  - Drag & Drop handler (`on_drop::<ExternalPaths>`) and `Ctrl+V` action reading `cx.read_from_clipboard()` (`ClipboardEntry::Image` & `ClipboardEntry::ExternalPaths`)

- [ ] **Step 1: Write failing Rust unit tests for clipboard format extraction, image extension validation, and state step validation**

Verify valid image extensions (`png`, `jpg`, `jpeg`, `jfif`, `webp`), batch vs single mode toggling, resolution preview computation (`w*scale`, `w*scale*scale` for double upscale, custom width proportional height), and copy-metadata JPG recommendation trigger.

- [ ] **Step 2: Run Rust unit tests to confirm RED**

Run: `cargo test -p upscayl-ui`
Expected: FAIL (new helper/state functions not yet implemented).

- [ ] **Step 3: Implement `header.rs`, `sidebar.rs`, `model_picker.rs`, `settings_view.rs`, `clipboard.rs`, and `notifications.rs`**

Wire all actions, native Windows file/folder dialogs (`PathPromptOptions`), clipboard image saving (`temp` PNG into output dir), clipboard copy for logs (`cx.write_to_clipboard`), and Windows Shell `open_folder` (`explorer.exe`).

- [ ] **Step 4: Run `cargo test -p upscayl-ui` and verify `--smoke-test` still passes**

Run:
`cargo test -p upscayl-ui`
`cargo build -p upscayl-ui`
`python -m pytest tests/python/test_ui_smoke.py -v`
Expected: All unit tests and smoke test pass.

---

### Task 6: `upscayl-ui` GPU Comparison Canvas (Slider, 4x Lens, Zoom/Pan, Progress Overlay)

**Files:**
- Create: `crates/upscayl-ui/src/views/{workspace.rs,compare_canvas.rs}`
- Modify: `crates/upscayl-ui/src/views/mod.rs`, `crates/upscayl-ui/src/main.rs`
- Test: `tests/python/test_visual_qa_playwright.py`

**Interfaces:**
- Consumes: `UpscaylState`, `RenderImage` decoded images (`original`, `upscaled`), `ViewMode` (`Slider` | `Lens`)
- Produces:
  - Pure math module `compare_math`: `compute_contain_rect`, `compute_split_x`, `compute_lens_source_region`, `clamp_zoom_and_pan`
  - `WorkspaceView` rendering: Dropzone card, Pre-upscale Image preview, Batch idle/done views (`Open Upscayled Folder`), Progress Overlay (`Pass 1/2` / batch count / `Stop`), and `CompareCanvas` (GPUI `canvas` + `paint_image` + `with_content_mask` split slider + wheel zoom + drag pan + 4x Lens dual loupe)

- [ ] **Step 1: Write failing Rust math unit tests and Python Playwright QA test (`tests/python/test_visual_qa_playwright.py`)**

`test_visual_qa_playwright.py`:
- Starts a local Python HTTP server serving an interactive HTML QA dashboard displaying the real upscaled image vs `to_upscale.jpeg`, all 7 `assets/model-comparison/{id}/{before,after}.webp` images, and JSON outputs from `upscayl-core-cli`.
- Uses **Python Playwright** (`sync_playwright`) to open the QA page, verify `naturalWidth > 0` for every image, test an interactive slider & model selector in the QA dashboard, check `upscaled` width == `4 * original` width, assert zero console/page errors, and save Playwright screenshots into `target/qa_screenshots/`.

- [ ] **Step 2: Check syntax of Python Playwright test**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_visual_qa_playwright.py`
Expected: `[OK] Python syntax valid`

- [ ] **Step 3: Run Rust & Python Playwright tests to verify RED**

Run:
`cargo test -p upscayl-ui`
`python -m pytest tests/python/test_visual_qa_playwright.py -v`
Expected: FAIL (`compare_math` / QA report generator not yet implemented).

- [ ] **Step 4: Implement `workspace.rs`, `compare_canvas.rs`, and QA report integration**

Implement `compare_math` + GPU-accelerated `CompareCanvas` (`Slider` + `Lens` + wheel zoom `1.0..10.0` + drag pan + reset view button) and wire into `MainWindow` root view.

- [ ] **Step 5: Check syntax, run Rust tests, release build `upscayl-ui`, and run Playwright test**

Run:
`python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_visual_qa_playwright.py`
`cargo test -p upscayl-ui`
`cargo build --release -p upscayl-ui`
`python -m pytest tests/python/test_visual_qa_playwright.py -v`
Expected: Release `upscayl.exe` compiles cleanly (including `fxc.exe` HLSL shader compilation), Rust tests pass, Playwright QA test passes!

---

### Task 7: `upscayl-installer` Native 64-bit Windows Setup `.exe` + Uninstaller + Bundler

**Files:**
- Create: `crates/upscayl-installer/build.rs`, `crates/upscayl-installer/resources/{installer.rc,installer.manifest}`, `crates/upscayl-installer/src/{payload.rs,cli.rs,win_integration.rs,ui.rs}`, `scripts/build_installer.py`
- Modify: `crates/upscayl-installer/Cargo.toml`, `crates/upscayl-installer/src/main.rs`
- Test: `tests/python/test_installer_e2e.py`

**Interfaces:**
- Produces:
  - `payload.rs`: reads PE trailer `[u64 len][b"UPSCAYL1"]` from `current_exe()` and streams `zstd` + `tar` extraction into target directory, reporting progress `(files_done, total_bytes)`.
  - `win_integration.rs`: `create_shortcut` (`IShellLinkW` + `IPersistFile`), `write_uninstall_registry` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Upscayl`), `remove_uninstall_registry`, `terminate_running_upscayl`, `schedule_self_delete`.
  - `cli.rs`: parses `/S`, `/D=<path>`, `/NO-SHORTCUTS`, `/UNINSTALL`, plus auto-uninstall detection when binary filename is `uninstall.exe`.
  - `ui.rs`: GPUI installer wizard (`640x440`) with path selection, Desktop/Start Menu shortcut toggles, extraction progress bar, and Launch Upscayl completion button.
  - `scripts/build_installer.py`: builds `upscayl.exe` (`--release`), stages runtime (`upscayl.exe`, `bin/upscayl-bin.exe`, `bin/vcomp140.dll`, `bin/vcomp140d.dll`, `models/*`, `assets/icons/upscayl.ico`), writes `upscayl-payload.tar.zst`, builds `upscayl-installer.exe` (`--release`), and writes `dist/Upscayl-2.15.0-Setup-x64.exe`.

- [ ] **Step 1: Write failing Rust payload round-trip tests and Python E2E installer test (`tests/python/test_installer_e2e.py`)**

`test_installer_e2e.py`:
- Verifies `dist/Upscayl-2.15.0-Setup-x64.exe` exists and is a 64-bit PE (`PE32+` `0x8664` machine header check in pure Python!).
- Runs `Upscayl-2.15.0-Setup-x64.exe /S /NO-SHORTCUTS /D=<tmp_install_dir>`.
- Verifies `<tmp_install_dir>\upscayl.exe`, `bin\upscayl-bin.exe`, `bin\vcomp140.dll`, `models\upscayl-standard-4x.bin`, `uninstall.exe` all exist.
- Runs `<tmp_install_dir>\upscayl.exe --smoke-test` and asserts exit code 0!
- Runs `<tmp_install_dir>\uninstall.exe /S` (with test-safe registry isolation or cleanup) and verifies files are removed cleanly.

- [ ] **Step 2: Check syntax of Python scripts & tests**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py tests/python/test_installer_e2e.py`
Expected: `[OK] Python syntax valid`

- [ ] **Step 3: Run test to verify it fails**

Run: `python -m pytest tests/python/test_installer_e2e.py -v`
Expected: FAIL (`dist/Upscayl-2.15.0-Setup-x64.exe` does not exist yet).

- [ ] **Step 4: Implement `upscayl-installer` modules and `scripts/build_installer.py`**

Implement `payload.rs`, `win_integration.rs`, `cli.rs`, `ui.rs`, `main.rs`, `build.rs`, and `scripts/build_installer.py`. Ensure `/S /D=<path>` writes registry cleanly and `/UNINSTALL` cleans up cleanly (support `--reg-key` or `UPSCAYL_TEST_UNINSTALL_REG` override during automated tests so user's real Windows Registry isn't polluted by test sandboxes!).

- [ ] **Step 5: Check syntax, run Rust tests, run `scripts/build_installer.py`, and run installer E2E test**

Run:
`python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py scripts/build_installer.py tests/python/test_installer_e2e.py`
`cargo test -p upscayl-installer`
`python scripts/build_installer.py`
`python -m pytest tests/python/test_installer_e2e.py -v`
Expected: Syntax clean, `dist/Upscayl-2.15.0-Setup-x64.exe` built and verified as 64-bit PE, silent install -> `upscayl.exe --smoke-test` -> silent uninstall all PASS!

---

### Task 8: Final Full-Stack Verification (Syntax Check + Rust Workspace + Pytest + Playwright & Playwright MCP)

**Files:**
- Modify/Verify: All `tests/python/*.py` and `scripts/*.py`

- [ ] **Step 1: Run mandatory syntax check across ALL Python scripts and tests**

Run: `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py scripts/build_icons.py scripts/build_installer.py tests/python/*.py`
Expected: `All syntax checks PASSED` (0 errors).

- [ ] **Step 2: Run full Rust workspace tests and release verification**

Run:
`cargo test --workspace`
`python -m pytest tests/python -v`
Expected: All Rust unit tests and all Python `pytest` + Playwright tests PASS with 0 skipped/relaxed assertions.

- [ ] **Step 3: Execute Playwright MCP / Browser Verification & Live Interactive Smoke Check**

- Use Playwright MCP (`playwright_navigate`, `playwright_click`, `playwright_screenshot`, `playwright_get_text`) against the QA verification dashboard generated by `tests/python/test_visual_qa_playwright.py` (or if Playwright MCP isn't mounted in the tool host, inspect via `chrome-devtools` MCP + Python Playwright and document exact scope).
- Launch `dist/Upscayl-2.15.0-Setup-x64.exe` briefly in non-silent smoke verification or verify the GPUI installer window + `upscayl.exe` window startup on Windows without errors.

---

## Self-Review Against Spec

- **Spec coverage:**
  - Single, Batch, Double Upscayl + Stop -> Tasks 2, 3, 5, 6
  - Model Picker (7 built-in w/ previews + custom models) -> Tasks 1, 2, 5
  - GPU Comparison Slider + 4x Lens + Zoom/Pan -> Task 6
  - Drag & Drop + `Ctrl+V` Clipboard -> Task 5
  - Pure-Rust EXIF/ICC/XMP metadata copy -> Task 3
  - Themes (Dark/Light), EN/ID i18n, Settings persistence, Logs, Stats, SysInfo -> Tasks 2, 4, 5
  - Legacy Electron/Next/non-Windows cleanup -> Task 1
  - 64-bit Windows Setup `.exe` + Uninstaller + `/S` flags -> Task 7
  - Python + Playwright + Playwright MCP + Syntax Check -> Tasks 1–8
- **Testing & Type consistency:** All cross-crate interfaces (`RuntimePaths`, `UpscaylRunner`, `UpscaleEvent`, `AppSettings`, `StudioTheme`, `PE trailer "UPSCAYL1"`) match across tasks.
