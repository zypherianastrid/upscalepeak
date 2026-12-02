# UpscalePeak Total Deep Rebrand & Modern Minimalist Lavender UI Design

**Date:** 2026-11-29
**Status:** Approved

## 1. Intent & Scope
Complete rebrand of the Rust + GPUI Windows AI image upscaler from Upscayl to **UpscalePeak**, covering:
- **Brand & Iconography:** Modern minimalist geometric peak/prism icon in light purple / lavender (`#E9D5FF` → `#C084FC` → `#A855F7`) on a deep midnight-plum rounded squircle (`#140E24`).
- **Theme & UI:** Light-purple (lavender) accent palette for both Dark (*Midnight Lavender*) and Light (*Soft Lavender*) modes passing WCAG 2.1 (`>= 4.5:1`), paired with consistent rounded minimalist geometry (`rounded_2xl` cards/modals, `rounded_xl` buttons/inputs/segments, `rounded_full` badges/pills/toggles).
- **Deep Code & Asset Rename:** Crates (`upscalepeak-core`, `upscalepeak-ui`, `upscalepeak-installer`), structs/functions/fields (`UpscalePeakRunner`, `UpscalePeakState`, `double_upscale`, `total_upscales`, etc. with `serde(alias)` backwards compatibility), all i18n tables, `upscalepeak-bin.exe`, `upscalepeak-standard-4x` / `upscalepeak-lite-4x` models & previews, Windows installer (`UpscalePeak-2.15.0-Setup-x64.exe`, `UPSCPK01` magic), and all Python/Playwright tests.
