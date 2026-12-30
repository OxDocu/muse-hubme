#!/usr/bin/env python3
"""Buat ikon placeholder Muse Hub Sendiri (PNG + ICO) tanpa library luar."""
import struct, zlib
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
OUT.mkdir(parents=True, exist_ok=True)

def png(size):
    raw = b""
    for y in range(size):
        raw += b"\x00"
        for x in range(size):
            # lingkaran ungu di atas latar gelap
            dx, dy = x - size/2, y - size/2
            inside = dx*dx + dy*dy < (size*0.38)**2
            raw += bytes((139, 92, 246, 255) if inside else (24, 24, 32, 255))
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xffffffff)
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))

for name, size in [("32x32.png", 32), ("128x128.png", 128),
                   ("128x128@2x.png", 256), ("icon.png", 512)]:
    (OUT / name).write_bytes(png(size))

img = png(256)
ico = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(img), 22) + img
(OUT / "icon.ico").write_bytes(ico)
print("Ikon dibuat di", OUT)
