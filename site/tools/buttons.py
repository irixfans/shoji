# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=11"]
# ///
"""Draw the 88x31 footer buttons into site/src/buttons. usage: uv run buttons.py

An animated button is written as a GIF plus its first frame as a PNG, for readers who ask for less motion.
"""
import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SRC = Path(__file__).resolve().parent.parent / "src"
W, H = 88, 31

BLACK, WHITE = (0, 0, 0), (255, 255, 255)
GREY, DARK, LIGHT = (192, 192, 192), (128, 128, 128), (223, 223, 223)
NAVY, BLUE, TEAL = (0, 0, 128), (16, 132, 208), (0, 128, 128)
YELLOW, ORANGE, RED = (255, 230, 0), (255, 140, 0), (204, 0, 0)
PURPLE, VIOLET, AQUA = (61, 10, 110), (128, 80, 200), (111, 214, 214)
GOLD, GREEN, LIME = (214, 170, 60), (0, 96, 48), (64, 255, 64)

# 5x7 capitals and digits, one string per row.
FONT = {
    "A": "01110 10001 10001 11111 10001 10001 10001", "B": "11110 10001 10001 11110 10001 10001 11110",
    "C": "01110 10001 10000 10000 10000 10001 01110", "D": "11110 10001 10001 10001 10001 10001 11110",
    "E": "11111 10000 10000 11110 10000 10000 11111", "F": "11111 10000 10000 11110 10000 10000 10000",
    "H": "10001 10001 10001 11111 10001 10001 10001", "I": "111 010 010 010 010 010 111",
    "J": "00111 00010 00010 00010 00010 10010 01100", "L": "10000 10000 10000 10000 10000 10000 11111",
    "M": "10001 11011 10101 10101 10001 10001 10001", "N": "10001 11001 11001 10101 10011 10011 10001",
    "O": "01110 10001 10001 10001 10001 10001 01110", "P": "11110 10001 10001 11110 10000 10000 10000",
    "R": "11110 10001 10001 11110 10100 10010 10001", "S": "01111 10000 10000 01110 00001 00001 11110",
    "T": "11111 00100 00100 00100 00100 00100 00100", "U": "10001 10001 10001 10001 10001 10001 01110",
    "W": "10001 10001 10001 10101 10101 11011 10001", "X": "10001 10001 01010 00100 01010 10001 10001",
    "Y": "10001 10001 01010 00100 00100 00100 00100",
    "0": "01110 10001 10011 10101 11001 10001 01110", "1": "00100 01100 00100 00100 00100 00100 01110",
    "2": "01110 10001 00001 00010 00100 01000 11111", "4": "00010 00110 01010 10010 11111 00010 00010",
    "8": "01110 10001 10001 01110 10001 10001 01110",
    ".": "0 0 0 0 0 0 1", " ": "00 00 00 00 00 00 00",
}
# 3x5 for the small print; M, N and W need more columns to read.
WIDE = {"M": "10001 11011 10101 10001 10001", "N": "1001 1101 1011 1001 1001", "W": "10001 10001 10101 11011 10001"}
SMALL = {
    "A": "010101111101101", "B": "110101110101110", "C": "011100100100011", "D": "110101101101110",
    "E": "111100110100111", "F": "111100110100100", "G": "011100101101011", "H": "101101111101101",
    "I": "111010010010111", "K": "101101110101101", "L": "100100100100111", "O": "010101101101010", "P": "110101110100100", "R": "110101110101101",
    "S": "011100010001110", "T": "111010010010010", "U": "101101101101111", "V": "101101101010010",
    "X": "101101010101101", "Y": "101101010010010",
    "0": "111101101101111", "1": "010110010010111", "2": "110001010100111", "4": "101101111001001",
    "8": "111101111101111", ".": "000000000000010", " ": "000000000000000", "-": "000000111000000",
}


def glyph(ch, small):
    if small:
        if ch in WIDE:
            return WIDE[ch].split()
        bits = SMALL[ch]
        return [bits[i : i + 3] for i in range(0, 15, 3)]
    return FONT[ch].split()


def width(text, small=False, scale=1):
    return sum((len(glyph(c, small)[0]) + 1) * scale for c in text) - scale


def text(d, x, y, s, colour, small=False, scale=1, italic=False, shadow=None):
    """Draw s with its top left at (x, y); x=None centres it."""
    if x is None:
        x = (W - width(s, small, scale)) // 2
    for ch in s:
        rows = glyph(ch, small)
        for r, row in enumerate(rows):
            lean = (len(rows) - 1 - r) // 2 * italic
            for c, bit in enumerate(row):
                if bit != "1":
                    continue
                px, py = x + c * scale + lean, y + r * scale
                fill = colour[r] if isinstance(colour, list) else colour
                if shadow:
                    d.rectangle([px + 1, py + 1, px + scale, py + scale], fill=shadow)
                d.rectangle([px, py, px + scale - 1, py + scale - 1], fill=fill)
        x += (len(rows[0]) + 1) * scale



def width_of(s, font):
    return int(ImageDraw.Draw(Image.new("1", (1, 1))).textlength(s, font=font)) if font else 0


# Wine's 13 pixel strike, drawn without smoothing: the lettering of the era's buttons.
UI = ImageFont.truetype(str(SRC / "fonts" / "wine-sserif.ttf"), 13)


def ui(img, x, y, s, colour, bold=True, shadow=None, outline=None, slant=0):
    """Draw s in the 8pt UI face with its capitals' top at y; bold smears a pixel, slant shears it."""
    mask = Image.new("1", (W + 20, 16))
    d = ImageDraw.Draw(mask)
    d.fontmode = "1"
    pen = 2
    for ch in s:
        d.text((pen, 0), ch, font=UI, fill=1)
        if bold:
            d.text((pen + 1, 0), ch, font=UI, fill=1)
        pen += int(d.textlength(ch, font=UI)) + bold
    pixels = [(px - 2, py - 2) for py in range(16) for px in range(mask.width) if mask.getpixel((px, py))]
    pixels = [(px + (10 - py) * slant // 10, py) for px, py in pixels]
    draw = ImageDraw.Draw(img)
    if outline:
        draw.point([(x + px + dx, y + py + dy) for px, py in pixels for dx in (-1, 0, 1) for dy in (-1, 0, 1)], fill=outline)
    if shadow:
        draw.point([(x + px + 1, y + py + 1) for px, py in pixels], fill=shadow)
    draw.point([(x + px, y + py) for px, py in pixels], fill=colour)


BAYER = ((0, 8, 2, 10), (12, 4, 14, 6), (3, 11, 1, 9), (15, 7, 13, 5))


def dither(img, box, stops, vertical=True):
    """An ordered-dithered gradient through the colours in stops, as a 256 colour page would show it."""
    x0, y0, x1, y1 = box
    span = max((y1 - y0) if vertical else (x1 - x0), 1)
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            at = ((y - y0) if vertical else (x - x0)) / span * (len(stops) - 1)
            i = min(int(at), len(stops) - 2)
            img.putpixel((x, y), stops[i + ((at - i) * 16 > BAYER[y % 4][x % 4])])


def bevel(img, light=WHITE, dark=DARK):
    d = ImageDraw.Draw(img)
    d.line([(0, H - 1), (0, 0), (W - 1, 0)], fill=light)
    d.line([(0, H - 1), (W - 1, H - 1), (W - 1, 0)], fill=dark)


def canvas(*stops, vertical=True):
    img = Image.new("RGB", (W, H), stops[0])
    if len(stops) > 1:
        dither(img, (0, 0, W - 1, H - 1), stops, vertical)
    return img, ImageDraw.Draw(img)


def stars(img, frame, seed=(7, 3), count=14, box=(2, 2, 85, 17)):
    x, y = seed
    for i in range(count):
        x, y = (x * 37 + 11) % (box[2] - box[0]), (y * 53 + 29) % (box[3] - box[1])
        if (i + frame) % 5:
            img.putpixel((box[0] + x, box[1] + y), WHITE if (i + frame) % 3 else AQUA)


def shoji(frame):
    img, d = canvas((0, 0, 40), PURPLE, VIOLET)
    stars(img, frame)
    # shoji's own wordmark, from crates/shojiart, shrunk the way era buttons shrank their logos
    logo = Image.open(SRC / "art" / "badge.png").convert("RGBA")
    logo = logo.crop(logo.getbbox()).resize((80, 29), Image.LANCZOS)
    logo.putalpha(logo.getchannel("A").point(lambda v: 255 if v > 110 else 0))
    glint = frame * 16 - 16
    for y in range(logo.height):
        for x in range(max(glint - y // 2, 0), min(glint - y // 2 + 5, logo.width)):
            r, g, b, a = logo.getpixel((x, y))
            logo.putpixel((x, y), ((r + 255) // 2, (g + 255) // 2, (b + 200) // 2, a))
    img.paste(logo, (4, 1), logo)
    bevel(img, VIOLET, BLACK)
    return img


def boot_now(frame):
    img, d = canvas(BLACK, (0, 24, 72), (0, 110, 120))
    stars(img, 0, seed=(3, 9), count=10, box=(2, 2, 30, 20))
    # a world's edge with a comet over it
    d.ellipse([-22, 22, 46, 70], fill=(10, 60, 40), outline=LIME)
    hx, hy = frame * 7 - 4, 14 - frame * 2
    for i, colour in enumerate((WHITE, YELLOW, ORANGE, ORANGE, RED, (110, 0, 40))):
        d.point([(hx - 2 * i, hy + i // 2 + i % 2), (hx - 2 * i - 1, hy + i // 2 + i % 2)], fill=colour)
    d.rectangle([8, 9, 25, 22], fill=GREY, outline=BLACK)
    d.line([(9, 10), (24, 10)], fill=WHITE)
    d.rectangle([10, 12, 23, 19], fill=NAVY)
    d.line([(11, 13), (17, 13)], fill=WHITE)
    d.line([(11, 15), (20, 15)], fill=GREY)
    if frame % 2:
        d.rectangle([11, 17, 12, 17], fill=WHITE)
    d.rectangle([13, 23, 20, 24], fill=DARK)
    d.rectangle([10, 25, 23, 26], fill=GREY, outline=BLACK)
    ui(img, 36, 3, "BOOT NT", WHITE, shadow=BLACK)
    ui(img, 45, 16, "NOW!", YELLOW if frame % 4 else WHITE, outline=RED, slant=3)
    bevel(img, (90, 170, 180), BLACK)
    return img


def hexdump():
    img, d = canvas(WHITE, (255, 255, 224), (240, 220, 160))
    d.rectangle([5, 6, 24, 27], fill=DARK)
    d.rectangle([3, 4, 22, 25], fill=WHITE, outline=BLACK)
    for x in range(5, 22, 3):
        d.line([(x, 2), (x, 5)], fill=BLACK)
        d.point((x + 1, 2), fill=GREY)
    for y, n in zip(range(9, 24, 3), (15, 11, 14, 9, 13)):
        d.line([(5, y), (5 + n, y)], fill=BLUE)
        d.point([(x, y) for x in range(7, 5 + n, 4)], fill=WHITE)
    for i in range(13):
        d.line([(17 + i, 24 - i), (19 + i, 26 - i)], fill=YELLOW)
        d.point([(17 + i, 23 - i), (20 + i, 26 - i)], fill=BLACK)
    d.polygon([(15, 28), (17, 24), (19, 26)], fill=(230, 180, 140))
    d.point((15, 28), fill=BLACK)
    d.rectangle([29, 10, 31, 12], fill=RED)
    text(d, 36, 4, "MADE WITH", BLACK, small=True)
    ui(img, 36, 11, "hexdump", NAVY)
    text(d, 50, 23, "-C 4EVER", RED, small=True)
    bevel(img, WHITE, BLACK)
    return img


def r4400(frame):
    img, d = canvas((0, 70, 40), GREEN, (0, 40, 24))
    for y in range(3, 29, 4):
        d.line([(1, y), (6 + y % 7, y), (9 + y % 7, y + 2), (16, y + 2)], fill=(0, 140, 70))
    for i in range(6):
        for box in ([8 + i * 3, 2, 9 + i * 3, 4], [8 + i * 3, 26, 9 + i * 3, 28], [2, 7 + i * 3, 4, 8 + i * 3], [28, 7 + i * 3, 30, 8 + i * 3]):
            d.rectangle(box, fill=GOLD)
    d.rectangle([5, 5, 27, 25], fill=BLACK)
    dither(img, (6, 6, 26, 24), [(90, 90, 104), (40, 40, 48), (14, 14, 18)])
    d.line([(6, 24), (6, 6), (26, 6)], fill=GREY)
    text(d, 9, 10, "MIPS", WHITE, small=True)
    text(d, 11, 17, "III", GOLD, small=True)
    ui(img, 36, 4, "R4400", YELLOW, shadow=BLACK)
    text(d, 35, 20, "INDY POWER", WHITE, small=True, shadow=BLACK)
    d.rectangle([79, 6, 82, 9], fill=LIME if frame % 2 else (0, 60, 0), outline=BLACK)
    bevel(img, (60, 180, 100), BLACK)
    return img


def checked():
    img, d = canvas(YELLOW)
    dither(img, (0, 0, 53, 30), [(255, 255, 160), YELLOW, ORANGE])
    dither(img, (54, 0, 87, 30), [BLUE, NAVY, (0, 0, 64)])
    ui(img, 4, 4, "MIPSEL", NAVY)
    ui(img, 66, 4, "4.0", WHITE, shadow=BLACK)
    text(d, 4, 22, "ENDIAN OK", BLACK, small=True)
    text(d, 57, 23, "CHECKED", YELLOW, small=True)
    tick = [(45, 14), (49, 12), (52, 17), (61, 3), (66, 2), (54, 20), (50, 20)]
    d.polygon([(x + 1, y + 1) for x, y in tick], fill=BLACK)
    d.polygon(tick, fill=RED, outline=WHITE)
    bevel(img, WHITE, BLACK)
    return img


def nt4():
    img, d = canvas(WHITE, LIGHT, GREY)
    # shoji's four-pane flag, from the lockup drawn by crates/shojiart
    lockup = Image.open(SRC / "art" / "flag-lockup.png").convert("RGBA")
    flag = lockup.crop((0, 0, lockup.width * 5 // 16, lockup.height))
    flag = flag.crop(flag.getbbox()).resize((27, 25), Image.NEAREST)
    img.paste(flag, (3, 3), flag)
    text(d, 35, 4, "MADE FOR", BLACK, small=True)
    ui(img, 36, 11, "NT 4.0", NAVY, shadow=WHITE)
    d.rectangle([34, 24, 83, 27], fill=NAVY)
    dither(img, (35, 25, 82, 26), [NAVY, BLUE], vertical=False)
    bevel(img, WHITE, BLACK)
    return img


def get_chd(frame):
    img, d = canvas(WHITE, LIGHT, GREY)
    cx, cy = 15, 15
    for y in range(3, 28):
        for x in range(3, 28):
            r = math.hypot(x - cx, y - cy)
            if r > 12.5:
                continue
            turn = (math.atan2(y - cy, x - cx) / math.tau * 2 + frame / 8) % 1
            colours = [(90, 90, 110), (150, 160, 190), (220, 230, 250), (180, 230, 230), (230, 200, 240), (150, 160, 190), (90, 90, 110)]
            at = turn * (len(colours) - 1)
            i = min(int(at), len(colours) - 2)
            img.putpixel((x, y), colours[i + ((at - i) * 16 > BAYER[y % 4][x % 4])])
    d.ellipse([2, 2, 28, 28], outline=BLACK)
    d.ellipse([11, 11, 19, 19], fill=LIGHT, outline=DARK)
    d.ellipse([13, 13, 17, 17], fill=WHITE, outline=BLACK)
    text(d, 33, 4, "GET THE", RED, small=True, italic=True)
    ui(img, 33, 11, "DISK", NAVY, shadow=WHITE, slant=2)
    text(d, 62, 14, ".CHD", BLACK, small=True)
    d.rectangle([33, 23, 83, 27], fill=NAVY)
    d.rectangle([34, 24, 34 + frame * 7, 26], fill=LIME)
    bevel(img, WHITE, BLACK)
    return img


def viewed(frame):
    img, d = canvas(LIGHT, GREY, (160, 160, 168))
    d.rectangle([3, 3, 29, 23], fill=GREY, outline=BLACK)
    d.line([(4, 22), (4, 4), (28, 4)], fill=WHITE)
    dither(img, (7, 7, 25, 19), [(0, 160, 160), TEAL, NAVY])
    d.rectangle([9, 9, 20, 16], fill=GREY, outline=BLACK)
    d.rectangle([10, 10, 19, 11], fill=NAVY)
    d.point([(x, 18) for x in range(8, 25, 2)], fill=GREY)
    mx, my = 14 + (0, 3, 6, 3)[frame % 4], 12 + (0, 2, 3, 1)[frame % 4]
    d.polygon([(mx, my), (mx, my + 5), (mx + 1, my + 4), (mx + 3, my + 4)], fill=WHITE, outline=BLACK)
    d.rectangle([13, 24, 19, 26], fill=DARK)
    d.rectangle([8, 27, 24, 28], fill=GREY, outline=BLACK)
    d.point((26, 22), fill=LIME)
    text(d, 36, 4, "BEST VIEWED", BLACK, small=True)
    text(d, 52, 11, "AT", BLACK, small=True)
    text(d, 33, 19, "1280X1024", NAVY, shadow=WHITE)
    bevel(img, WHITE, BLACK)
    return img


def irixfans(frame):
    img, d = canvas(BLACK, (24, 0, 56), PURPLE)
    stars(img, frame, seed=(5, 2), count=8, box=(32, 2, 85, 10))
    d.ellipse([3, 3, 27, 27], fill=NAVY, outline=AQUA)
    for k in range(3):
        rx = abs(math.cos((frame / 8 + k / 3) * math.pi)) * 12
        d.ellipse([15 - rx, 3, 15 + rx, 27], outline=TEAL)
    for y in (9, 15, 21):
        half = int(math.sqrt(144 - (y - 15) ** 2))
        d.line([(15 - half, y), (15 + half, y)], fill=TEAL)
    text(d, 32, 10, "IRIX.FANS", WHITE, shadow=VIOLET)
    for i, x in enumerate(range(33, 84)):
        rainbow = (RED, ORANGE, YELLOW, LIME, AQUA, BLUE, VIOLET)
        d.point([(x, 20), (x, 21)], fill=rainbow[((i + frame * 3) // 4) % len(rainbow)])
    text(d, 40, 24, "SGI LIVES", GREY, small=True)
    bevel(img, VIOLET, BLACK)
    return img


def preview(frame):
    img, d = canvas(YELLOW)
    for y0 in (0, 25):
        for x in range(-12, W + 12, 10):
            x += frame * 5 // 4 if y0 == 0 else -(frame * 5 // 4)
            d.polygon([(x, y0), (x + 4, y0), (x - 1, y0 + 5), (x - 5, y0 + 5)], fill=BLACK)
        d.line([(0, y0 + 5 if y0 == 0 else y0 - 1), (W, y0 + 5 if y0 == 0 else y0 - 1)], fill=BLACK)
    dither(img, (1, 7, 86, 23), [(255, 255, 170), YELLOW, (240, 190, 0)])
    # road sign: someone digging
    d.polygon([(11, 6), (22, 24), (1, 24)], fill=WHITE, outline=RED)
    d.polygon([(11, 8), (20, 23), (3, 23)], outline=RED)
    d.rectangle([10, 13, 11, 14], fill=BLACK)
    d.line([(10, 15), (9, 19), (7, 22)], fill=BLACK)
    d.line([(9, 19), (12, 22)], fill=BLACK)
    lift = frame % 2
    d.line([(10, 17), (15, 20 - 2 * lift)], fill=BLACK)
    d.line([(14, 22), (17, 22), (15, 20)], fill=(120, 70, 20))
    text(d, 29, 9, "TECH PREVIEW", BLACK, small=True)
    text(d, 29, 17, "UNDER CONSTR.", RED, small=True)
    bevel(img, WHITE, BLACK)
    return img


# name: (draw, frames, milliseconds a frame)
BUTTONS = {
    "shoji": (shoji, 8, 130), "nt4": (nt4, 1, 0), "boot-now": (boot_now, 8, 160), "get-chd": (get_chd, 8, 120),
    "hexdump": (hexdump, 1, 0), "r4400": (r4400, 2, 500), "mipsel": (checked, 1, 0),
    "1280": (viewed, 4, 350), "preview": (preview, 8, 150), "irixfans": (irixfans, 8, 160),
}


def main():
    out = SRC / "buttons"
    for old in out.iterdir():
        old.unlink()
    for name, (draw, count, delay) in BUTTONS.items():
        frames = [draw(i) for i in range(count)] if count > 1 else [draw()]
        frames[0].save(out / f"{name}.png", optimize=True)
        if count > 1:
            frames[0].save(out / f"{name}.gif", save_all=True, append_images=frames[1:], duration=delay, loop=0, optimize=False)


main()
