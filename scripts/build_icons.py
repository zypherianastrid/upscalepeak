"""Build multi-size Windows .ico from PNG icon assets using pure Python stdlib."""

from __future__ import annotations

from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]
ICONS_DIR = ROOT / "assets" / "icons"


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa = abs(p - a)
    pb = abs(p - b)
    pc = abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def decode_rgba_png(png_bytes: bytes) -> tuple[int, int, bytes]:
    """Decode an 8-bit RGBA PNG into (width, height, raw_rgba_bytes)."""
    if png_bytes[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("Invalid PNG signature")

    pos = 8
    width = height = 0
    idat_chunks: list[bytes] = []

    while pos < len(png_bytes):
        length = struct.unpack(">I", png_bytes[pos : pos + 4])[0]
        ctype = png_bytes[pos + 4 : pos + 8]
        data = png_bytes[pos + 8 : pos + 8 + length]
        pos += 12 + length

        if ctype == b"IHDR":
            width, height, bit_depth, color_type, comp, filt, interlace = struct.unpack(
                ">IIBBBBB", data
            )
            if (bit_depth, color_type, comp, filt, interlace) != (8, 6, 0, 0, 0):
                raise ValueError(
                    f"Unsupported PNG format: bd={bit_depth} ct={color_type} interlace={interlace}"
                )
        elif ctype == b"IDAT":
            idat_chunks.append(data)
        elif ctype == b"IEND":
            break

    raw = zlib.decompress(b"".join(idat_chunks))
    bpp = 4
    stride = width * bpp
    out = bytearray(height * stride)

    src = 0
    for y in range(height):
        ftype = raw[src]
        src += 1
        row_start = y * stride
        prev_start = (y - 1) * stride
        for x in range(stride):
            val = raw[src + x]
            a = out[row_start + x - bpp] if x >= bpp else 0
            b = out[prev_start + x] if y > 0 else 0
            c = out[prev_start + x - bpp] if (y > 0 and x >= bpp) else 0
            if ftype == 0:
                recon = val
            elif ftype == 1:
                recon = (val + a) & 0xFF
            elif ftype == 2:
                recon = (val + b) & 0xFF
            elif ftype == 3:
                recon = (val + ((a + b) >> 1)) & 0xFF
            elif ftype == 4:
                recon = (val + _paeth(a, b, c)) & 0xFF
            else:
                raise ValueError(f"Unsupported PNG filter type: {ftype}")
            out[row_start + x] = recon
        src += stride

    return width, height, bytes(out)


def encode_rgba_png(width: int, height: int, rgba: bytes) -> bytes:
    """Encode raw 8-bit RGBA bytes into a valid PNG."""

    def chunk(ctype: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(ctype + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + ctype + data + struct.pack(">I", crc)

    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), level=9))
        + chunk(b"IEND", b"")
    )


def downsample_rgba(
    src_w: int, src_h: int, src_rgba: bytes, dst_w: int, dst_h: int
) -> bytes:
    """Box-filter downsample RGBA image to (dst_w, dst_h)."""
    out = bytearray(dst_w * dst_h * 4)
    scale_x = src_w / dst_w
    scale_y = src_h / dst_h

    for dy in range(dst_h):
        y0 = int(dy * scale_y)
        y1 = max(y0 + 1, min(src_h, int((dy + 1) * scale_y)))
        for dx in range(dst_w):
            x0 = int(dx * scale_x)
            x1 = max(x0 + 1, min(src_w, int((dx + 1) * scale_x)))
            r = g = b = a = count = 0
            for sy in range(y0, y1):
                row_off = sy * src_w * 4
                for sx in range(x0, x1):
                    idx = row_off + sx * 4
                    alpha = src_rgba[idx + 3]
                    r += src_rgba[idx] * alpha
                    g += src_rgba[idx + 1] * alpha
                    b += src_rgba[idx + 2] * alpha
                    a += alpha
                    count += 1
            dst_idx = (dy * dst_w + dx) * 4
            if a > 0:
                out[dst_idx] = min(255, r // a)
                out[dst_idx + 1] = min(255, g // a)
                out[dst_idx + 2] = min(255, b // a)
                out[dst_idx + 3] = min(255, a // count)
    return bytes(out)


def encode_bmp_ico_entry(width: int, height: int, rgba: bytes) -> bytes:
    """Encode 32-bpp BGRA DIB (BITMAPINFOHEADER + bottom-up pixels + AND mask)."""
    header = struct.pack(
        "<IIIHHIIIIII",
        40,
        width,
        height * 2,
        1,
        32,
        0,
        width * height * 4,
        0,
        0,
        0,
        0,
    )
    xor_mask = bytearray(width * height * 4)
    and_stride = ((width + 31) // 32) * 4
    and_mask = bytearray(and_stride * height)

    for y in range(height):
        src_y = height - 1 - y
        for x in range(width):
            s = (src_y * width + x) * 4
            d = (y * width + x) * 4
            xor_mask[d] = rgba[s + 2]
            xor_mask[d + 1] = rgba[s + 1]
            xor_mask[d + 2] = rgba[s]
            xor_mask[d + 3] = rgba[s + 3]
            if rgba[s + 3] == 0:
                and_mask[y * and_stride + (x // 8)] |= 1 << (7 - (x % 8))

    return header + bytes(xor_mask) + bytes(and_mask)


def build_ico(icon_128_path: Path, icon_512_path: Path, out_ico_path: Path) -> None:
    """Create a multi-resolution Windows .ico file."""
    png_128 = icon_128_path.read_bytes()
    w128, h128, rgba_128 = decode_rgba_png(png_128)
    w512, h512, rgba_512 = decode_rgba_png(icon_512_path.read_bytes())

    rgba_256 = downsample_rgba(w512, h512, rgba_512, 256, 256)
    png_256 = encode_rgba_png(256, 256, rgba_256)

    entries: list[tuple[int, int, bytes]] = []
    for size in (16, 32, 48):
        resized = downsample_rgba(w128, h128, rgba_128, size, size)
        entries.append((size, size, encode_bmp_ico_entry(size, size, resized)))
    entries.append((128, 128, png_128))
    entries.append((256, 256, png_256))

    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    dir_entries = bytearray()
    payloads = bytearray()

    for w, h, data in entries:
        dir_entries.extend(
            struct.pack(
                "<BBBBHHII",
                0 if w >= 256 else w,
                0 if h >= 256 else h,
                0,
                0,
                1,
                32,
                len(data),
                offset,
            )
        )
        payloads.extend(data)
        offset += len(data)

    out_ico_path.parent.mkdir(parents=True, exist_ok=True)
    out_ico_path.write_bytes(header + bytes(dir_entries) + bytes(payloads))


def main() -> None:
    build_ico(
        ICONS_DIR / "icon-128.png",
        ICONS_DIR / "icon-512.png",
        ICONS_DIR / "upscalepeak.ico",
    )
    print(f"Generated {ICONS_DIR / 'upscalepeak.ico'}")


if __name__ == "__main__":
    main()
