# UpscalePeak Implementation Plan

> **For agentic workers:** Execute step-by-step with `cargo test --workspace --offline`, `python C:\Users\Administrator\.gemini\config\scripts\check_syntax.py`, and `python -m pytest tests/python -v`.

**Goal:** Deep rebrand to **UpscalePeak** with a new minimalist lavender icon, light-purple Dark/Light theme, rounded minimalist UI, renamed crates/symbols/models/binaries/installer, and full verification.

**Spec:** [2026-11-29-upscalepeak-rebrand-design.md](file:///c:/Users/Administrator/Documents/upscayl-main/upscayl-main/docs/superpowers/specs/2026-11-29-upscalepeak-rebrand-design.md)

## Tasks
- [x] Save design spec and implementation plan
- [ ] Generate and build `icon-512.png`, `icon-128.png`, `icon.png`, and `upscalepeak.ico`
- [ ] Rename binaries, models, preview folders, and `crates/upscalepeak-*`
- [ ] Deep rebrand `crates/upscalepeak-core`
- [ ] Deep rebrand & apply lavender rounded UI in `crates/upscalepeak-ui`
- [ ] Deep rebrand & apply lavender rounded UI in `crates/upscalepeak-installer`
- [ ] Update `scripts/build_installer.py` and `tests/python/*`
- [ ] Run `cargo test`, release installer build, `check_syntax.py`, `pytest`, and zero-residue audit
