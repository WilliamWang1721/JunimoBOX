#!/usr/bin/env python3
"""Generate a Stardew-style bilingual pixel-art macOS DMG installer background PNG.

Zero external dependencies (pure Python 3 stdlib: struct + zlib) so it runs
identically both locally on macOS and on GitHub Actions runners.
Canvas: 640x400 px (matches Finder icon-view bounds {200, 120, 840, 520}).
App icon center: (170, 168), Applications alias center: (470, 168).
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
INK_MUTED = (112, 72, 40)
WHITE = (255, 255, 255)

# Minimal 5x7 ASCII bitmap font for crisp pixel text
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

# Crisp 12x12 pixel Chinese glyphs extracted from assets/pixel.ttf (zero runtime deps)
FONT_CJK_12 = {
    '将': ['000000000000', '001000011110', '001011100010', '101000100100', '011000011000', '001011100000', '001000000100', '011011111110', '101000000100', '001001000100', '001000100100', '001000001100'],
    '拖': ['000000000000', '001001000000', '001001111110', '111110010000', '001010010110', '001001011010', '001001110010', '001111010010', '111001010110', '001001010000', '001001000010', '011000111110'],
    '入': ['000000000000', '000100000000', '000010000000', '000001000000', '000001000000', '000010100000', '000010100000', '000100010000', '000100010000', '001000001000', '010000000100', '100000000010'],
    '应': ['000000000000', '000000100000', '011111111110', '010000000000', '010001000100', '010101000100', '010100100100', '010010100100', '010010001000', '010000001000', '010000010000', '101111111110'],
    '用': ['000000000000', '011111111100', '010001000100', '010001000100', '011111111100', '010001000100', '010001000100', '011111111100', '010001000100', '010001000100', '010001000100', '100001001100'],
    '程': ['000000000000', '000101111100', '111001000100', '001001000100', '001001111100', '111100000000', '001011111110', '011000010000', '011101111100', '101000010000', '001000010000', '001011111110'],
    '序': ['000000000000', '000000100000', '011111111110', '010000000000', '010111111100', '010000001000', '010001010000', '011111111110', '010000100010', '010000100100', '010000100000', '100011100000'],
    '文': ['000000000000', '000010000000', '000001000000', '111111111110', '001000001000', '001000001000', '000100010000', '000100010000', '000010100000', '000001000000', '000110110000', '111000001110'],
    '件': ['000000000000', '001010010000', '001010010000', '010011111110', '010100010000', '110000010000', '010000010000', '010111111110', '010000010000', '010000010000', '010000010000', '010000010000'],
    '夹': ['000000000000', '000001000000', '011111111100', '000001000000', '001001001000', '000101010000', '000001000000', '111111111110', '000010100000', '000100010000', '001000001000', '110000000110'],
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

    def draw_mixed_cjk(self, text: str, cx: int, y: int, col):
        """Draw mixed 12x12 CJK + 5x7 ASCII pixel text centered at `cx`."""
        widths = []
        for ch in text:
            if ch in FONT_CJK_12:
                widths.append(13)
            elif ch == ' ':
                widths.append(5)
            else:
                widths.append(7)
        total_w = sum(widths) - 1
        gx = cx - total_w // 2
        for ch, adv in zip(text, widths):
            if ch in FONT_CJK_12:
                glyph = FONT_CJK_12[ch]
                for r, row in enumerate(glyph):
                    for c, bit in enumerate(row):
                        if bit == '1':
                            self.rect(gx + c, y + r, 1, 1, col)
            elif ch != ' ':
                glyph = FONT_5X7.get(ch, FONT_5X7[' '])
                for r, row in enumerate(glyph):
                    for c, bit in enumerate(row):
                        if bit == '1':
                            self.rect(gx + c, y + 3 + r, 1, 1, col)
            gx += adv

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
            raw.append(0)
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

    # 1. Stepped pixel-art sky bands + clouds
    band_h = 8
    for y in range(0, H, band_h):
        t = min(1.0, y / 280.0)
        col = (
            int(SKY_TOP[0] + (SKY_BOT[0] - SKY_TOP[0]) * t),
            int(SKY_TOP[1] + (SKY_BOT[1] - SKY_TOP[1]) * t),
            int(SKY_TOP[2] + (SKY_BOT[2] - SKY_TOP[2]) * t),
        )
        c.rect(0, y, W, band_h, col)

    for cx, cy, cw in [(46, 16, 66), (484, 14, 84), (275, 10, 58)]:
        c.rect(cx, cy + 6, cw, 12, CLOUD)
        c.rect(cx + 8, cy, cw - 16, 10, CLOUD)

    # 2. Meadow grass & soil strip at bottom
    c.rect(0, 352, W, 8, GRASS_HI)
    c.rect(0, 360, W, 16, GRASS_MID)
    c.rect(0, 376, W, 6, GRASS_DARK)
    c.rect(0, 382, W, 6, SOIL_TOP)
    c.rect(0, 388, W, 12, SOIL_MID)

    for gx in range(8, W - 8, 16):
        c.rect(gx, 348, 4, 4, GRASS_HI)
    for fx, fcol in [(36, FLOWER_PINK), (92, FLOWER_YEL), (540, FLOWER_PINK), (596, FLOWER_YEL)]:
        c.rect(fx, 362, 4, 4, fcol)
        c.rect(fx - 4, 358, 4, 4, fcol)
        c.rect(fx + 4, 358, 4, 4, fcol)
        c.rect(fx, 354, 4, 4, fcol)
        c.rect(fx, 358, 4, 4, WHITE)

    # 3. Main Stardew carved wooden parchment board
    c.wood_panel(22, 18, W - 44, 328, PARCHMENT)

    for py in range(38, 336, 12):
        for px in range(42, W - 42, 12):
            if (px + py) % 24 == 0:
                c.rect(px, py, 2, 2, PARCHMENT_DIM)

    # 4. Top header wooden ribbon: "JunimoBOX"
    c.rect(206, 34, 228, 36, WOOD_OUTLINE)
    c.rect(209, 37, 222, 30, WOOD_MID)
    c.rect(209, 37, 222, 3, WOOD_LIGHT)
    c.rect(209, 64, 222, 3, WOOD_DARK)
    c.draw_text("JunimoBOX", 320, 42, 3, GOLD_HI, shadow=WOOD_OUTLINE)

    # 5. Generous recessed pixel slots for App icon (170, 168) and Applications (470, 168)
    # 112px icon spans y=112..224; Finder 13pt filename label sits at y~230..250 -> fits cleanly inside y=92..264!
    for sx in (84, 384):
        c.rect(sx, 92, 172, 172, PARCHMENT_SHADE)
        c.rect(sx + 3, 95, 166, 166, PARCHMENT_HI)
        for nx, ny in [(sx + 6, 98), (sx + 162, 98), (sx + 6, 254), (sx + 162, 254)]:
            c.rect(nx, ny, 4, 4, PARCHMENT_SHADE)

    # 6. Bold pixel-art golden right arrow centered between the two slots (x=274..366, y=172)
    ay = 172
    c.rect(274, ay - 12, 50, 24, WOOD_OUTLINE)
    for step in range(26):
        half_h = 24 - step
        if half_h > 0:
            c.rect(322 + step, ay - half_h, 2, half_h * 2, WOOD_OUTLINE)
    c.rect(278, ay - 8, 48, 16, GOLD_MID)
    c.rect(278, ay - 8, 48, 4, GOLD_HI)
    c.rect(278, ay + 4, 48, 4, GOLD_LO)
    for step in range(20):
        half_h = 18 - step
        if half_h > 0:
            c.rect(324 + step, ay - half_h, 2, half_h * 2, GOLD_MID)
            c.rect(324 + step, ay - half_h, 2, min(4, half_h), GOLD_HI)

    # 7. Two cheerful pixel Junimos flanking the instruction strip
    c.draw_junimo(44, 286, 3, JUNIMO_G, JUNIMO_GH)
    c.draw_junimo(566, 286, 3, JUNIMO_Y, JUNIMO_YH)

    # 8. Wide bilingual installation instruction ribbon (inner width 456px; English line is 358px, CJK line is 207px)
    c.rect(90, 276, 460, 50, WOOD_OUTLINE)
    c.rect(92, 278, 456, 46, PARCHMENT_DIM)
    c.rect(94, 280, 452, 42, PARCHMENT_HI)
    c.draw_text("Drag JunimoBOX to Applications", 320, 285, 2, INK)
    c.draw_mixed_cjk("将 JunimoBOX 拖入应用程序文件夹", 320, 305, INK_MUTED)

    c.save_png(out_path)


if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "dist/dmg_background.png"
    build_background(target)
    print(f"Generated DMG background: {target}")
