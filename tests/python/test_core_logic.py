import json
import subprocess
from pathlib import Path
import pytest

ROOT = Path(__file__).resolve().parents[2]
CLI = ROOT / "target" / "debug" / "upscalepeak-core-cli.exe"


def test_core_cli_double_args_and_i18n(tmp_path):
    res = subprocess.run(
        [
            str(CLI), "--dump-args",
            "--mode", "double",
            "--input", str(ROOT / "to_upscale.jpeg"),
            "--output-dir", str(tmp_path),
            "--model", "animesharp-4x",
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
    assert "-s" not in data["pass1"]  # model scale 4 == requested scale 4
    assert "-c" in data["pass2"] and "-x" in data["pass2"]
    assert data["out_file"].endswith("to_upscale_upscalepeak_4x_animesharp-4x.png")

    i18n = subprocess.run([str(CLI), "--check-i18n"], capture_output=True, text=True, check=True)
    i18n_data = json.loads(i18n.stdout)
    assert i18n_data["en_count"] == i18n_data["id_count"] and i18n_data["en_count"] >= 45
    assert i18n_data["parity"] is True
    assert i18n_data["missing_in_id"] == []
    assert i18n_data["missing_in_en"] == []


def test_core_cli_single_and_batch_args(tmp_path):
    # Single mode with non-native scale (2x on a 4x model) -> includes -s 2
    res_single = subprocess.run(
        [
            str(CLI), "--dump-args",
            "--mode", "single",
            "--input", str(ROOT / "to_upscale.jpeg"),
            "--output-dir", str(tmp_path),
            "--model", "remacri-4x",
            "--scale", "2",
            "--format", "jpg",
            "--compression", "85",
            "--gpu-id", "0",
        ],
        capture_output=True, text=True, check=True,
    )
    single_data = json.loads(res_single.stdout)
    args = single_data["args"]
    assert "-s" in args and args[args.index("-s") + 1] == "2"
    assert "-g" in args and args[args.index("-g") + 1] == "0"
    assert "-f" in args and args[args.index("-f") + 1] == "jpg"
    assert "-c" in args and args[args.index("-c") + 1] == "85"
    assert single_data["out_file"].endswith("to_upscale_upscalepeak_2x_remacri-4x.jpg")

    # Batch mode with custom width -> omits -s, includes -w
    batch_in = tmp_path / "batch_in"
    batch_in.mkdir()
    res_batch = subprocess.run(
        [
            str(CLI), "--dump-args",
            "--mode", "batch",
            "--input", str(batch_in),
            "--output-dir", str(tmp_path),
            "--model", "realesr-general-v3-4x",
            "--scale", "4",
            "--custom-width", "1920",
            "--format", "webp",
            "--compression", "10",
        ],
        capture_output=True, text=True, check=True,
    )
    batch_data = json.loads(res_batch.stdout)
    b_args = batch_data["args"]
    assert "-s" not in b_args
    assert "-w" in b_args and b_args[b_args.index("-w") + 1] == "1920"
    assert batch_data["out_dir"].endswith("upscalepeak_webp_realesr-general-v3-4x_1920px")


def test_core_cli_scan_models_and_sysinfo(tmp_path):
    # Built-in models folder should scan 6 models
    res_valid = subprocess.run(
        [str(CLI), "--scan-models", str(ROOT / "resources" / "models")],
        capture_output=True, text=True, check=True,
    )
    models_data = json.loads(res_valid.stdout)
    assert models_data["count"] == 6
    assert "animesharp-4x" in models_data["models"]
    assert "realesr-general-wdn-v3-4x" in models_data["models"]

    # Empty folder should fail cleanly
    empty_dir = tmp_path / "empty_models"
    empty_dir.mkdir()
    res_empty = subprocess.run(
        [str(CLI), "--scan-models", str(empty_dir)],
        capture_output=True, text=True,
    )
    assert res_empty.returncode != 0

    # Sysinfo returns CPU/RAM/OS/GPU data
    res_sys = subprocess.run(
        [str(CLI), "--sysinfo"],
        capture_output=True, text=True, check=True,
    )
    sys_data = json.loads(res_sys.stdout)
    assert sys_data["cpu_cores"] >= 1
    assert sys_data["total_memory_mb"] > 0
    assert isinstance(sys_data["gpus"], list)
