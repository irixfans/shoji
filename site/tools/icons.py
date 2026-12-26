# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=11"]
# ///
"""Draw the site's icons into site/src/icons: the logo's chrome S on a lattice. usage: uv run icons.py [SHEET.png]

SHEET.png, if given, gets the three sizes side by side on light and dark, for checking them by eye.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "src" / "icons"
BANDS = [(240, 240, 240), (170, 196, 235), (90, 110, 160), (85, 85, 85), (170, 170, 170)]
PURPLE, VIOLET, BLACK = (61, 10, 110), (75, 0, 131), (0, 0, 0)
PROM, YELLOW = (112, 119, 166), (255, 230, 0)

# the logo's S before its italic slant
LETTER = [
    "..########", ".#########", "####......", "###.......", "####......", "#########.",
    ".#########", "......####", ".......###", "......####", "#########.", "########..",
]


def scale2x(cells):
    """EPX: double a bitmap, rounding its corners."""
    out = set()
    around = {(x + dx, y + dy) for x, y in cells for dx in (-1, 0, 1) for dy in (-1, 0, 1)}
    for x, y in around:
        here = (x, y) in cells
        up, down, left, right = ((x, y - 1) in cells, (x, y + 1) in cells, (x - 1, y) in cells, (x + 1, y) in cells)
        for dx, dy, a, b, c, d in ((0, 0, left, up, down, right), (1, 0, up, right, left, down),
                                   (0, 1, down, left, right, up), (1, 1, right, down, up, left)):
            if a if a == b and a != c and b != d else here:
                out.add((2 * x + dx, 2 * y + dy))
    return out


def letter(scale, left, top):
    """The slanted S as a set of pixels."""
    cells = {(x, y) for y, row in enumerate(LETTER) for x, c in enumerate(row) if c == "#"}
    if scale == 2:
        cells = scale2x(cells)
    height = len(LETTER) * scale
    lean = 2 if scale == 1 else 3
    return {(x + (height - 1 - y) * (lean + 1) // height + left, y + top) for x, y in cells}


def chrome(img, cells, shadow):
    """The logo's banding, black outline and offset shadow."""
    top = min(y for _, y in cells)
    height = max(y for _, y in cells) - top + 1
    edge = {(x + dx, y + dy) for x, y in cells for dx in (-1, 0, 1) for dy in (-1, 0, 1)} - cells
    under = [((x + shadow, y + shadow), VIOLET) for x, y in cells | edge]
    face = [((x, y), BANDS[(y - top) * len(BANDS) // height]) for x, y in cells]
    for (x, y), colour in under + [(at, BLACK) for at in edge] + face:
        if 0 <= x < img.width and 0 <= y < img.height:
            img.putpixel((x, y), (*colour, 255))


def icon(size):
    img = Image.new("RGBA", (size, size), (*PURPLE, 255))
    d = ImageDraw.Draw(img)
    if size == 16:
        # only the screen's frame: inner bars crowd the letter at this size
        d.rectangle((0, 0, 15, 15), outline=(*PROM, 255))
        chrome(img, letter(1, 2, 2), 1)
        return img
    step = 8 if size == 32 else 11
    for at in range(0, size, step):
        d.line((at, 0, at, size), fill=(*PROM, 255))
        d.line((0, at, size, at), fill=(*PROM, 255))
    chrome(img, letter(2, (size - 26) // 2 + 1, 1 if size == 32 else 6), 2)
    # the swoosh, stepped up to the right under the letter
    third = (size - 4) // 3
    for n in range(3):
        d.line((2 + n * third, size - 2 - n, 1 + (n + 1) * third, size - 2 - n), fill=(*YELLOW, 255))
    return img


def sheet(icons, path):
    small, mid, big = icons
    out = Image.new("RGB", (720, 440), (240, 240, 244))
    out.paste((32, 33, 36), (0, 220, 720, 440))
    for row in (0, 220):
        # actual size, as a tab shows it, then enlarged
        out.paste(small, (24, row + 102))
        out.paste(mid, (56, row + 94))
        x = 120
        for tile in (small.resize((128, 128), Image.NEAREST), mid.resize((160, 160), Image.NEAREST), big):
            out.paste(tile, (x, row + (220 - tile.height) // 2))
            x += tile.width + 40
    out.save(path)


def main():
    OUT.mkdir(exist_ok=True)
    small, mid = icon(16), icon(32)
    # 180 is a 45px drawing at four times, so its pixels stay square
    touch = icon(45).resize((180, 180), Image.NEAREST).convert("RGB")
    small.save(OUT / "favicon-16.png", optimize=True)
    mid.save(OUT / "favicon-32.png", optimize=True)
    mid.save(OUT / "favicon.ico", sizes=[(16, 16), (32, 32)], append_images=[small])
    touch.save(OUT / "apple-touch-icon.png", optimize=True)
    if len(sys.argv) > 1:
        sheet((small, mid, touch), sys.argv[1])


main()
