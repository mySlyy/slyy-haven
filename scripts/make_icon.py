#!/usr/bin/env python3
"""Draw the Slyy Haven app icon: the Slyy family's white tile and blue dot
(same grid as Slyy Mailr) with a shield. Needs Pillow; run it only to change
the icon, the result is in the repository.

usage: scripts/make_icon.py macos/Resources/AppIcon.icns [preview.png]
"""
import io
import struct
import sys

from PIL import Image, ImageDraw, ImageFilter

BLUE = (43, 59, 255, 255)  # Slyy blue, #2B3BFF
WHITE = (255, 255, 255, 255)
SCALE = 4  # supersampling


def shield(size: float, cx: float, cy: float) -> list[tuple[float, float]]:
    """Outline of a shield, `size` high: flat shoulders, sides that curve to a tip."""
    w, h = size * 0.82, size
    top, points = cy - h / 2, []
    right = [(0, 0), (0.22, 0.11), (0.5, 0.12)]  # tip of the top edge to the shoulder
    for i in range(61):
        t = i / 60
        x = 2 * (1 - t) * t * right[1][0] + t * t * right[2][0]
        y = 2 * (1 - t) * t * right[1][1] + t * t * right[2][1]
        points.append((x, y))
    for i in range(201):  # shoulder down to the bottom tip
        t = i / 200
        c = [(0.5, 0.12), (0.5, 0.62), (0.34, 0.86), (0, 1)]
        b = [(1 - t) ** 3, 3 * (1 - t) ** 2 * t, 3 * (1 - t) * t * t, t**3]
        points.append(tuple(sum(k * p[a] for k, p in zip(b, c)) for a in (0, 1)))
    points += [(-x, y) for x, y in reversed(points)]
    return [(cx + x * w, top + y * h) for x, y in points]


def tile(px: int, lower: float = 0) -> tuple[list[float], float]:
    """Apple's grid: the box of the 824/1024 tile, moved down by `lower`, and its corner radius."""
    unit = px / 1024
    return [100 * unit, (100 + lower) * unit, 924 * unit, (924 + lower) * unit], 185 * unit


def icon(px: int) -> Image.Image:
    shadow = Image.new("L", (px, px), 0)
    box, radius = tile(px, lower=12)
    ImageDraw.Draw(shadow).rounded_rectangle(box, radius=radius, fill=70)
    shadow = shadow.filter(ImageFilter.GaussianBlur(18 * px / 1024))
    result = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    # Steps of 3/255 cannot be seen in the shadow, but make the file much smaller.
    result.putalpha(shadow.point(lambda a: a // 3 * 3))

    s = px * SCALE
    front = Image.new("RGBA", (s, s), (255, 255, 255, 0))
    d = ImageDraw.Draw(front)
    box, radius = tile(s)
    d.rounded_rectangle(box, radius=radius, fill=WHITE, outline=(226, 226, 226, 255), width=max(1, round(s / 512)))
    dot, c = (box[2] - box[0]) * 0.66, s / 2
    d.ellipse([c - dot / 2, c - dot / 2, c + dot / 2, c + dot / 2], fill=BLUE)
    line = dot * 0.05 * (1.5 if px <= 64 else 1)
    outline = shield(dot * 0.5, c, c + dot * 0.01)
    d.line(outline + outline[:2], fill=WHITE, width=round(line), joint="curve")
    for x, y in outline:
        d.ellipse([x - line / 2, y - line / 2, x + line / 2, y + line / 2], fill=WHITE)
    result.alpha_composite(front.resize((px, px), Image.LANCZOS))
    return result


def main() -> None:
    chunks = b""
    # Each size once; macOS scales the few it does not find. No entry for 16 pixels:
    # macOS does not read a PNG there and shows noise.
    for kind, px in [("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic13", 256), ("ic14", 512), ("ic10", 1024)]:
        png = io.BytesIO()
        icon(px).save(png, "PNG", optimize=True)
        chunks += kind.encode() + struct.pack(">I", len(png.getvalue()) + 8) + png.getvalue()
    with open(sys.argv[1], "wb") as f:
        f.write(b"icns" + struct.pack(">I", len(chunks) + 8) + chunks)
    if len(sys.argv) > 2:
        icon(512).save(sys.argv[2])


main()
