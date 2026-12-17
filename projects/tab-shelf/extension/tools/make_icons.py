"""Draws the Tab Shelf toolbar icon (blue rounded square, three white bars)
as PNGs at 16, 32, 48 and 128 px. Standard library only.

Run from the extension folder:  uv run --no-project python tools/make_icons.py
"""

from __future__ import annotations

import struct
import zlib
from pathlib import Path

SIZES = (16, 32, 48, 128)
SUPERSAMPLE = 4
TOP = (0x47, 0xA6, 0xFF)
BOTTOM = (0x00, 0x71, 0xE3)
# Bars as (x0, y0, x1, y1) in fractions of the icon size.
BARS = ((0.25, 0.28, 0.75, 0.36), (0.25, 0.46, 0.75, 0.54), (0.25, 0.64, 0.58, 0.72))
CORNER = 0.23


def inside_rounded_square(x: float, y: float) -> bool:
    """True if (x, y), in unit coordinates, lies inside the rounded square."""
    cx = min(max(x, CORNER), 1 - CORNER)
    cy = min(max(y, CORNER), 1 - CORNER)
    return (x - cx) ** 2 + (y - cy) ** 2 <= CORNER**2


def sample(x: float, y: float) -> tuple[int, int, int, int]:
    """Colour (RGBA) of the icon at unit coordinates (x, y)."""
    if not inside_rounded_square(x, y):
        return (0, 0, 0, 0)
    if any(x0 <= x <= x1 and y0 <= y <= y1 for x0, y0, x1, y1 in BARS):
        return (255, 255, 255, 255)
    r, g, b = (round(t + (u - t) * y) for t, u in zip(TOP, BOTTOM))
    return (r, g, b, 255)


def render(size: int) -> bytes:
    """Raw RGBA rows, each prefixed with PNG filter byte 0, box-filtered."""
    n = size * SUPERSAMPLE
    rows = bytearray()
    for py in range(size):
        rows.append(0)
        for px in range(size):
            acc = [0, 0, 0, 0]
            for sy in range(SUPERSAMPLE):
                for sx in range(SUPERSAMPLE):
                    x = (px * SUPERSAMPLE + sx + 0.5) / n
                    y = (py * SUPERSAMPLE + sy + 0.5) / n
                    r, g, b, a = sample(x, y)
                    acc[0] += r * a
                    acc[1] += g * a
                    acc[2] += b * a
                    acc[3] += a
            alpha = acc[3]
            if alpha == 0:
                rows += bytes(4)
            else:
                rows += bytes((acc[0] // alpha, acc[1] // alpha, acc[2] // alpha, alpha // SUPERSAMPLE**2))
    return bytes(rows)


def png(size: int) -> bytes:
    """A complete PNG file for one icon size."""

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(render(size), 9))
        + chunk(b"IEND", b"")
    )


def main() -> None:
    out = Path("icons")
    out.mkdir(exist_ok=True)
    for size in SIZES:
        (out / f"icon-{size}.png").write_bytes(png(size))


if __name__ == "__main__":
    main()
