#!/usr/bin/env python3
"""Capture genuine native window screenshots of UpscalePeak and its Windows installer."""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import time
import zlib

ROOT = Path(__file__).resolve().parents[1]
UI_EXE = ROOT / "target" / "release" / "upscalepeak.exe"
SETUP_EXE = ROOT / "dist" / "UpscalePeak-1.0.0-Setup-x64.exe"
OUT_DIR = ROOT / "docs" / "screenshots"

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
dwmapi = ctypes.WinDLL("dwmapi", use_last_error=True)

PW_RENDERFULLCONTENT = 0x00000002
DWMWA_EXTENDED_FRAME_BOUNDS = 9
SW_RESTORE = 9
BI_RGB = 0
DIB_RGB_COLORS = 0
WM_LBUTTONDOWN = 0x0201
WM_LBUTTONUP = 0x0202
MK_LBUTTON = 0x0001
INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002

try:
    user32.SetProcessDPIAware()
except Exception:
    pass


class RECT(ctypes.Structure):
    _fields_ = [
        ("left", wintypes.LONG),
        ("top", wintypes.LONG),
        ("right", wintypes.LONG),
        ("bottom", wintypes.LONG),
    ]


class POINT(ctypes.Structure):
    _fields_ = [("x", wintypes.LONG), ("y", wintypes.LONG)]


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ("biSize", wintypes.DWORD),
        ("biWidth", wintypes.LONG),
        ("biHeight", wintypes.LONG),
        ("biPlanes", wintypes.WORD),
        ("biBitCount", wintypes.WORD),
        ("biCompression", wintypes.DWORD),
        ("biSizeImage", wintypes.DWORD),
        ("biXPelsPerMeter", wintypes.LONG),
        ("biYPelsPerMeter", wintypes.LONG),
        ("biClrUsed", wintypes.DWORD),
        ("biClrImportant", wintypes.DWORD),
    ]


class BITMAPINFO(ctypes.Structure):
    _fields_ = [
        ("bmiHeader", BITMAPINFOHEADER),
        ("bmiColors", wintypes.DWORD * 3),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.c_size_t),
    ]


class _INPUT_UNION(ctypes.Union):
    _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT)]


class INPUT(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("union", _INPUT_UNION)]


def png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    chunk = chunk_type + data
    return struct.pack(">I", len(data)) + chunk + struct.pack(">I", zlib.crc32(chunk) & 0xFFFFFFFF)


def encode_rgba_png(width: int, height: int, rgba_bytes: bytes) -> bytes:
    stride = width * 4
    raw = bytearray((stride + 1) * height)
    for y in range(height):
        dst = y * (stride + 1)
        raw[dst] = 0
        src = y * stride
        raw[dst + 1 : dst + 1 + stride] = rgba_bytes[src : src + stride]
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    idat = zlib.compress(bytes(raw), level=6)
    return b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", ihdr) + png_chunk(b"IDAT", idat) + png_chunk(b"IEND", b"")


def find_window_for_pid(pid: int, timeout: float = 15.0) -> int:
    EnumWindowsProc = ctypes.WINFOLYPE = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        found: list[int] = []

        def callback(hwnd: int, _lparam: int) -> bool:
            if not user32.IsWindowVisible(hwnd):
                return True
            win_pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(win_pid))
            if win_pid.value != pid:
                return True
            rect = RECT()
            user32.GetWindowRect(hwnd, ctypes.byref(rect))
            if (rect.right - rect.left) >= 200 and (rect.bottom - rect.top) >= 200:
                found.append(hwnd)
                return False
            return True

        user32.EnumWindows(EnumWindowsProc(callback), 0)
        if found:
            return found[0]
        time.sleep(0.15)
    raise TimeoutError(f"Timed out waiting for visible window of pid={pid}")


def force_foreground(hwnd: int) -> None:
    user32.ShowWindow(hwnd, SW_RESTORE)
    fg = user32.GetForegroundWindow()
    fg_tid = user32.GetWindowThreadProcessId(fg, None) if fg else 0
    cur_tid = kernel32.GetCurrentThreadId()
    if fg_tid and fg_tid != cur_tid:
        user32.AttachThreadInput(fg_tid, cur_tid, True)
    user32.SetForegroundWindow(hwnd)
    user32.BringWindowToTop(hwnd)
    if fg_tid and fg_tid != cur_tid:
        user32.AttachThreadInput(fg_tid, cur_tid, False)
    time.sleep(0.25)


def capture_hwnd_png(hwnd: int, out_path: Path) -> tuple[int, int]:
    force_foreground(hwnd)
    time.sleep(0.6)

    win_rect = RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(win_rect))
    width = win_rect.right - win_rect.left
    height = win_rect.bottom - win_rect.top

    ext_rect = RECT()
    has_ext = (
        dwmapi.DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            ctypes.byref(ext_rect),
            ctypes.sizeof(ext_rect),
        )
        == 0
    )

    hdc_win = user32.GetWindowDC(hwnd)
    hdc_mem = gdi32.CreateCompatibleDC(hdc_win)
    hbmp = gdi32.CreateCompatibleBitmap(hdc_win, width, height)
    old_obj = gdi32.SelectObject(hdc_mem, hbmp)

    try:
        ok = user32.PrintWindow(hwnd, hdc_mem, PW_RENDERFULLCONTENT)
        if not ok:
            ok = user32.PrintWindow(hwnd, hdc_mem, 0)
        if not ok:
            raise RuntimeError("PrintWindow failed")

        bmi = BITMAPINFO()
        bmi.bmiHeader.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        bmi.bmiHeader.biWidth = width
        bmi.bmiHeader.biHeight = -height
        bmi.bmiHeader.biPlanes = 1
        bmi.bmiHeader.biBitCount = 32
        bmi.bmiHeader.biCompression = BI_RGB

        buf = (ctypes.c_ubyte * (width * height * 4))()
        lines = gdi32.GetDIBits(hdc_mem, hbmp, 0, height, buf, ctypes.byref(bmi), DIB_RGB_COLORS)
        if lines != height:
            raise RuntimeError(f"GetDIBits returned {lines} lines instead of {height}")
    finally:
        gdi32.SelectObject(hdc_mem, old_obj)
        gdi32.DeleteObject(hbmp)
        gdi32.DeleteDC(hdc_mem)
        user32.ReleaseDC(hwnd, hdc_win)

    raw_bgra = bytes(buf)
    crop_left = max(0, ext_rect.left - win_rect.left) if has_ext else 0
    crop_top = max(0, ext_rect.top - win_rect.top) if has_ext else 0
    crop_right = min(width, ext_rect.right - win_rect.left) if has_ext else width
    crop_bottom = min(height, ext_rect.bottom - win_rect.top) if has_ext else height
    cw = crop_right - crop_left
    ch = crop_bottom - crop_top
    if cw <= 0 or ch <= 0:
        crop_left, crop_top, cw, ch = 0, 0, width, height

    rgba = bytearray(cw * ch * 4)
    non_uniform = set()
    for y in range(ch):
        src_row = ((crop_top + y) * width + crop_left) * 4
        dst_row = y * cw * 4
        for x in range(cw):
            si = src_row + x * 4
            di = dst_row + x * 4
            b, g, r = raw_bgra[si], raw_bgra[si + 1], raw_bgra[si + 2]
            rgba[di] = r
            rgba[di + 1] = g
            rgba[di + 2] = b
            rgba[di + 3] = 255
            if len(non_uniform) < 8 and (x % 37 == 0 and y % 37 == 0):
                non_uniform.add((r, g, b))

    if len(non_uniform) <= 1:
        raise RuntimeError(f"Captured image appears uniform/blank ({non_uniform})")

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(encode_rgba_png(cw, ch, bytes(rgba)))
    return cw, ch


def click_client(hwnd: int, cx: int, cy: int) -> None:
    force_foreground(hwnd)
    pt = POINT(cx, cy)
    user32.ClientToScreen(hwnd, ctypes.byref(pt))
    user32.SetCursorPos(pt.x, pt.y)
    time.sleep(0.08)
    lparam = (cy << 16) | (cx & 0xFFFF)
    user32.PostMessageW(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, lparam)
    time.sleep(0.05)
    user32.PostMessageW(hwnd, WM_LBUTTONUP, 0, lparam)
    time.sleep(0.5)


def move_client_mouse(hwnd: int, cx: int, cy: int) -> None:
    pt = POINT(cx, cy)
    user32.ClientToScreen(hwnd, ctypes.byref(pt))
    user32.SetCursorPos(pt.x, pt.y)
    lparam = (cy << 16) | (cx & 0xFFFF)
    user32.PostMessageW(hwnd, 0x0200, 0, lparam)  # WM_MOUSEMOVE
    time.sleep(0.3)


def find_dialog_for_pid(pid: int, main_hwnd: int, timeout: float = 10.0) -> int:
    EnumWindowsProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    deadline = time.monotonic() + timeout
    cls_buf = ctypes.create_unicode_buffer(64)
    while time.monotonic() < deadline:
        found: list[int] = []

        def callback(hwnd: int, _lparam: int) -> bool:
            if hwnd == main_hwnd or not user32.IsWindowVisible(hwnd):
                return True
            win_pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(win_pid))
            if win_pid.value != pid:
                return True
            user32.GetClassNameW(hwnd, cls_buf, 64)
            if cls_buf.value == "#32770":
                found.append(hwnd)
                return False
            return True

        user32.EnumWindows(EnumWindowsProc(callback), 0)
        if found:
            return found[0]
        time.sleep(0.15)
    raise TimeoutError(f"Timed out waiting for File Open dialog (#32770) of pid={pid}")


def select_file_in_open_dialog(dlg_hwnd: int, file_path: Path) -> None:
    WM_SETTEXT = 0x000C
    BM_CLICK = 0x00F5

    # Control ID 1148 is the File Name Edit box; Control ID 1 is the primary confirm button ("Select Image")
    target_edit = None
    confirm_btn = None
    EnumChildProc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    cls_buf = ctypes.create_unicode_buffer(64)

    def child_cb(hwnd: int, _lp: int) -> bool:
        nonlocal target_edit, confirm_btn
        user32.GetClassNameW(hwnd, cls_buf, 64)
        ctrl_id = user32.GetDlgCtrlID(hwnd)
        if cls_buf.value == "Edit" and ctrl_id == 1148:
            target_edit = hwnd
        elif cls_buf.value == "Button" and ctrl_id == 1:
            confirm_btn = hwnd
        return True

    user32.EnumChildWindows(dlg_hwnd, EnumChildProc(child_cb), 0)
    if not target_edit:
        raise RuntimeError("Could not find filename Edit control (id=1148) in File Open dialog")

    user32.SendMessageW(target_edit, WM_SETTEXT, 0, ctypes.c_wchar_p(str(file_path)))
    time.sleep(0.35)

    if confirm_btn:
        user32.PostMessageW(confirm_btn, BM_CLICK, 0, 0)
    else:
        user32.PostMessageW(dlg_hwnd, 0x0111, 1, 0)  # WM_COMMAND IDOK
    time.sleep(1.2)


def run_capture() -> None:
    appdata = Path(os.environ["APPDATA"]) / "UpscalePeak"
    settings_file = appdata / "settings.json"
    backup = settings_file.read_bytes() if settings_file.exists() else None
    appdata.mkdir(parents=True, exist_ok=True)

    temp_out = Path(tempfile.mkdtemp(prefix="upscalepeak_shots_"))
    try:
        # 1. Clean Dark theme empty state
        settings_file.write_text(
            json.dumps(
                {
                    "theme": "dark",
                    "language": "en",
                    "model": "animesharp-4x",
                    "turn_off_notifications": True,
                },
                indent=2,
            ),
            encoding="utf-8",
        )
        proc = subprocess.Popen([str(UI_EXE)], cwd=ROOT)
        try:
            hwnd = find_window_for_pid(proc.pid)
            time.sleep(1.5)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "workspace-dark-empty.png")
            print(f"Captured workspace-dark-empty.png ({w}x{h})")

            # Open Model Picker ("Change" button at x=264, y=268)
            click_client(hwnd, 264, 268)
            time.sleep(0.6)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "model-picker-dark.png")
            print(f"Captured model-picker-dark.png ({w}x{h})")

            # Close Model Picker (backdrop click at x=40, y=40), then open Settings (x=1171, y=30)
            click_client(hwnd, 40, 40)
            time.sleep(0.3)
            click_client(hwnd, 1171, 30)
            time.sleep(0.6)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "settings-dark.png")
            print(f"Captured settings-dark.png ({w}x{h})")
        finally:
            proc.terminate()
            proc.wait(timeout=5)

        # 2. Dark theme with loaded sample image + upscaled Slider & Lens comparisons
        settings_file.write_text(
            json.dumps(
                {
                    "theme": "dark",
                    "language": "en",
                    "model": "realesr-general-v3-4x",
                    "save_output_folder": True,
                    "saved_output_folder": str(temp_out),
                    "turn_off_notifications": True,
                },
                indent=2,
            ),
            encoding="utf-8",
        )
        proc = subprocess.Popen([str(UI_EXE)], cwd=ROOT)
        try:
            hwnd = find_window_for_pid(proc.pid)
            time.sleep(1.5)
            # Click "Select Image" button (x=140, y=152) and select to_upscale.jpeg in File Open dialog
            click_client(hwnd, 140, 152)
            dlg = find_dialog_for_pid(proc.pid, hwnd)
            select_file_in_open_dialog(dlg, ROOT / "to_upscale.jpeg")
            time.sleep(1.0)

            # Resize window taller so Step 1..4 all fit without scrolling, then click UpscalePeak CTA
            SWP_NOMOVE = 0x0002
            SWP_NOZORDER = 0x0004
            user32.SetWindowPos(hwnd, 0, 0, 0, 1242, 950, SWP_NOMOVE | SWP_NOZORDER)
            time.sleep(0.5)

            # Click UpscalePeak CTA button in Step 4 (client coords: x=174, y=865)
            click_client(hwnd, 174, 865)
            deadline = time.monotonic() + 30.0
            upscaled_ready = False
            while time.monotonic() < deadline:
                if any(temp_out.glob("*_upscalepeak_*")):
                    upscaled_ready = True
                    break
                time.sleep(0.4)
            if not upscaled_ready:
                raise RuntimeError("UpscalePeak job did not produce output file in temp_out")
            time.sleep(1.5)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "workspace-comparison-slider.png")
            print(f"Captured workspace-comparison-slider.png ({w}x{h})")

            # Switch to Lens view (client x=814, y=30) and move cursor onto image canvas
            click_client(hwnd, 814, 30)
            move_client_mouse(hwnd, 760, 420)
            time.sleep(0.5)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "workspace-comparison-lens.png")
            print(f"Captured workspace-comparison-lens.png ({w}x{h})")
        finally:
            proc.terminate()
            proc.wait(timeout=5)

        # 3. Light theme workspace (clean)
        settings_file.write_text(
            json.dumps(
                {
                    "theme": "light",
                    "language": "en",
                    "model": "animesharp-4x",
                    "turn_off_notifications": True,
                },
                indent=2,
            ),
            encoding="utf-8",
        )
        proc = subprocess.Popen([str(UI_EXE)], cwd=ROOT)
        try:
            hwnd = find_window_for_pid(proc.pid)
            time.sleep(1.5)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "workspace-light.png")
            print(f"Captured workspace-light.png ({w}x{h})")
        finally:
            proc.terminate()
            proc.wait(timeout=5)

        # 3. Packed Setup-x64.exe Installer UI screenshot
        proc = subprocess.Popen([str(SETUP_EXE)], cwd=ROOT)
        try:
            hwnd = find_window_for_pid(proc.pid)
            time.sleep(1.5)
            w, h = capture_hwnd_png(hwnd, OUT_DIR / "installer-setup.png")
            print(f"Captured installer-setup.png ({w}x{h})")
        finally:
            proc.terminate()
            proc.wait(timeout=5)
    finally:
        shutil.rmtree(temp_out, ignore_errors=True)
        if backup is not None:
            settings_file.write_bytes(backup)
        elif settings_file.exists():
            settings_file.unlink()


if __name__ == "__main__":
    run_capture()
