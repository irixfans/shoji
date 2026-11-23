# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "pillow"]
# ///
"""Throwaway spike: draw the O2 PROM 4.18 System Maintenance Menu from the PROM's own bytes.

  uv run render-menu.py IMAGE.bin|ip32prom.image [REFERENCE.png]

Reads the firmware segment, rebuilds the palette, gradient, fonts, icons and logo from it, draws
the menu at 1280x1024 and, given a QEMU screendump of the stock PROM menu, prints how many pixels
differ (the mouse-pointer corner is ignored). Positions are the spike's measured ones (see note).
"""
import struct, sys
import numpy as np
from PIL import Image

raw = open(sys.argv[1], "rb").read()
flash = raw[0x100:] if raw[:4] == b"PROM" else raw
B = 0x81000000

def segment(name):                          # SHDR segments sit on 0x100 boundaries
    for o in range(0, len(flash), 0x100):
        if flash[o + 8:o + 12] == b"SHDR" and flash[o + 0x14:o + 0x14 + flash[o + 0x10]] == name:
            n = struct.unpack(">I", flash[o + 12:o + 16])[0]
            return flash[o:o + n]
    raise SystemExit("no segment " + name.decode())

seg = segment(b"firmware")
# Three chunks {addr,len}: the first starts at segment offset 0, each later record is 8 bytes
# in front of its data, so rodata is +8 and data +0x10 from the address-minus-base offset.
def foff(a):
    return a - B if a < 0x81048e70 else a - B + 8 if a < 0x81054100 else a - B + 0x10
u32 = lambda a: struct.unpack(">I", seg[foff(a):foff(a) + 4])[0]
u16 = lambda a: struct.unpack(">H", seg[foff(a):foff(a) + 2])[0]
u8 = lambda a: seg[foff(a)]
s8 = lambda a: struct.unpack(">b", seg[foff(a):foff(a) + 1])[0]
def cstr(a):
    o = foff(a); return seg[o:seg.index(b"\0", o)].decode("latin1")

def bitmap(addr, w, h):                     # 1bpp, MSB left, rows of ceil(w/16) halfwords, bottom row first
    per = (w + 15) // 16
    rows = []
    for r in range(h):
        v = 0
        for k in range(per):
            v = (v << 16) | u16(addr + 2 * (r * per + k))
        rows.append([(v >> (per * 16 - 1 - i)) & 1 for i in range(w)])
    return np.array(rows[::-1], np.uint8).reshape(h, w)

# Palette: ops[2] calls in the routine at 0x81030270 (indices 0x60..0xff are a computed ramp).
PAL = {0: (0, 0, 0), 1: (255, 0, 0), 2: (0, 255, 0), 3: (255, 255, 0), 4: (0, 0, 255), 5: (255, 0, 255), 6: (0, 255, 255),
       7: (240, 240, 240), 0x23: (42, 42, 42), 0x24: (85, 85, 85), 0x25: (128, 128, 128), 0x26: (170, 170, 170),
       0x27: (213, 213, 213), 0x30: (255, 255, 0), 0x31: (75, 0, 131), 0x32: (95, 95, 146), 0x33: (85, 85, 85),
       0x34: (198, 113, 113), 0x35: (113, 198, 113), 0x36: (142, 142, 56), 0x37: (113, 113, 198), 0x38: (142, 56, 142),
       0x39: (56, 131, 131), 0x3A: (170, 170, 170), 8: (127, 158, 191), 9: (96, 96, 112), 10: (96, 96, 112),
       0xE: (64, 64, 192), 0x14: (85, 85, 213), 0x15: (128, 128, 255), 0x16: (85, 213, 213), 0x17: (128, 255, 255),
       0x18: (85, 213, 85), 0x19: (128, 255, 128), 0x1A: (213, 85, 213), 0x1B: (255, 128, 255), 0x1C: (213, 85, 85),
       0x1D: (255, 128, 128), 0x1E: (194, 142, 142), 0x1F: (142, 99, 99), 0x20: (113, 113, 198)}
for i in range(160):
    PAL[0x60 + i] = ((0x5F0000 + 0x8199 * i) >> 16, (0x5F0000 + 0xB800 * i) >> 16, (0x8F0000 + 0xB333 * i) >> 16)

# Fonts: runtime table at 0x810717d8 is filled by 0x81032834 {bitmap base, entry table, height, descent}.
FONTS = [(0x8105B970, 0x8105CA0C), (0x8105CFFC, 0x8105D054), (0x8105D08C, 0x8105DFEC), (0x8105E2E4, 0x8105EA08)]
def glyph(font, ch):                        # entry {off,w,h,xo,yo,adv} = 8 bytes at tbl+8*(ch-0x20)
    bm, tbl = FONTS[font]; e = tbl + 8 * (ord(ch) - 0x20)
    off, w, h, xo, yo, adv = u16(e), u8(e + 2), u8(e + 3), s8(e + 4), s8(e + 5), u16(e + 6)
    return (bitmap(bm + 2 * off, w, h) if w and h else None), xo, yo, adv

cv = np.zeros((1024, 1280), np.int32)
def put(bm, x, y, val):                     # bm top-first, (x,y) = top-left on screen
    ys, xs = np.nonzero(bm); cv[ys + y, xs + x] = val
def text(font, s, x, ybase, val):
    for ch in s:
        bm, xo, yo, adv = glyph(font, ch)
        if bm is not None: put(bm, x + xo, ybase - yo - bm.shape[0], val)
        x += adv

def icon(addr, x0, top):                    # layers {colour,x,y,w,h,ptr}, y up from the icon's bottom edge
    w, h, ox, oy, lp = [u32(addr + 4 * i) for i in range(5)]
    oy = struct.unpack(">i", struct.pack(">I", oy))[0]
    X = x0 + ((49 - w + 1) >> 1); ybot = top + 49 - ((49 - h + 1) >> 1)
    while u32(lp + 0x14):
        col, lx, ly, lw, lh, ptr = [u32(lp + 4 * i) for i in range(6)]
        put(bitmap(ptr, lw, lh), X + ox + lx, ybot - ly - oy - lh + 1, col); lp += 0x18

def button(x0, top, ic):                    # 50x50 raised button, shade tables at 0x8105f5d4 / 0x8105f5e0
    cv[top:top + 50, x0:x0 + 50] = 0x26
    dark = [u8(0x8105F5E0 + i) for i in range(4)]; light = [u8(0x8105F5D4 + i) for i in range(4)]
    for k in range(4): cv[top + 49 - k, x0 + k:x0 + 50 - k] = dark[k]
    for k in range(4): cv[top + k:top + 50 - k, x0 + 49 - k] = dark[k]
    for k in range(4): cv[top + k:top + 50 - k, x0 + k] = light[k]
    for k in range(4): cv[top + k, x0 + k:x0 + 50 - k] = light[k]
    icon(ic, x0, top)

def rle(foff_, w, h):                       # rows of alternating gap/run bytes, bottom row first
    img = np.zeros((h, w), np.uint8); p = foff_
    for r in range(h):
        x = 0; fg = False
        while x < w:
            n = seg[p]; p += 1
            if fg and n: img[r, x:x + n] = 1
            x += n; fg = not fg
    return img[::-1]

step = 0xA00000 // 1023                     # background ramp, one palette entry per scanline
for y in range(1024): cv[y, :] = min(0xFF, 0x60 + (((1024 - y) * step) >> 16))
logo = rle(0x5ED14, 494, 237)               # segment offset of the O2 logo run-lengths
put(logo, 540, 722, 0x32); put(logo, 530, 708, 0x31)
seq = []; a = 0x8105FFBC
while u8(a) != 0xFF: seq.append(u8(a)); a += 1
x = 670                                     # "Silicon Graphics Computer Systems": 8-byte entries at 0x8105ff24
for i in seq:
    e = 0x8105FF24 + 8 * i; off, w, h, xo, yo, adv = u16(e), u8(e + 2), u8(e + 3), s8(e + 4), s8(e + 5), u16(e + 6)
    if i and w and h: put(bitmap(0x8105FC90 + 2 * off, w, h), x + xo, 975 - yo - h, 0x30)
    x += adv
text(2, cstr(0x810540B0), 155, 831, 0x32); text(2, cstr(0x810540B0), 150, 825, 0x31)
labels = ["Start System", "Install System Software", "Run Diagnostics", "Recover System", "Enter Command Monitor", "Select Keyboard Layout"]
icons = [0x81057498, 0x810578A0, 0x81057BD4, 0x81057F70, 0x81058320, 0x81058630]
for k in range(6):
    button(150, 129 + 75 * k, icons[k]); text(2, labels[k], 210, 164 + 75 * k, 0)

lut = np.zeros((256, 3), np.uint8)
for k, v in PAL.items(): lut[k] = v
out = lut[cv]; Image.fromarray(out).save("rendered-menu.png")
if len(sys.argv) > 2:
    ref = np.array(Image.open(sys.argv[2]).convert("RGB"))
    d = (out != ref).any(axis=2); d[:22, :16] = False
    print("differing pixels:", int(d.sum()), "of", d.size)
