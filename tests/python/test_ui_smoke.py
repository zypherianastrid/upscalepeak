import struct
import subprocess
from pathlib import Path
import pytest

ROOT = Path(__file__).resolve().parents[2]
DEBUG_EXE = ROOT / "target" / "debug" / "upscalepeak.exe"
RELEASE_EXE = ROOT / "target" / "release" / "upscalepeak.exe"


def parse_pe_info(exe_path: Path) -> dict:
    data = exe_path.read_bytes()
    assert data[:2] == b"MZ", f"Invalid MZ header in {exe_path}"
    pe_offset = struct.unpack_from("<I", data, 0x3C)[0]
    assert data[pe_offset : pe_offset + 4] == b"PE\x00\x00", "Invalid PE signature"

    coff_offset = pe_offset + 4
    machine, num_sections, _, _, _, opt_header_size, _ = struct.unpack_from(
        "<HHIIIHH", data, coff_offset
    )
    opt_offset = coff_offset + 20
    magic = struct.unpack_from("<H", data, opt_offset)[0]
    assert magic == 0x20B, f"Expected PE32+ (0x20B), got {magic:#x}"

    # IMAGE_OPTIONAL_HEADER64: Subsystem is at offset 68 from opt_offset
    subsystem = struct.unpack_from("<H", data, opt_offset + 68)[0]

    # Resource directory RVA is data directory index 2 (offset 112 + 2*8 = 128 in PE32+)
    rsrc_rva, rsrc_size = struct.unpack_from("<II", data, opt_offset + 128)
    section_table_offset = opt_offset + opt_header_size
    resource_types: list[int | str] = []

    if rsrc_rva and rsrc_size:
        rsrc_raw = None
        for i in range(num_sections):
            sec_off = section_table_offset + i * 40
            vsize, vrva, raw_size, raw_ptr = struct.unpack_from(
                "<IIII", data, sec_off + 8
            )
            span = max(vsize, raw_size)
            if vrva <= rsrc_rva < vrva + span:
                rsrc_raw = raw_ptr + (rsrc_rva - vrva)
                break

        if rsrc_raw is not None:
            named_count, id_count = struct.unpack_from("<HH", data, rsrc_raw + 12)
            entry_off = rsrc_raw + 16
            for idx in range(named_count + id_count):
                name_or_id, _ = struct.unpack_from("<II", data, entry_off + idx * 8)
                if name_or_id & 0x80000000:
                    name_rva = rsrc_raw + (name_or_id & 0x7FFFFFFF)
                    char_len = struct.unpack_from("<H", data, name_rva)[0]
                    name_bytes = data[name_rva + 2 : name_rva + 2 + char_len * 2]
                    resource_types.append(name_bytes.decode("utf-16-le", errors="replace"))
                else:
                    resource_types.append(name_or_id)

    return {
        "machine": machine,
        "magic": magic,
        "subsystem": subsystem,
        "resource_types": resource_types,
    }


def run_smoke_test(exe_path: Path) -> None:
    assert exe_path.is_file(), f"Executable not found: {exe_path}"
    res = subprocess.run(
        [str(exe_path), "--smoke-test"],
        capture_output=True,
        text=True,
        timeout=10,
    )
    stderr_lower = res.stderr.lower()
    assert res.returncode == 0, (
        f"{exe_path.name} --smoke-test failed with code {res.returncode}\n"
        f"stdout: {res.stdout}\nstderr: {res.stderr}"
    )
    assert "panicked at" not in stderr_lower, f"Panic in stderr:\n{res.stderr}"
    assert "fatal" not in stderr_lower, f"Fatal error in stderr:\n{res.stderr}"


def test_debug_ui_smoke_test_and_pe_headers():
    assert DEBUG_EXE.is_file(), f"Missing debug UI binary: {DEBUG_EXE}"
    info = parse_pe_info(DEBUG_EXE)
    assert info["machine"] == 0x8664, f"Expected x86_64 machine, got {info['machine']:#x}"
    assert info["magic"] == 0x20B
    # RT_GROUP_ICON (14), RT_VERSION (16), RT_MANIFEST (24)
    assert 14 in info["resource_types"], f"Missing embedded icon group: {info['resource_types']}"
    assert 16 in info["resource_types"], f"Missing embedded version info: {info['resource_types']}"
    assert 24 in info["resource_types"], f"Missing embedded manifest: {info['resource_types']}"
    run_smoke_test(DEBUG_EXE)


def test_release_ui_gui_subsystem_and_smoke_test():
    assert RELEASE_EXE.is_file(), f"Missing release UI binary: {RELEASE_EXE}"
    info = parse_pe_info(RELEASE_EXE)
    assert info["machine"] == 0x8664, f"Expected x86_64 machine, got {info['machine']:#x}"
    assert info["magic"] == 0x20B
    assert info["subsystem"] == 2, (
        f"Expected IMAGE_SUBSYSTEM_WINDOWS_GUI (2), got {info['subsystem']}"
    )
    assert 14 in info["resource_types"], f"Missing embedded icon group: {info['resource_types']}"
    assert 16 in info["resource_types"], f"Missing embedded version info: {info['resource_types']}"
    assert 24 in info["resource_types"], f"Missing embedded manifest: {info['resource_types']}"
    run_smoke_test(RELEASE_EXE)
