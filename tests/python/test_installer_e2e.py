import os
import struct
import subprocess
import time
import winreg
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
SETUP_EXE = ROOT / "dist" / "UpscalePeak-1.1.0-Setup-x64.exe"
INSTALLER_RELEASE_EXE = ROOT / "target" / "release" / "upscalepeak-installer.exe"
PAYLOAD_MAGIC = b"UPSCPK01"


def parse_pe_header(exe_path: Path) -> dict:
    with exe_path.open("rb") as f:
        dos = f.read(64)
        assert dos[:2] == b"MZ", f"Invalid MZ header in {exe_path}"
        pe_offset = struct.unpack_from("<I", dos, 0x3C)[0]
        f.seek(pe_offset)
        pe_sig = f.read(4)
        assert pe_sig == b"PE\x00\x00", "Invalid PE signature"
        coff = f.read(20)
        machine, _num_sections, _, _, _, _opt_size, _ = struct.unpack_from("<HHIIIHH", coff, 0)
        opt = f.read(96)
        magic = struct.unpack_from("<H", opt, 0)[0]
        subsystem = struct.unpack_from("<H", opt, 68)[0]
    return {"machine": machine, "magic": magic, "subsystem": subsystem}


def read_payload_trailer(exe_path: Path) -> tuple[int, bytes]:
    size = exe_path.stat().st_size
    assert size > 16, f"Installer too small to contain trailer: {size}"
    with exe_path.open("rb") as f:
        f.seek(size - 16)
        footer = f.read(16)
    payload_len = struct.unpack_from("<Q", footer, 0)[0]
    magic = footer[8:16]
    return payload_len, magic


def test_setup_exe_exists_with_pe64_gui_and_payload_trailer():
    assert SETUP_EXE.is_file(), f"Missing built setup exe: {SETUP_EXE}"
    pe = parse_pe_header(SETUP_EXE)
    assert pe["machine"] == 0x8664, f"Expected x86_64 machine, got {pe['machine']:#x}"
    assert pe["magic"] == 0x20B, f"Expected PE32+ magic, got {pe['magic']:#x}"
    assert pe["subsystem"] == 2, f"Expected GUI subsystem (2), got {pe['subsystem']}"

    payload_len, magic = read_payload_trailer(SETUP_EXE)
    assert magic == PAYLOAD_MAGIC, f"Invalid payload magic: {magic!r}"
    assert payload_len > 10_000_000, f"Unexpectedly small compressed payload: {payload_len}"


def test_installer_smoke_test_exits_zero():
    assert INSTALLER_RELEASE_EXE.is_file(), f"Missing installer binary: {INSTALLER_RELEASE_EXE}"
    res = subprocess.run(
        [str(INSTALLER_RELEASE_EXE), "--smoke-test"],
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert res.returncode == 0, (
        f"upscalepeak-installer --smoke-test failed ({res.returncode}):\n"
        f"stdout: {res.stdout}\nstderr: {res.stderr}"
    )


def test_silent_install_smoke_launch_and_silent_uninstall(tmp_path: Path):
    assert SETUP_EXE.is_file(), f"Missing built setup exe: {SETUP_EXE}"

    install_dir = tmp_path / "UpscalePeak Install Test"
    test_reg_subkey = rf"Software\UpscalePeakInstallerTest\{os.getpid()}_{int(time.time() * 1000)}"
    env = os.environ.copy()
    env["UPSCALEPEAK_TEST_UNINSTALL_REG"] = test_reg_subkey

    try:
        # 1. Silent install to custom path with shortcuts suppressed
        install_res = subprocess.run(
            [
                str(SETUP_EXE),
                "/S",
                "/NO-SHORTCUTS",
                f"/D={install_dir}",
            ],
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        assert install_res.returncode == 0, (
            f"Silent install failed ({install_res.returncode}):\n"
            f"stdout: {install_res.stdout}\nstderr: {install_res.stderr}"
        )

        # 2. Verify extracted runtime layout
        installed_exe = install_dir / "upscalepeak.exe"
        installed_bin = install_dir / "bin" / "upscalepeak-bin.exe"
        installed_vcomp = install_dir / "bin" / "vcomp140.dll"
        installed_model = install_dir / "models" / "animesharp-4x.bin"
        installed_wdn_model = install_dir / "models" / "realesr-general-wdn-v3-4x.bin"
        installed_icon = install_dir / "assets" / "icons" / "upscalepeak.ico"
        uninstall_exe = install_dir / "uninstall.exe"

        for expected in [
            installed_exe,
            installed_bin,
            installed_vcomp,
            installed_model,
            installed_wdn_model,
            installed_icon,
            uninstall_exe,
        ]:
            assert expected.is_file(), f"Missing extracted file: {expected}"

        # Uninstaller must be stripped of payload trailer (much smaller than Setup exe)
        assert uninstall_exe.stat().st_size < SETUP_EXE.stat().st_size // 2

        # 3. Verify Windows Registry uninstall entry in isolated test subkey
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, test_reg_subkey) as key:
            display_name, _ = winreg.QueryValueEx(key, "DisplayName")
            display_version, _ = winreg.QueryValueEx(key, "DisplayVersion")
            install_loc, _ = winreg.QueryValueEx(key, "InstallLocation")
            uninstall_str, _ = winreg.QueryValueEx(key, "UninstallString")
            assert display_name == "UpscalePeak"
            assert display_version == "1.1.0"
            assert Path(install_loc) == install_dir
            assert str(uninstall_exe) in uninstall_str

        # 4. Run installed upscalepeak.exe --smoke-test
        smoke_res = subprocess.run(
            [str(installed_exe), "--smoke-test"],
            capture_output=True,
            text=True,
            timeout=15,
        )
        assert smoke_res.returncode == 0, (
            f"Installed upscalepeak.exe --smoke-test failed ({smoke_res.returncode}):\n"
            f"stdout: {smoke_res.stdout}\nstderr: {smoke_res.stderr}"
        )

        # 5. Silent uninstall and wait for delayed self-delete
        uninst_res = subprocess.run(
            [str(uninstall_exe), "/S"],
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
        )
        assert uninst_res.returncode == 0, (
            f"Silent uninstall failed ({uninst_res.returncode}):\n"
            f"stdout: {uninst_res.stdout}\nstderr: {uninst_res.stderr}"
        )

        # Registry key must be removed
        with pytest.raises(FileNotFoundError):
            winreg.OpenKey(winreg.HKEY_CURRENT_USER, test_reg_subkey)

        # Wait up to 6s for delayed self-delete of uninstall.exe and install_dir
        deadline = time.monotonic() + 6.0
        while time.monotonic() < deadline:
            if not install_dir.exists():
                break
            time.sleep(0.25)

        assert not installed_exe.exists(), "upscalepeak.exe still exists after uninstall"
        assert not uninstall_exe.exists(), "uninstall.exe still exists after self-delete"
        assert not install_dir.exists(), f"install_dir still exists after uninstall: {install_dir}"
    finally:
        # Ensure isolated test registry key cleanup even on assertion failure
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, test_reg_subkey)
        except OSError:
            pass
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\UpscalePeakInstallerTest")
        except OSError:
            pass
