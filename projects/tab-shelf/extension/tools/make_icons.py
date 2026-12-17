"""Draws the Tab Shelf toolbar icon (a graphite rounded square with a row of
three tabs on a shelf, the same picture as the shelf's favicon.svg) as PNGs
at 16, 32, 48 and 128 px. Standard library only.

Run from the extension folder:  uv run --no-project python tools/make_icons.py
"""

from __future__ import annotations

import struct
import zlib
from pathlib import Path

SIZES = (16, 32, 48, 128)
SUPERSAMPLE = 4
# Shapes are drawn on a 32-unit grid, like crates/shelf-worker/assets/favicon.svg.
GRID = 32.0
GRAPHITE = (0x2C, 0x2C, 0x2E)
WHITE = (0xFF, 0xFF, 0xFF)
BACK_TAB_ALPHA = 0.45

Point = tuple[float, float]


def quad(p0: Point, ctrl: Point, p1: Point, steps: int = 8) -> list[Point]:
    """Points along a quadratic Bezier from p0 (excluded) to p1."""
    points = []
    for i in range(1, steps + 1):
        t = i / steps
        u = 1 - t
        points.append(
            (
                u * u * p0[0] + 2 * u * t * ctrl[0] + t * t * p1[0],
                u * u * p0[1] + 2 * u * t * ctrl[1] + t * t * p1[1],
            )
        )
    return points


def tab(left: float, right: float, top: float, inset: float, bend: float) -> list[Point]:
    """A browser-tab outline standing on y = 21.5: slanted sides, rounded top.

    `inset` is how far each side leans in between the base and the start of
    the curve; `bend` is the size of the rounded top corners.
    """
    base = 21.5
    side_top = top + bend
    a = (left, base)
    b = (left + inset, side_top)
    c = (left + inset + bend + 0.4, top)
    d = (right - inset - bend - 0.4, top)
    e = (right - inset, side_top)
    f = (right, base)
    return [a, b, *quad(b, (b[0] + 0.4, top), c), d, *quad(d, (e[0] - 0.4, top), e), f]


# The same outlines as favicon.svg's three paths.
BACK_TABS = (tab(4.8, 15.8, 12.0, 2.0, 1.6), tab(16.2, 27.2, 12.0, 2.0, 1.6))
FRONT_TAB = tab(10.0, 22.0, 9.0, 2.1, 1.8)


def inside_polygon(x: float, y: float, polygon: list[Point]) -> bool:
    """Even-odd ray casting."""
    inside = False
    j = len(polygon) - 1
    for i, (xi, yi) in enumerate(polygon):
        xj, yj = polygon[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            inside = not inside
        j = i
    return inside


def inside_rounded_rect(x: float, y: float, x0: float, y0: float, x1: float, y1: float, r: float) -> bool:
    """True if (x, y) lies inside the rectangle with corner radius r."""
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return x0 <= x <= x1 and y0 <= y <= y1 and (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def sample(x: float, y: float) -> tuple[int, int, int, int]:
    """Colour (RGBA) of the icon at unit coordinates (x, y)."""
    gx, gy = x * GRID, y * GRID
    if not inside_rounded_rect(gx, gy, 1.0, 1.0, 31.0, 31.0, 7.5):
        return (0, 0, 0, 0)
    if inside_polygon(gx, gy, FRONT_TAB) or inside_rounded_rect(gx, gy, 4.0, 21.0, 28.0, 24.2, 1.6):
        return (*WHITE, 255)
    if any(inside_polygon(gx, gy, back) for back in BACK_TABS):
        r, g, b = (round(c + (w - c) * BACK_TAB_ALPHA) for c, w in zip(GRAPHITE, WHITE))
        return (r, g, b, 255)
    return (*GRAPHITE, 255)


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
