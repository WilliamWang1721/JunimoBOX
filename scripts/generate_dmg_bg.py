#!/usr/bin/env python3
"""Generate a Stardew-style pixel-art macOS DMG installer background PNG.

Zero external dependencies (pure Python 3 stdlib: struct + zlib) so it runs
identically both locally on macOS and on GitHub Actions runners.
Canvas: 640x400 px (matches Finder icon-view bounds {200, 120, 840, 520}).
App icon center: (170, 195), Applications alias center: (470, 195).
"""

import os
import struct
import sys
import zlib

W, H = 640, 400

# Stardew pixel palette (R, G, B)
WOOD_OUTLINE = (61, 31, 13)
WOOD_DARK = (92, 50, 24)
WOOD_MID = (139, 79, 36)
WOOD_LIGHT = (176, 111, 56)
PARCHMENT = (246, 227, 180)
PARCHMENT_HI = (252, 240, 206)
PARCHMENT_DIM = (232, 207, 152)
PARCHMENT_SHADE = (214, 184, 126)
SKY_TOP = (120, 184, 232)
SKY_BOT = (174, 218, 245)
GRASS_HI = (116, 188, 66)
GRASS_MID = (86, 158, 52)
GRASS_DARK = (62, 122, 38)
SOIL_TOP = (158, 102, 54)
SOIL_MID = (128, 78, 38)
GOLD_HI = (255, 226, 112)
GOLD_MID = (232, 184, 56)
GOLD_LO = (188, 132, 28)
JUNIMO_G = (76, 158, 52)
JUNIMO_GH = (126, 212, 86)
JUNIMO_Y = (238, 194, 62)
JUNIMO_YH = (255, 232, 126)
FLOWER_PINK = (242, 138, 168)
FLOWER_YEL = (255, 224, 92)
CLOUD = (248, 250, 252)
INK = (68, 38, 18)
WHITE = (255, 255, 255)

# Minimal 5x7 uppercase/ASCII bitmap font for crisp pixel text
FONT_5X7 = {
    'A': ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    'B': ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
    'C': ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
    'D': ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
    'E': ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    'F': ["11111", "10000", "10000", "11110", "10000", "10000", "10000"],
    'G': ["01110", "10001", "10000", "10111", "10001", "10001", "01110"],
    'H': ["10001", "10001", "10001", "11111", "10001", "10001", "10001"],
    'I': ["01110", "00100", "00100", "00100", "00100", "00100", "01110"],
    'J': ["00111", "00010", "00010", "00010", "10010", "10010", "01100"],
    'K': ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    'L': ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    'M': ["10001", "11011", "10101", "10001", "10001", "10001", "10001"],
    'N': ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
    'O': ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
    'P': ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
    'R': ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    'S': ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    'T': ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
    'U': ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
    'V': ["10001", "10001", "10001", "10001", "01010", "01010", "00100"],
    'W': ["10001", "10001", "10001", "10001", "10101", "11011", "10001"],
    'X': ["10001", "10001", "01010", "00100", "01010", "10001", "10001"],
    'Y': ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
    'a': ["00000", "00000", "01110", "00001", "01111", "10001", "01111"],
    'c': ["00000", "00000", "01110", "10000", "10000", "10001", "01110"],
    'd': ["00001", "00001", "01111", "10001", "10001", "10001", "01111"],
    'e': ["00000", "00000", "01110", "10001", "11111", "10000", "01110"],
    'g': ["00000", "00000", "01111", "10001", "01111", "00001", "01110"],
    'i': ["00100", "00000", "01100", "00100", "00100", "00100", "01110"],
    'l': ["01100", "00100", "00100", "00100", "00100", "00100", "01110"],
    'm': ["00000", "00000", "11010", "10101", "10101", "10001", "10001"],
    'n': ["00000", "00000", "10110", "11001", "10001", "10001", "10001"],
    'o': ["00000", "00000", "01110", "10001", "10001", "10001", "01110"],
    'p': ["00000", "00000", "11110", "10001", "11110", "10000", "10000"],
    'r': ["00000", "00000", "10110", "11001", "10000", "10000", "10000"],
    's': ["00000", "00000", "01111", "10000", "01110", "00001", "11110"],
    't': ["00100", "00100", "01110", "00100", "00100", "00101", "00010"],
    'u': ["00000", "00000", "10001", "10001", "10001", "10011", "01101"],
    ' ': ["00000"] * 7,
    '>': ["10000", "01000", "00100", "00010", "00100", "01000", "10000"],
    '.': ["00000", "00000", "00000", "00000", "00000", "01100", "01100"],
}

JUNIMO_SPRITE = [
    "....BBGG..",
    "....B.....",
    "..GGGGGG..",
    ".GHHGGGGG.",
    ".GGGGGGGG.",
    "GGKGGGGKGG",
    "GGrGGGGrGG",
    ".GGGGGGGG.",
    "..G....G..",
    "..G....G..",
]


class Canvas:
    def __init__(self, w: int, h: int):
        self.w = w
        self.h = h
        self.buf = bytearray(w * h * 3)

    def set_px(self, x: int, y: int, col):
        if 0 <= x < self.w and 0 <= y < self.h:
            i = (y * self.w + x) * 3
            self.buf[i] = col[0]
            self.buf[i + 1] = col[1]
            self.buf[i + 2] = col[2]

    def rect(self, x: int, y: int, w: int, h: int, col):
        x0 = max(0, x)
        y0 = max(0, y)
        x1 = min(self.w, x + w)
        y1 = min(self.h, y + h)
        r, g, b = col
        row_bytes = bytes([r, g, b]) * max(0, x1 - x0)
        for yy in range(y0, y1):
            start = (yy * self.w + x0) * 3
            self.buf[start : start + len(row_bytes)] = row_bytes

    def wood_panel(self, x: int, y: int, w: int, h: int, fill):
        self.rect(x, y, w, h, WOOD_OUTLINE)
        self.rect(x + 3, y + 3, w - 6, h - 6, WOOD_MID)
        self.rect(x + 3, y + 3, w - 6, 3, WOOD_LIGHT)
        self.rect(x + 3, y + h - 6, w - 6, 3, WOOD_DARK)
        self.rect(x + 7, y + 7, w - 14, h - 14, WOOD_OUTLINE)
        self.rect(x + 10, y + 10, w - 20, h - 20, fill)
        self.rect(x + 10, y + 10, w - 20, 3, PARCHMENT_HI)
        self.rect(x + 10, y + h - 13, w - 20, 3, PARCHMENT_DIM)
        # Corner rivets
        for rx, ry in [(x + 4, y + 4), (x + w - 8, y + 4), (x + 4, y + h - 8), (x + w - 8, y + h - 8)]:
            self.rect(rx, ry, 4, 4, GOLD_MID)
            self.rect(rx, ry, 2, 2, GOLD_HI)

    def draw_text(self, text: str, cx: int, y: int, scale: int, col, shadow=None):
        total_w = len(text) * 6 * scale - scale
        x0 = cx - total_w // 2
        for idx, ch in enumerate(text):
            glyph = FONT_5X7.get(ch, FONT_5X7[' '])
            gx = x0 + idx * 6 * scale
            for r, row in enumerate(glyph):
                for c, bit in enumerate(row):
                    if bit == '1':
                        if shadow:
                            self.rect(gx + c * scale + scale, y + r * scale + scale, scale, scale, shadow)
                        self.rect(gx + c * scale, y + r * scale, scale, scale, col)

    def draw_junimo(self, x: int, y: int, scale: int, body, hi):
        cmap = {
            'B': WOOD_DARK,
            'G': body,
            'H': hi,
            'K': WOOD_OUTLINE,
            'r': FLOWER_PINK,
        }
        for r, row in enumerate(JUNIMO_SPRITE):
            for c, ch in enumerate(row):
                col = cmap.get(ch)
                if col:
                    self.rect(x + c * scale, y + r * scale, scale, scale, col)

    def save_png(self, path: str):
        os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
        raw = bytearray()
        stride = self.w * 3
        for y in range(self.h):
            raw.append(0)  # filter type 0 (None)
            start = y * stride
            raw.extend(self.buf[start : start + stride])

        def chunk(tag: bytes, data: bytes) -> bytes:
            return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

        ihdr = struct.pack(">IIBBBBB", self.w, self.h, 8, 2, 0, 0, 0)
        idat = zlib.compress(bytes(raw), 9)
        png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")
        with open(path, "wb") as f:
            f.write(png)


def build_background(out_path: str):
    c = Canvas(W, H)

    # 1. Stardew sky backdrop + clouds
    for y in range(H):
        t = min(1.0, y / 280.0)
        col = (
            int(SKY_TOP[0] + (SKY_BOT[0] - SKY_TOP[0]) * t),
            int(SKY_TOP[1] + (SKY_BOT[1] - SKY_TOP[1]) * t),
            int(SKY_TOP[2] + (SKY_BOT[2] - SKY_TOP[2]) * t),
        )
        c.rect(0, y, W, 1, col)

    # Pixel clouds
    for cx, cy, cw in [(46, 22, 66), (480, 18, 84), (275, 14, 58)]:
        c.rect(cx, cy + 6, cw, 12, CLOUD)
        c.rect(cx + 8, cy, cw - 16, 10, CLOUD)

    # 2. Meadow grass & soil strip at bottom
    c.rect(0, 344, W, 8, GRASS_HI)
    c.rect(0, 352, W, 18, GRASS_MID)
    c.rect(0, 370, W, 8, GRASS_DARK)
    c.rect(0, 378, W, 8, SOIL_TOP)
    c.rect(0, 386, W, 14, SOIL_MID)

    # Grass blades & tiny pixel flowers along bottom
    for gx in range(8, W - 8, 16):
        c.rect(gx, 340, 4, 4, GRASS_HI)
    for fx, fcol in [(36, FLOWER_PINK), (92, FLOWER_YEL), (540, FLOWER_PINK), (596, FLOWER_YEL)]:
        c.rect(fx, 356, 4, 4, fcol)
        c.rect(fx - 4, 352, 4, 4, fcol)
        c.rect(fx + 4, 352, 4, 4, fcol)
        c.rect(fx, 348, 4, 4, fcol)
        c.rect(fx, 352, 4, 4, WHITE)

    # 3. Main Stardew carved wooden parchment board
    c.wood_panel(26, 24, W - 52, 314, PARCHMENT)

    # Subtle woven parchment pixel dots so the canvas never feels flat/blank
    for py in range(44, 326, 12):
        for px in range(46, W - 46, 12):
            if (px + py) % 24 == 0:
                c.rect(px, py, 2, 2, PARCHMENT_DIM)

    # 4. Top header wooden ribbon: "JunimoBOX"
    c.rect(206, 40, 228, 36, WOOD_OUTLINE)
    c.rect(209, 43, 222, 30, WOOD_MID)
    c.rect(209, 43, 222, 3, WOOD_LIGHT)
    c.rect(209, 70, 222, 3, WOOD_DARK)
    c.draw_text("JunimoBOX", 320, 48, 3, GOLD_HI, shadow=WOOD_OUTLINE)

    # 5. Recessed pixel slots under App icon (170, 195) and Applications (470, 195)
    for sx in (96, 396):
        c.rect(sx, 114, 148, 152, PARCHMENT_SHADE)
        c.rect(sx + 3, 117, 142, 146, PARCHMENT_HI)
        # Pixel corner notches
        for nx, ny in [(sx + 6, 120), (sx + 138, 120), (sx + 6, 256), (sx + 138, 256)]:
            c.rect(nx, ny, 4, 4, PARCHMENT_SHADE)

    # 6. Bold pixel-art golden right arrow in the center (x=270..370, y=190)
    ay = 190
    # Outer wood outline
    c.rect(270, ay - 12, 54, 24, WOOD_OUTLINE)
    for step in range(28):
        half_h = 26 - step
        if half_h > 0:
            c.rect(322 + step, ay - half_h, 2, half_h * 2, WOOD_OUTLINE)
    # Inner gold fill
    c.rect(274, ay - 8, 52, 16, GOLD_MID)
    c.rect(274, ay - 8, 52, 4, GOLD_HI)
    c.rect(274, ay + 4, 52, 4, GOLD_LO)
    for step in range(22):
        half_h = 20 - step
        if half_h > 0:
            c.rect(324 + step, ay - half_h, 2, half_h * 2, GOLD_MID)
            c.rect(324 + step, ay - half_h, 2, min(4, half_h), GOLD_HI)

    # 7. Two cheerful pixel Junimos perched on the bottom corners of the board
    c.draw_junimo(48, 286, 4, JUNIMO_G, JUNIMO_GH)
    c.draw_junimo(552, 286, 4, JUNIMO_Y, JUNIMO_YH)

    # 8. Bottom installation instruction strip
    c.rect(144, 290, 352, 28, PARCHMENT_DIM)
    c.rect(146, 292, 348, 24, PARCHMENT_HI)
    c.draw_text("Drag JunimoBOX to Applications", 320, 297, 2, INK)

    c.save_png(out_path)


if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "dist/dmg_background.png"
    build_background(target)
    print(f"Generated DMG background: {target}")
