from pathlib import Path
import tomllib

ROOT = Path(__file__).resolve().parents[2]


def test_assets_and_binaries_present():
    assert (ROOT / "resources" / "win" / "bin" / "upscalepeak-bin.exe").is_file()
    assert (ROOT / "resources" / "win" / "bin" / "vcomp140.dll").is_file()
    assert (ROOT / "assets" / "icons" / "upscalepeak.ico").is_file()
    assert len(list((ROOT / "assets" / "fonts" / "poppins").glob("*.ttf"))) >= 6
    models = [
        "animesharp-4x",
        "ultramix-balanced-4x",
        "esrgan-animesharp-4x",
        "esrgan-ultramix-balanced-4x",
        "realesr-general-v3-4x",
        "realesr-general-wdn-v3-4x",
    ]
    for m in models:
        assert (ROOT / "resources" / "models" / f"{m}.bin").is_file()
        assert (ROOT / "resources" / "models" / f"{m}.param").is_file()


def test_electron_removed_and_cargo_workspace_valid():
    for legacy in ["electron", "renderer", "common", "package.json", "next.config.js"]:
        assert not (ROOT / legacy).exists(), f"Legacy path still exists: {legacy}"
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    assert set(cargo["workspace"]["members"]) == {
        "crates/upscalepeak-core",
        "crates/upscalepeak-ui",
        "crates/upscalepeak-installer",
    }
