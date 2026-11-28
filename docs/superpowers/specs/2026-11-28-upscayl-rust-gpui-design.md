# Upscayl Desktop — Rust + GPUI Migration & 64-bit Windows Installer Design

**Date:** 2026-11-28
**Status:** Draft (Pending Builder Check & User Approval)
**Target Platform:** Windows 10/11 64-bit (`x86_64-pc-windows-msvc`)

---

## 1. Intent & Why

Upscayl currently ships as an Electron + Next.js desktop application (`electron/`, `renderer/`, `common/`, `package.json`), while the actual AI upscaling runs in a native 64-bit Windows C++/NCNN binary (`resources/win/bin/upscayl-bin.exe`). Because Electron embeds Chromium and Node.js solely to render the UI and spawn `upscayl-bin.exe`, the app suffers from slow startup, high memory overhead, sluggish image comparison interactions, and a cluttered DaisyUI web interface.

This project replaces the Electron + Next.js desktop layer with a native **Rust + GPUI** (`https://github.com/zed-industries/zed/tree/main/crates/gpui`) desktop application and packages it into a native **64-bit Windows `.exe` installer**, delivering near-instant startup, GPU-accelerated rendering via DirectX 11 / DirectWrite, and a clean studio-grade interface.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **100% Native Rust + GPUI Desktop App (`upscayl.exe`)**: Eliminate Electron, Node.js, Chromium, and Next.js completely from runtime and build pipelines.
- **Full Core Upscaling Parity**:
  - **Single Image**, **Batch Folder**, and **Double Upscayl** (2-pass pipeline) execution against `upscayl-bin.exe` with real-time progress parsing and clean process termination (`Stop` button & window close).
  - **Input Flexibility**: Native file/folder dialogs, Windows OS Drag & Drop (`IDropTarget`), and Clipboard paste (`Ctrl+V`) supporting both raw clipboard images (`CF_DIB`/`PNG`/`JPG`) and copied Explorer files (`CF_HDROP`).
  - **Model Management**: Built-in models (`resources/models/*`) with before/after preview thumbnails (`model-comparison/*.webp`) + zoom modal, plus Custom Models folder selection scanning `.param` and `.bin` model pairs.
  - **GPU-Accelerated Image Comparison**: Interactive **Before/After Split Slider** (with smooth zoom and pan) and **4x Magnifier Lens** rendered directly via GPUI's GPU canvas/image clipping APIs.
  - **Technical Settings & Persistence**: Output Scale (`1x–16x`), Custom Output Width, Output Format (`PNG`, `JPG`, `WEBP`), Compression (`0–100`), GPU ID, Tile Size, TTA Mode, Overwrite Toggle, Remember Output Folder, Copy Basic Metadata (EXIF/ICC/XMP via pure Rust `img-parts`), Notification toggle, Language switcher (**English** & **Indonesian**), Theme switcher (**Midnight Studio Dark** & **Crisp Light**), persistent JSON settings (`%APPDATA%\Upscayl\settings.json`), Live Logs drawer + Copy Logs, Session Stats, and System Info.
- **Clean Studio UI Redesign**: Replace DaisyUI's heavy/dated card styling with a streamlined 2-zone studio layout inspired by Zed and pro photo editors (minimal top header bar, focused left control panel, full-bleed GPU canvas on the right, translucent progress overlay).
- **Native 64-bit Windows `.exe` Installer (`dist/Upscayl-2.15.0-Setup-x64.exe`)**:
  - Self-contained 64-bit Rust GUI installer with `zstd`-compressed embedded payload (`upscayl.exe`, `upscayl-bin.exe`, `vcomp140.dll`, `vcomp140d.dll`, `resources/models/*`, `assets/icons/upscayl.ico`).
  - Install directory selection (default `%LOCALAPPDATA%\Programs\Upscayl` for frictionless per-user install, with optional custom path), Start Menu & Desktop shortcut creation, Windows *Apps & Features* (`Uninstall`) registry entry, dedicated `uninstall.exe`, and headless `/S` silent install + `/UNINSTALL` CLI flags for automated verification.

### Non-Goals
- Linux (`.AppImage`/`.deb`/`.rpm`/Flatpak) or macOS (`.dmg`/MAS) packaging.
- Rewriting Real-ESRGAN / NCNN Vulkan inference kernels in Rust (`upscayl-bin.exe` remains the inference engine).
- Replicating Electron/web-era bloat: Upscayl Cloud waitlist (Firebase), PostHog telemetry, GitHub News feed modal, onboarding `.mp4` video modal, Electron auto-updater, and 30 DaisyUI color themes.
- Bundling Perl/Node `exiftool-vendored` (~30+ MB) for exotic proprietary RAW tags; pure-Rust container chunk preservation (`img-parts`) handles standard PNG/JPEG/WebP EXIF/ICC/XMP metadata.

### Anti-Goals
- Using WebView2, Tauri, CEF, or any embedded browser runtime inside the main app or installer.
- Relying on missing external installer compilers (`makensis`, `iscc`, `wix` are not installed on the build host) or legacy `iexpress.exe` XP-style wizards.
- Leaving orphaned `upscayl-bin.exe` processes running when the user clicks Stop or closes the window.
- Broken relative asset paths when launched from an installed `Program Files` / `%LOCALAPPDATA%` directory versus `cargo run`.

---

## 3. Environment & Technical Constraints

Verified on the target Windows build machine:
- **Compiler & Toolchain**: `rustc 1.100.0` (`stable-x86_64-pc-windows-msvc`), MSVC `cl.exe` (`14.44.35207`), Windows SDK `10.0.26100.0` (`fxc.exe` for GPUI release HLSL shader compilation, `rc.exe`, `mt.exe`).
- **GPUI Dependency Source**: Direct Cargo git dependency on `https://github.com/zed-industries/zed` (`crates/gpui` + `crates/gpui_platform`), matching Zed's `rust-toolchain.toml` (`1.100.0`) and utilizing the refactored `gpui_windows` DirectX 11 + DirectComposition + DirectWrite backend (`Cargo.lock` pins exact revision for reproducible builds).
- **Existing Assets Retained**:
  - `resources/win/bin/upscayl-bin.exe`, `vcomp140.dll`, `vcomp140d.dll`
  - `resources/models/*.bin` & `*.param` (the 7 built-in models packaged by Upscayl's `extraFiles`; *Builder call*: keep only `resources/models/` in the Windows installer payload just like the original build config, while removing non-Windows `resources/linux` and `resources/mac` binaries and leaving root `models/` unbundled or as optional custom-model samples)
  - `renderer/fonts/poppins/*.ttf` -> relocated to `assets/fonts/poppins/`
  - `renderer/public/model-comparison/*` -> relocated to `assets/model-comparison/`
  - `build/icon.png`, `resources/icons/128x128.png`, `resources/icons/512x512.png` -> relocated to `assets/icons/` (and `.ico` generated for Windows EXE icon resource).
- **Electron Removal**: Once assets are migrated to `assets/`, legacy Electron/Next.js files (`electron/`, `renderer/`, `common/`, `apis/`, `flatpak/`, `scripts/validate-schema.js`, `package.json`, `package-lock.json`, `next.config.js`, `tailwind.config.js`, `postcss.config.js`, `tsconfig.json`, `components.json`, `mac-dev.json`, `mas*.json`, `notarize.js`, `news.md`, `upscayl.mp4`) are removed from the workspace. (*Builder call*: also remove `resources/linux` and `resources/mac` since target is strictly Windows 64-bit.)

---

## 4. Approaches Considered

1. **Approach 1 (Selected): Cargo Workspace + GPUI `main` (`zed-industries/zed`) + Custom Studio UI + Native Rust/GPUI Installer `.exe`**
   - *Pros:* Exact match for `zed-industries/zed/tree/main/crates/gpui`, latest `gpui_windows` fixes (DPI, DirectX 11, clipboard image/file reading, `IDropTarget`), zero browser overhead, bespoke GPU image comparison canvas, self-contained Rust `.exe` installer without external tools.
   - *Cons:* Initial `cargo fetch` clones Zed's git repo; UI controls (sliders, toggles, modals, tabs) are authored directly with GPUI elements.
2. **Approach 2: `gpui` v0.2.2 + `gpui-kit` (crates.io) + Inno Setup/NSIS via `winget`**
   - *Rejected:* `0.2.2` lags behind Zed `main` on Windows platform fixes and requires installing external non-Rust installer tooling.
3. **Approach 3: Side-by-side Rust app keeping Electron + `7z` SFX archive**
   - *Rejected:* Violates replacing Electron and `7z` SFX lacks proper Windows installer UX, shortcuts, and uninstaller integration.

---

## 5. Architecture & Component Design

### 5.1 Cargo Workspace Structure

```text
upscayl-main/
├── Cargo.toml                      # Workspace root (members: upscayl-core, upscayl-ui, upscayl-installer)
├── Cargo.lock                      # Pinned dependencies including zed crates/gpui revision
├── assets/
│   ├── fonts/poppins/              # Poppins TTF font family embedded via rust-embed / include_bytes!
│   ├── icons/                      # upscayl.ico + 128x128 / 512x512 PNG
│   └── model-comparison/           # Built-in 7 model before/after .webp comparison pairs
├── resources/
│   ├── win/bin/                    # upscayl-bin.exe, vcomp140.dll, vcomp140d.dll
│   └── models/                     # Default 7 NCNN .bin/.param models (plus optional models/)
├── crates/
│   ├── upscayl-core/               # Pure Rust domain logic, settings, i18n, process runner, metadata
│   ├── upscayl-ui/                 # Binary `upscayl.exe` (GPUI desktop app)
│   └── upscayl-installer/          # Binary `Upscayl-2.15.0-Setup-x64.exe` (also acts as `uninstall.exe`)
├── scripts/
│   └── build_installer.py          # Python release staging, zstd payload compression & exe bundler
└── tests/
    └── python/                     # Mandatory Python + pytest + Playwright/MCP verification suite
```

### 5.2 `crates/upscayl-core` Responsibilities
1. **Model & Resource Discovery (`paths.rs`, `models.rs`)**:
   - `resolve_runtime_paths()` checks executable directory (`<exe_dir>\bin\upscayl-bin.exe`, `<exe_dir>\models`) first for installed runs, and falls back to workspace `resources/win/bin` & `resources/models` during `cargo run` dev execution.
   - `BUILT_IN_MODELS`: exact list of 7 built-in models (`upscayl-standard-4x`, `upscayl-lite-4x`, `high-fidelity-4x`, `remacri-4x`, `ultramix-balanced-4x`, `ultrasharp-4x`, `digital-art-4x`), plus `infer_model_scale(model_name)` (`x2`/`2x` -> `2`, `x3`/`3x` -> `3`, else `4`).
   - `scan_custom_models(folder)`: validates custom models directory (requiring `.param` and `.bin` files; warns cleanly if missing or invalid).
2. **CLI Argument Builder (`args.rs`)**:
   - Exact parity with `electron/utils/get-arguments.ts`:
     - **Single Image**: `-i <input> -o <outFile> [-s <scale>] -m <modelsPath> -n <model> [-g <gpuId>] -f <fmt> [-w <width>] -c <comp> [-t <tile>] [-x]` (omits `-s` if `model_scale == scale` or `use_custom_width` is active).
     - **Double Upscayl Pass 1**: omits `-w`, `-c`, `-x` and outputs to `outFile`.
     - **Double Upscayl Pass 2**: takes `outFile` as both `-i` and `-o`, applying `-w`, `-c`, `-x`.
     - **Batch Folder**: `-i <inputDir> -o <outputSubdir>` where `outputSubdir` = `upscayl_<fmt>_<model>_<customWidthpx|scalex>`.
   - Output file naming: `<output_dir>\<stem>_upscayl_<customWidthpx|scalex>_<model>.<ext>`. Validates Windows path length (`>= 255` warns/errors cleanly). Skips execution and returns cached output immediately if `outFile.exists() && !overwrite`.
3. **Process Runner & Progress Parser (`runner.rs`)**:
   - Spawns `upscayl-bin.exe` with `CREATE_NO_WINDOW` (`0x08000000`) on Windows so no console window flashes.
   - Streams `stderr` lines/chunks over an async channel (`flume` / `tokio` / `smol`), parsing percentage tokens (`XX.XX%`), `"Resizing"` / `"converting"` phases, `"Successful"` batch counters, and error patterns (`"Invalid GPU"`, `"write"`, `"read"`, `"tile size"`, `"failed"`, `"Error"`).
   - Tracks active child handle in a `Mutex<Option<Child>>` so clicking **Stop** or closing the GPUI window immediately terminates `upscayl-bin.exe` and prevents stale completion events.
4. **Metadata Copier (`metadata.rs`)**:
   - Uses pure-Rust `img-parts` (`DynImage`) to copy `Exif` / `IccProfile` / `Xmp` segments/chunks from the original PNG/JPG/WEBP into the upscaled output when `copy_metadata` is enabled. Non-fatal errors emit a `MetadataWarning` event without discarding the upscaled image.
5. **Settings, Stats & Localization (`settings.rs`, `i18n.rs`, `sysinfo.rs`)**:
   - Persists JSON config in `%APPDATA%\Upscayl\settings.json` (with Reset to Defaults support).
   - Provides clean EN & ID translation dictionaries (ported from `renderer/locales/en.json` and `id.json`, omitting Cloud/News strings).
   - Collects CPU/RAM/OS + DXGI GPU adapter names (`windows` DXGI enumeration or `sysinfo`) for the System Info card and GPU ID hint.
   - Also exposes a lightweight diagnostic binary/flag (`upscayl --check-core ...` or `upscayl-core` test binary) for deterministic automated testing by Python `pytest`.

### 5.3 `crates/upscayl-ui` (GPUI Desktop Application)
- **Window & Branding**:
  - Frameless/custom Windows titlebar or clean native Windows dark-titlebar integration (`DwmSetWindowAttribute` dark mode + custom window controls/drag area), minimum window size `1024x680`, embedded Windows `.ico` icon via `winres`/`embed-resource` in `build.rs`.
  - Embedded `Poppins` fonts registered into GPUI's `TextSystem` on startup.
- **Studio Theme System (`theme.rs`)**:
  - Two refined themes (user-selectable in Settings):
    - **Midnight Studio (Default)**: Deep obsidian canvas (`#090D16`), elevated sidebar (`#111827`), crisp slate surfaces (`#1E293B`), subtle 1px hairlines (`#283548`), indigo-violet accent (`#6366F1` -> `#4F46E5`), high-contrast typography (`#F8FAFC` / `#94A3B8`).
    - **Crisp Light**: Clean studio light neutral (`#F8FAFC` canvas, `#FFFFFF` sidebar, `#E2E8F0` borders, `#4F46E5` accent, `#0F172A` text).
- **Layout & Views**:
  1. **Top Header Bar**: App mark + `Upscayl 2.15`, segmented mode switch (`Single Image` | `Batch Folder`), active view toggle (`Slider` | `Lens`), Sidebar collapse button, and `Settings / Logs` drawer/tab switch.
  2. **Left Control Sidebar (~320px, collapsible)**:
     - **Tab 1 — Upscale Workflow**:
       - *Step 1 (Input)*: Drop/Select Image or Folder button + active filename & resolution badge (`1920×1080 → 7680×4320`).
       - *Step 2 (AI Model)*: Model selector card opening **Model Picker Modal** (7 built-in models with Before/After `.webp` preview cards + fullscreen zoom dialog, plus Custom Models section), **Double Upscayl** checkbox (disabled in Batch mode), and **Scale (`1x–16x`)** slider/stepper (shows warning badge at `>= 6x`, disabled when Custom Width is enabled).
       - *Step 3 (Output)*: Current output folder path pill + `Set Output Folder` button.
       - *Step 4 (Run)*: Prominent accent CTA button (`Upscayl` / disabled+progress state while running).
     - **Tab 2 — Settings & Diagnostics**:
       - Output Format (`PNG` / `JPG` / `WEBP`), Compression slider, Custom Width toggle + numeric input, GPU ID input, Tile Size input, Custom Models Folder picker, TTA Mode, Overwrite, Save Output Folder, Copy Metadata (with JPG recommendation prompt), Notifications toggle, Theme (`Dark` / `Light`), Language (`EN` / `ID`), Reset Settings, Copyable Live Log viewer, Session Stats, and System Info.
  3. **Right GPU Preview Workspace**:
     - **Empty State**: Clean dropzone card supporting Drag & Drop, Double-Click to browse, and `Ctrl+V` paste hint.
     - **Single Image Loaded (Before Upscale)**: GPU-fitted `img()` preview displaying natural dimensions.
     - **Upscale Completed — Slider Mode (`compare_view.rs`)**: Custom GPUI `canvas` + `paint_image` + `with_content_mask` splitting Original (left) and Upscaled (right) along a draggable vertical divider handle, supporting scroll-wheel zoom (`100%–1000%`), drag-to-pan when zoomed, and corner `Original` / `Upscayled` pills.
     - **Upscale Completed — Lens Mode (`compare_view.rs`)**: Shows full image with a crosshair cursor, square target reticle, and a crisp 2-pane floating 4x Magnifier (`Original` vs `Upscayl AI`) rendered at native GPU frame rate.
     - **Batch Mode State**: Selected folder card while idle; completion summary + `Open Output Folder` (`ShellExecuteW` / `explorer.exe`) button when finished.
     - **Progress Overlay**: Frosted dark backdrop over the workspace showing animated progress bar, percentage, pass indicator (`Pass 1/2` for Double Upscayl or completed count for Batch), and **Stop** button.
  4. **Native Windows Notifications & Clipboard**:
     - Windows Toast notification (or non-intrusive GPUI in-app toast banner + optional WinRT toast when enabled and window unfocused) on completion/error.
     - `Ctrl+V` reads `ClipboardEntry::Image` (saves temporary PNG into output/temp dir) or `ClipboardEntry::ExternalPaths` (validates PNG/JPG/JPEG/JFIF/WEBP).

### 5.4 `crates/upscayl-installer` (64-bit Windows Setup `.exe` — `dist/Upscayl-2.15.0-Setup-x64.exe`)
- **Single-File Self-Extracting Architecture**:
  - Build script `scripts/build_installer.py` compiles `upscayl.exe` (`x86_64-pc-windows-msvc --release`), stages runtime files (`upscayl.exe`, `bin/upscayl-bin.exe`, `bin/vcomp140.dll`, `bin/vcomp140d.dll`, `models/*`, `assets/icons/upscayl.ico`), packs them into a deterministic `tar.zst` archive (`target/staging/upscayl-payload.tar.zst`), compiles `upscayl-installer`, and attaches the payload using the **PE-appended payload trailer format** (`[installer.exe][tar.zst payload][u64 payload_len][8-byte magic "UPSCAYL1"]`) outputting `dist/Upscayl-2.15.0-Setup-x64.exe`. (*Builder call*: PE-appended trailer avoids ~175 MB MSVC `.obj`/`include_bytes!` link bloat while letting `upscayl-installer` stream decompression straight from `std::env::current_exe()`.)
- **Installer Modes**:
  1. **Interactive GPUI Wizard (Default double-click launch)**:
     - Clean dark-slate GPUI setup window (`640x440`, fixed non-resizable): Welcome & Version header -> Install Location input + Browse button (default `%LOCALAPPDATA%\Programs\Upscayl`, avoiding forced UAC elevation; warns if path requires admin) + checkboxes (`Create Desktop Shortcut`, `Create Start Menu Shortcut`) -> Extraction progress bar -> Finish screen (`Launch Upscayl`).
  2. **Silent & Unattended CLI Flags**:
     - `/S` — silent install to default path (or custom `/D=<path>`), creating shortcuts and uninstaller registry entry.
     - `/NO-SHORTCUTS` — skip Desktop/Start Menu shortcuts (helpful for CI/automated tests).
     - `/UNINSTALL` (auto-enabled when copied to `<install_dir>\uninstall.exe` and invoked with no args or `/S`) — kills running `upscayl.exe` if needed, removes installed files, removes shortcuts, deletes Registry uninstall key, and schedules self-deletion of `uninstall.exe` via delayed `cmd /c timeout /t 1 & del`.
- **Windows Integration**:
  - Creates `.lnk` shortcuts via Win32 COM (`IShellLinkW` + `IPersistFile`) using `windows` crate (no PowerShell subprocess hacks).
  - Writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Upscayl` (`DisplayName`, `DisplayVersion`, `Publisher`, `InstallLocation`, `DisplayIcon`, `UninstallString`, `EstimatedSize`).

---

## 6. Verification & Testing Strategy

1. **Rust Build & Unit/Integration Verification**:
   - `cargo test --workspace` covering CLI argument construction (`get_single`, `get_double_pass1/2`, `get_batch`), model scale detection, custom model validation, settings serialization/reset, i18n key parity (`EN`/`ID`), EXIF/ICC chunk preservation via `img-parts`, and payload archive trailer read/extract round-trips.
   - `cargo build --release --workspace` verifying zero errors on `x86_64-pc-windows-msvc` (including `gpui_windows` release HLSL shader compilation via Windows SDK `fxc.exe`).
2. **Python + Playwright + Playwright MCP + Syntax Check Suite (`tests/python/`)**:
   - Every test cycle runs `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py <files>` first (0 syntax errors required).
   - **Core & Installer End-to-End Tests (`pytest`)**:
     - Executes `upscayl-core` diagnostic CLI and/or `upscayl-bin.exe` against `to_upscale.jpeg` into a temp output directory, verifying output file creation, pixel dimension scaling (`Pillow`), and EXIF preservation.
     - Executes the compiled `dist/Upscayl-2.15.0-Setup-x64.exe /S /NO-SHORTCUTS /D=<temp_dir>` silent install, verifies all expected binaries/models/uninstaller exist and `upscayl.exe` launches cleanly on Windows without immediate crash, then executes `<temp_dir>\uninstall.exe /S` and verifies clean removal.
   - **Visual Verification & Interactive QA Dashboard (`pytest` + Python Playwright + Playwright MCP)**:
     - Generates a local HTML/JSON verification report comparing original (`to_upscale.jpeg`), upscaled outputs, model-comparison assets, EN/ID localization tables, and live test metrics, then uses **Python Playwright** (`pytest-playwright`) and **Playwright MCP** tools (`navigate`, `click`, `screenshot`, assertions) to inspect the rendered visual comparison results and confirm zero broken assets or failed assertions.

---

## 7. Decisions Left to the Builder

- Exact crate versions in `Cargo.toml` for standard ecosystem helpers (`serde`, `serde_json`, `zstd`, `tar`, `image`, `img-parts`, `flume`, `sysinfo`, `winreg`, `embed-resource`, `anyhow`, `thiserror`).
- Exact layout spacing, corner radii, and animation timing tokens within the Midnight Studio Dark and Crisp Light themes.
- Internal module splitting inside `upscayl-ui` (`views/`, `components/`, `state/`).
