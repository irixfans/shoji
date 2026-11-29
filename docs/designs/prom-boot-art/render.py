# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow"]
# ///
"""Draw the three boot-art options over real screendumps of the rebuilt O2 PROM.

Run from the repository root:  uv run --script docs/designs/prom-boot-art/render.py OUTDIR
Also:  render.py --art [FILE]   (the badge's data for crates/shojiart; FILE defaults to its badge_data.rs)
       render.py --verify SCREENDUMP
       render.py --check SCREENDUMP REFERENCE [badge|none|X0,Y0,X1,Y1]   (nothing outside the box may differ from the reference)
       render.py --glint SHOT_A SHOT_B     (two shots of one boot differ only inside ART_BOX: exit 0 and the inside count; 1 outside; 2 sizes)
       render.py --glint-any SHOT...       (as --glint against the first shot, and at least one shot must differ inside the box)

The screendumps are re-indexed with the PROM's own 256-entry colour map (reconstructed from
gfx_terminal.rs), so every mockup is an 8-bit image and every new colour takes a free entry.
Drawing goes through a Pen with the PROM toolkit's primitives only: colour, filled rectangle, text.
The typefaces are stand-ins (the PROM draws with its own font tables).

The badge variants (the second half of the file) are drawn the same way; wordmarks and round shapes are
one-bit masks cut from DejaVu Sans Bold and sheared in code, then blitted in the toolkit's run-length row
format, so the final art is bitmaps and rectangles with no font dependency.
"""
import json
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

CAPS = Path("docs/notebooks/prom")
SERIF = "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf"
SANS = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
W, H = 1280, 1024

# ---- the PROM's colour map: gfx_terminal.rs PALETTE_BASE, PALETTE_TINTS, PALETTE_LOGO and the ramp
PAL = {}
for i, r, g, b in [(0, 0, 0, 0), (1, 255, 0, 0), (2, 0, 255, 0), (3, 255, 255, 0), (4, 0, 0, 255), (5, 255, 0, 255),
                   (6, 0, 255, 255), (7, 240, 240, 240), (51, 85, 85, 85), (52, 198, 113, 113), (53, 113, 198, 113),
                   (54, 142, 142, 56), (55, 113, 113, 198), (56, 142, 56, 142), (57, 56, 131, 131), (58, 170, 170, 170),
                   (35, 42, 42, 42), (36, 85, 85, 85), (37, 128, 128, 128), (38, 170, 170, 170), (39, 213, 213, 213),
                   (8, 127, 158, 191), (14, 64, 64, 192), (20, 85, 85, 213), (21, 128, 128, 255), (22, 85, 213, 213),
                   (23, 128, 255, 255), (24, 85, 213, 85), (25, 128, 255, 128), (26, 213, 85, 213), (27, 255, 128, 255),
                   (28, 213, 85, 85), (29, 255, 128, 128), (30, 194, 142, 142), (31, 142, 99, 99), (32, 113, 113, 198),
                   (48, 255, 255, 0), (49, 75, 0, 131), (50, 95, 95, 146)]:
    PAL[i] = (r, g, b)
PAL[9] = PAL[10] = (0x60, 0x60, 0x70)
_acc = [0x5F0000, 0x5F0000, 0x8F0000]
for i in range(160):
    PAL[0x60 + i] = tuple((a >> 16) & 255 for a in _acc)
    _acc = [a + s for a, s in zip(_acc, (0x8199, 0xB800, 0xB333))]
FREE = [i for i in range(256) if i not in PAL]

# stock indices the toolkit's bevels use
BLACK, WHITE, G_DARK, G_MID, G_LIGHT, GREY = 0, 7, 0x24, 0x25, 0x26, 0x27
LOGO, SHADOW = 49, 50

# new entries (index: rgb), allocated from FREE in order of use
NEW = {}
def new_colour(rgb):
    for i, c in NEW.items():
        if c == rgb:
            return i
    for i, c in PAL.items():                   # an existing stock entry of the same colour costs nothing
        if c == rgb and i not in NEW:
            return i
    i = FREE[len(NEW)]
    NEW[i] = rgb
    PAL[i] = rgb
    return i

def ramp(row):
    """Background index of image row `row` (the toolkit's y axis points up)."""
    return ((H - 1 - row) * (0xA00000 // (H - 1)) + 0x600000) >> 16


class Pen:
    """The toolkit's drawing calls over a P-mode image; counts what an option would cost."""

    def __init__(self, im):
        self.im, self.d = im, ImageDraw.Draw(im)
        self.d.fontmode = "1"  # no anti-aliasing: the PROM blits 1-bit glyphs
        self.c = 0
        self.fills = 0         # fill calls the PROM would make
        self.table_rects = 0   # rectangles that need a record in the art table (helpers' rings do not)
        self.strings = []
        self.colours = set()

    def colour(self, i):
        self.c = i
        self.colours.add(i)

    def fill(self, x0, y0, x1, y1, table=False):
        self.d.rectangle([x0, y0, x1, y1], fill=self.c)
        self.fills += 1
        self.table_rects += table

    def text(self, x, y, s, font, track=0, table=True):
        if table:
            self.strings.append(s)
        if not track:
            self.d.text((x, y), s, fill=self.c, font=font)
            return
        for ch in s:
            self.d.text((x, y), ch, fill=self.c, font=font)
            x += font.getlength(ch) + track


# ---- the stock dialog bevel (gui_toolkit/frames.rs) redrawn y-down, and a sunken well in its greys
def dialog_frame(p, x0, y0, x1, y1):
    p.colour(GREY); p.fill(x0 + 4, y0 + 4, x1 - 4, y1 - 4)
    for i, c in enumerate([BLACK, G_DARK, G_MID, G_LIGHT]):          # bottom and right rings
        p.colour(c); p.fill(x0 + i, y1 - i, x1 - i, y1 - i)
    for i, c in enumerate([BLACK, G_DARK, G_MID, G_LIGHT]):
        p.colour(c); p.fill(x1 - i, y0 + i, x1 - i, y1 - i)
    for i, c in enumerate([BLACK, WHITE, WHITE, WHITE]):             # top and left rings
        p.colour(c); p.fill(x0 + i, y0 + i, x1 - i, y0 + i)
    for i, c in enumerate([BLACK, WHITE, WHITE, WHITE]):
        p.colour(c); p.fill(x0 + i, y0 + i, x0 + i, y1 - i)


def sunken(p, x0, y0, x1, y1, fill):
    """A three-ring sunken well in the dialog's greys."""
    for i, c in enumerate([WHITE, WHITE, GREY]):
        p.colour(c); p.fill(x0 + i, y1 - i, x1 - i, y1 - i); p.fill(x1 - i, y0 + i, x1 - i, y1 - i)
    for i, c in enumerate([G_DARK, G_MID, G_LIGHT]):
        p.colour(c); p.fill(x0 + i, y0 + i, x0 + i, y1 - i); p.fill(x0 + i, y0 + i, x1 - i, y0 + i)
    p.colour(fill); p.fill(x0 + 3, y0 + 3, x1 - 3, y1 - 3)


def load(name):
    """A screendump re-indexed with the PROM's colour map (exact match; the pointer's white maps to 7)."""
    rgb = Image.open(CAPS / name).convert("RGB")
    pal = Image.new("P", (1, 1))
    flat = []
    for i in range(256):
        flat += PAL.get(i, (0, 0, 0))
    pal.putpalette(flat)
    return rgb.quantize(palette=pal, dither=Image.Dither.NONE)


def finish(im, path):
    flat = []
    for i in range(256):
        flat += PAL.get(i, (0, 0, 0))
    im.putpalette(flat)
    im.save(path, optimize=True)


# ---- the shared emblem: two tall panes with a lattice, a violet one and a teal one
def emblem(p, x, y):
    """52 by 52, in a sunken well; the pane records are the only table data (9 rects)."""
    violet, violet_l = new_colour((118, 78, 190)), new_colour((178, 150, 232))
    teal, teal_l = new_colour((24, 140, 150)), new_colour((112, 208, 212))
    sunken(p, x, y, x + 51, y + 51, G_MID)
    for px, base, line in ((x + 7, violet, violet_l), (x + 28, teal, teal_l)):
        p.colour(base); p.fill(px, y + 7, px + 16, y + 44, table=True)
        p.colour(line)
        p.fill(px + 8, y + 7, px + 8, y + 44, table=True)           # centre bar
        p.fill(px, y + 19, px + 16, y + 19, table=True)             # two rails
        p.fill(px, y + 32, px + 16, y + 32, table=True)


# ---- option A: a plaque under "WELCOME TO", on the menu's left margin
def option_a(p):
    serif, sans = ImageFont.truetype(SERIF, 21), ImageFont.truetype(SANS, 14)
    x0, y0, x1, y1 = 150, 872, 521, 947
    dialog_frame(p, x0, y0, x1, y1)
    emblem(p, x0 + 14, y0 + 11)
    p.colour(BLACK); p.text(x0 + 82, y0 + 14, "Custom PROM", serif)
    p.colour(G_DARK); p.text(x0 + 82, y0 + 44, "boots IRIX or Windows NT", sans)


# ---- option B: an engraved lattice in the empty upper right, and a letter-spaced caption
def option_b(p):
    serif, sans = ImageFont.truetype(SERIF, 21), ImageFont.truetype(SANS, 15)
    left, right, top, bottom = 650, 1234, 112, 640
    cols = [left + k * (right - left) // 4 for k in range(5)]
    rails = [top + k * (bottom - top) // 3 for k in range(4)]

    def engrave_h(y, x0, x1, t):
        for k in range(t):                                  # dark band, then a light line under it
            r = ramp(y + k); p.colour(max(0x60, r - 22)); p.fill(x0, y + k, x1, y + k)
        r = ramp(y + t); p.colour(min(0xFF, r + 16)); p.fill(x0, y + t, x1, y + t)

    def engrave_v(x, y0, y1, t):
        for r in range(y0, y1 + 1):                         # one fill per row: the ramp changes down the line
            p.colour(max(0x60, ramp(r) - 22)); p.fill(x, r, x + t - 1, r)
            p.colour(min(0xFF, ramp(r) + 16)); p.fill(x + t, r, x + t, r)

    for k, y in enumerate(rails):
        engrave_h(y, left, right, 6 if k in (0, 3) else 3)
    for k, x in enumerate(cols):
        engrave_v(x, top, bottom + 6, 6 if k in (0, 4) else 3)
    # caption, in the welcome line's style: letter-spaced serif, purple over a shadow
    for dx, dy, c in ((4, 4, SHADOW), (0, 0, LOGO)):
        p.colour(c)
        p.text(left + dx, 62 + dy, "C U S T O M   P R O M", serif, track=5, table=(c == LOGO))
    p.colour(LOGO); p.text(left + 2, 90, "boots IRIX or Windows NT", sans)


# ---- option C: a toolbar-style rail along the top edge with two target lamps
def option_c(p):
    serif, sans = ImageFont.truetype(SERIF, 19), ImageFont.truetype(SANS, 13)
    x0, y0, x1, y1 = 24, 14, 1255, 52
    dialog_frame(p, x0, y0, x1, y1)
    p.colour(BLACK); p.text(x0 + 18, y0 + 6, "Custom PROM", serif)
    violet, teal = new_colour((118, 78, 190)), new_colour((24, 140, 150))
    for lx, label, led in ((x1 - 300, "IRIX", violet), (x1 - 160, "Windows NT", teal)):
        sunken(p, lx, y0 + 8, lx + 134, y0 + 29, GREY)
        p.colour(led); p.fill(lx + 8, y0 + 13, lx + 17, y0 + 24, table=True)
        p.colour(BLACK); p.text(lx + 26, y0 + 10, label, sans)


OPTIONS = {"a-plaque": option_a, "b-lattice": option_b, "c-rail": option_c}
# screen: (capture, rectangle of the dialog that the PROM draws after the backdrop and so stays on top)
SCREENS = {"menu": ("o2-menu-rebuilt.png", None),
           "starting-up": ("o2-prom-starting-up-20261123.png", (434, 195, 847, 318))}


def rle_bytes(bits, w):
    """Bytes of one row in the stock logo's format: alternating gap and run lengths, a byte each, summing to w."""
    n, i, run = 0, 0, False
    while i < w:
        j = i
        while j < w and bits[j] == run:
            j += 1
        left = j - i
        n += 1 + (left // 255 if left else 0) * 2 if left > 255 else 1
        i, run = j, not run
    return n


def as_layers(before, after):
    """Cost of the changed pixels as one-bit layers (one per colour) in the stock logo's run-length rows.

    Returns (layers, rle_bytes, raw_bytes); a layer carries a 12-byte header (colour, x, y, width, height)."""
    w, h = before.size
    b, a = before.load(), after.load()
    cells = {}
    for y in range(h):
        for x in range(w):
            if a[x, y] != b[x, y]:
                cells.setdefault(a[x, y], []).append((x, y))
    rle = raw = 0
    for pts in cells.values():
        x0, x1 = min(q[0] for q in pts), max(q[0] for q in pts)
        y0, y1 = min(q[1] for q in pts), max(q[1] for q in pts)
        on = set(pts)
        for y in range(y0, y1 + 1):
            rle += rle_bytes([(x, y) in on for x in range(x0, x1 + 1)], x1 - x0 + 1)
        raw += (y1 - y0 + 1) * ((x1 - x0 + 16) // 16) * 2
        rle += 12
        raw += 12
    return len(cells), rle, raw


BANNER = "Custom PROM: boots IRIX or Windows NT"


def serial(path):
    """The one-line text banner on the two serial consoles; `+` marks the added line."""
    ip27 = ["_ABCDEFGHIJKLMN00", "", "IP27 PROM SGI Version 6.156  built 11:27:56 AM Nov 18, 2003", "+" + BANNER]
    o2 = ["", "", "                         Running power-on diagnostics...", "", "+" + BANNER, "", "System Maintenance Menu",
          "", "1) Start System", "2) Install System Software", "3) Run Diagnostics", "4) Recover System",
          "5) Enter Command Monitor", "", "Option? "]
    f = ImageFont.truetype(MONO, 16)
    im = Image.new("RGB", (1000, 20 * (len(o2) + 3) + 40 + 20 * (len(ip27) + 3)), (16, 16, 16))
    d = ImageDraw.Draw(im)
    y = 14
    for title, lines in (("IP27 CPU PROM (serial, first lines)", ip27), ("O2 PROM, console=d (serial)", o2)):
        d.text((14, y), title, fill=(120, 120, 120), font=f)
        y += 28
        for ln in lines:
            added = ln.startswith("+")
            d.text((14, y), ln[1:] if added else ln, fill=(255, 224, 64) if added else (200, 200, 200), font=f)
            if added:
                d.text((2, y), "+", fill=(255, 224, 64), font=f)
            y += 20
        y += 26
    im.crop((0, 0, 1000, y - 12)).save(path, optimize=True)


def overview(out):
    """The three menu mockups side by side at half size."""
    sheet = Image.new("RGB", (3 * 640 + 40, 512 + 20), (255, 255, 255))
    for k, name in enumerate(OPTIONS):
        sheet.paste(Image.open(out / f"{name}-menu.png").convert("RGB").resize((640, 512), Image.LANCZOS), (k * 660, 10))
    sheet.save(out / "overview.png", optimize=True)


def main(out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    stats = {}
    for name, fn in OPTIONS.items():
        for screen, (cap, on_top) in SCREENS.items():
            NEW.clear()
            for i in list(PAL):
                if i in FREE:
                    del PAL[i]
            im = load(cap)
            before = im.copy()
            p = Pen(im)
            fn(p)
            if on_top:
                im.paste(load(cap).crop((on_top[0], on_top[1], on_top[2] + 1, on_top[3] + 1)), on_top[:2])
            finish(im, out / f"{name}-{screen}.png")
            if screen == "menu":
                layers, rle, raw = as_layers(before, im)
                stats[name] = {"layers": layers, "rle_bytes": rle, "raw_bytes": raw, "fills": p.fills, "table_rects": p.table_rects, "strings": p.strings,
                               "new_entries": {str(i): list(c) for i, c in NEW.items()}}
    serial(out / "serial-banner.png")
    overview(out)
    (out / "stats.json").write_text(json.dumps(stats, indent=1))
    print(json.dumps(stats, indent=1))


# =====================================================================================================
# Badge variants: a "powered"-style mark in the plaque's place.  Wordmarks and round shapes are one-bit
# masks (cut from a bold sans, sheared for the italic), drawn with blit() in the logo's run-length format.
# =====================================================================================================
OX, OY = 150, 868            # top-left of the badge area: the plaque's slot, 4 pixels higher


def mask_text(s, size, track=0, shear=0.0, heavy=0, font=BOLD):
    """One-bit mask of `s`, optionally emboldened (`heavy` pixels) and sheared; returns (mask, baseline row)."""
    f = ImageFont.truetype(font, size)
    asc = f.getmetrics()[0]
    pad = 6
    h = f.getmetrics()[0] + f.getmetrics()[1] + 2 * pad
    w = int(sum(f.getlength(c) + track for c in s)) + 2 * pad + int(shear * h) + 2 * heavy
    im = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(im)
    d.fontmode = "1"
    x = pad
    for ch in s:
        d.text((x, pad), ch, fill=255, font=f)
        x += f.getlength(ch) + track
    if heavy:
        im = im.filter(ImageFilter.MaxFilter(2 * heavy + 1))
    if shear:
        im = im.transform(im.size, Image.AFFINE, (1, shear, -shear * h, 0, 1, 0), Image.NEAREST)
    im = im.point(lambda v: 255 if v > 127 else 0)
    bb = im.getbbox()
    return im.crop(bb), pad + asc - bb[1]


def xheight(size, font=BOLD):
    b = ImageFont.truetype(font, size).getbbox("x")
    return b[3] - b[1]


def shape(w, h, draw):
    """A one-bit mask drawn by `draw(ImageDraw, w, h)`."""
    m = Image.new("L", (w, h), 0)
    draw(ImageDraw.Draw(m), w, h)
    return m.point(lambda v: 255 if v > 127 else 0)


def _blit(self, mask, x, y, colour, data=True):
    """Draw a one-bit mask in `colour`; `data=False` re-draws a bitmap already counted (shadow, outline)."""
    self.colour(colour)
    self.im.paste(colour, (int(x), int(y)), mask)
    self.blits += 1
    if data:
        px = mask.load()
        w, h = mask.size
        self.bitmap_bytes += 12 + sum(rle_bytes([px[i, j] > 0 for i in range(w)], w) for j in range(h))


def _bands(self, mask, x, y, bands):
    """Fill a mask with row bands [(rows, colour)] from the top; each band is its own bitmap layer."""
    r = 0
    for rows, c in bands:
        _blit(self, mask.crop((0, r, mask.width, min(mask.height, r + rows))), x, y + r, c)
        r += rows


def _rect(self, x0, y0, x1, y1, c):
    """An explicit rectangle record (nine bytes in the art table)."""
    self.colour(c)
    self.fill(x0, y0, x1, y1, table=True)


Pen.blit, Pen.bands, Pen.rect, Pen.bitmap_bytes, Pen.blits = _blit, _bands, _rect, 0, 0


def outlined(p, mask, x, y, fill, edge, shadow=None, sh=(3, 3), grow=1):
    """Letters with a one-pixel outline and a drop shadow; all passes reuse one bitmap's data."""
    first = True
    if shadow is not None:
        p.blit(mask, x + sh[0], y + sh[1], shadow, data=first); first = False
    for dx in range(-grow, grow + 1):
        for dy in range(-grow, grow + 1):
            if dx or dy:
                p.blit(mask, x + dx, y + dy, edge, data=first); first = False
    p.blit(mask, x, y, fill, data=first)


def chamfer(p, x0, y0, x1, y1, cut, c, grad=None):
    """A rectangle with 45-degree cut corners; `grad` is a list of (rows, colour) bands from the top."""
    rows = []
    for k, r in enumerate(range(y0, y1 + 1)):
        inset = max(cut - k, cut - (y1 - r), 0)
        rows.append((r, x0 + inset, x1 - inset))
    if grad is None:
        p.colour(c)
        p.fill(x0, y0 + cut, x1, y1 - cut)
        for r, a, b in rows[:cut] + rows[-cut:]:
            p.fill(a, r, b, r)
        return
    seq = [col for n, col in grad for _ in range(n)]
    for r, a, b in rows:
        p.colour(seq[min(r - y0, len(seq) - 1)])
        p.fill(a, r, b, r)


def glint(p, cx, cy, n=7, colour=WHITE):
    """A four-point sparkle, the period's way to say 'shiny': two one-pixel bars and a bright centre."""
    p.colour(colour)
    p.fill(cx - n, cy, cx + n, cy); p.fill(cx, cy - n, cx, cy + n)
    p.fill(cx - 1, cy - 1, cx + 1, cy + 1)
    p.fill(cx - n // 2, cy, cx + n // 2, cy)


def window(p, x, y, n, cell, gap, frame, bar, panes, outer=3):
    """The lattice-pane emblem: n-by-n panes in a frame. `panes` is [(rows, colour)] bands for each pane."""
    side = outer * 2 + n * cell + (n - 1) * gap
    p.rect(x, y, x + side - 1, y + side - 1, BLACK)
    p.rect(x + 1, y + 1, x + side - 2, y + side - 2, frame[0])
    p.rect(x + 2, y + side - 3, x + side - 2, y + side - 2, frame[1])
    p.rect(x + side - 3, y + 2, x + side - 2, y + side - 2, frame[1])
    p.rect(x + outer, y + outer, x + side - outer - 1, y + side - outer - 1, bar)
    for i in range(n):
        for j in range(n):
            px, py = x + outer + i * (cell + gap), y + outer + j * (cell + gap)
            r = 0
            for rows, c in panes:
                p.colour(c)
                p.fill(px, py + r, px + cell - 1, py + min(cell, r + rows) - 1)
                r += rows
    return side


# ---- 1: sticker. A black chip-label with a chrome bezel, a window emblem and an italic wordmark
def badge_sticker(p):
    W, H = 262, 76
    plate = [new_colour(c) for c in ((75, 0, 131), (52, 0, 96), (30, 0, 60))]
    teal, teal_l = new_colour((24, 140, 150)), new_colour((112, 208, 212))
    chamfer(p, OX, OY, OX + W - 1, OY + H - 1, 9, BLACK)
    chamfer(p, OX + 1, OY + 1, OX + W - 1, OY + H - 1, 8, G_DARK)
    chamfer(p, OX + 1, OY + 1, OX + W - 3, OY + H - 3, 8, WHITE)
    chamfer(p, OX + 3, OY + 3, OX + W - 4, OY + H - 4, 6, G_MID)
    chamfer(p, OX + 4, OY + 4, OX + W - 5, OY + H - 5, 5, 0, grad=[(24, plate[0]), (24, plate[1]), (24, plate[2])])
    s = window(p, OX + 14, OY + 10, 3, 12, 3, (G_LIGHT, G_MID), G_LIGHT, [(6, teal_l), (6, teal)])
    glint(p, OX + 14 + s - 6, OY + 10 + 6, 8)
    wm, base = mask_text("shoji", 46, track=-2, shear=0.22, heavy=1)
    wx, wy = OX + 84, OY + 7
    outlined(p, wm, wx, wy, WHITE, BLACK, shadow=plate[2], sh=(2, 2), grow=0)
    # POWERED strap: a yellow bar the width of the wordmark with reversed spaced capitals
    sm, _ = mask_text("POWERED", 11, track=3, shear=0.2)
    sx0, sx1, sy0 = wx, wx + wm.width - 4, OY + 54
    p.rect(sx0, sy0, sx1, sy0 + 12, 48)
    p.blit(sm, sx0 + (sx1 - sx0 - sm.width) // 2, sy0 + 2, BLACK)
    return W, H


# ---- 2: ticket. Slanted both ends: a violet "powered by" half and a light plate with the wordmark
def badge_ticket(p):
    W, H, SL = 352, 64, 16
    plate = [new_colour(c) for c in ((75, 0, 131), (60, 0, 108))]
    light = [WHITE, GREY, G_LIGHT]

    def pg(x0, x1, y0, y1, colour, inset=0):
        p.colour(colour)
        for r in range(y0 + inset, y1 + 1 - inset):
            sh = round(SL * (y1 - r) / (y1 - y0))
            p.fill(x0 + sh + inset, r, x1 + sh - inset, r)
    pg(OX, OX + W - SL - 1, OY, OY + H - 1, BLACK)
    pg(OX, OX + W - SL - 1, OY, OY + H - 1, WHITE, 1)
    pg(OX, OX + W - SL - 1, OY, OY + H - 1, G_MID, 2)
    # left half violet in two bands
    for r in range(OY + 3, OY + H - 3):
        sh = round(SL * (OY + H - 1 - r) / (H - 1))
        p.colour(plate[0] if r < OY + 32 else plate[1])
        p.fill(OX + 3 + sh, r, OX + 3 + sh + 134, r)
    # right half: light chrome plate in four bands
    for r in range(OY + 3, OY + H - 3):
        sh = round(SL * (OY + H - 1 - r) / (H - 1))
        p.colour(light[0 if r < OY + 10 else 1 if r < OY + 46 else 2])
        p.fill(OX + 3 + sh + 140, r, OX + W - SL - 4 + sh, r)
    # yellow divider
    for r in range(OY + 3, OY + H - 3):
        sh = round(SL * (OY + H - 1 - r) / (H - 1))
        p.colour(48); p.fill(OX + 3 + sh + 134, r, OX + 3 + sh + 139, r)
    pw, _ = mask_text("powered", 22, track=0, shear=0.22)
    by, _ = mask_text("by", 16, shear=0.22)
    outlined(p, pw, OX + 24, OY + 9, 48, BLACK, shadow=None, grow=0)
    p.blit(by, OX + 24 + pw.width - by.width - 6, OY + 36, WHITE)
    wm, _ = mask_text("shoji", 44, track=-1, shear=0.22)
    outlined(p, wm, OX + 172, OY + 8, 49, 49, shadow=50, sh=(3, 3), grow=0)
    return W, H


# ---- 3: moon window. Pure wordmark on the background, the "o" a round lattice window
def badge_moon(p):
    S = 66
    glass, glass_l = new_colour((24, 140, 150)), new_colour((112, 208, 212))
    kw = dict(track=-3, heavy=1)
    a, ba = mask_text("sh", S, **kw)
    b, _ = mask_text("ji", S, **kw)
    d = xheight(S) + 8
    x, y = OX, OY + 4
    ox_ = x + a.width + 3
    p.blit(a, x + 3, y + 3, 49); p.blit(a, x, y, WHITE, data=False)   # white letters, violet shadow
    oy_ = y + ba - d + 3
    disc = lambda i, o=0: shape(d, d, lambda dr, w, h: dr.ellipse([i + o, i + o, w - 1 - i, h - 1 - i], fill=255))
    p.blit(disc(0), ox_ + 3, oy_ + 3, 49)
    p.blit(disc(0), ox_, oy_, WHITE)
    p.blit(disc(5), ox_, oy_, G_DARK)                       # the ring's inner lip
    p.blit(disc(6), ox_, oy_, glass)
    p.blit(disc(6).crop((0, 0, d, d // 2 - 1)), ox_, oy_, glass_l)
    c = d // 2
    p.colour(WHITE)                                         # the lattice: one bar each way, one mullion each side
    p.fill(ox_ + c - 1, oy_ + 6, ox_ + c + 1, oy_ + d - 7)
    p.fill(ox_ + 6, oy_ + c - 1, ox_ + d - 7, oy_ + c + 1)
    p.colour(G_DARK)
    p.fill(ox_ + c + 2, oy_ + 7, ox_ + c + 2, oy_ + d - 8)
    p.fill(ox_ + 7, oy_ + c + 2, ox_ + d - 8, oy_ + c + 2)
    for q in (c // 2 + 2, c + c // 2 - 2):                  # finer kumiko lines, one pixel
        p.colour(G_DARK); p.fill(ox_ + q, oy_ + 8, ox_ + q, oy_ + d - 9); p.fill(ox_ + 8, oy_ + q, ox_ + d - 9, oy_ + q)
    jx = ox_ + d + 3
    p.blit(b, jx + 3, y + 3, 49); p.blit(b, jx, y, WHITE, data=False)
    endx = jx + b.width
    ry = y + 74
    p.rect(OX, ry, endx, ry + 1, WHITE); p.rect(OX, ry + 2, endx, ry + 3, 49)
    sm, _ = mask_text("FIRMWARE", 13, track=8)
    p.blit(sm, endx - sm.width, ry + 8, 49); p.blit(sm, endx - sm.width - 1, ry + 7, WHITE, data=False)
    for k in range(4):
        p.rect(OX + k * 7, ry + 8, OX + k * 7 + 4, ry + 19, WHITE if k else 48)
    return endx - OX + 1, 104


# ---- 4: dual-endian. A mirror-symmetric hexagonal plate: BE on violet, LE on teal, wordmark between
def badge_dual(p):
    W, H, PT = 348, 72, 18
    violet, violet_l = new_colour((118, 78, 190)), new_colour((178, 150, 232))
    teal, teal_l = new_colour((24, 140, 150)), new_colour((112, 208, 212))

    def hexmask(inset):
        def draw(dr, w, h):
            dr.polygon([(PT, inset), (w - 1 - PT, inset), (w - 1 - inset, h // 2), (w - 1 - PT, h - 1 - inset), (PT, h - 1 - inset), (inset, h // 2)], fill=255)
        return shape(W, H, draw)
    p.blit(hexmask(0), OX, OY, BLACK)
    p.blit(hexmask(1), OX, OY, WHITE)
    p.blit(hexmask(2), OX, OY, G_MID)
    cut = lambda x0, x1, m: m.crop((x0, 0, x1, H))
    body = hexmask(3)
    third = 112
    half = lambda m: m.crop((0, 0, m.width, H // 2))
    low = lambda m: m.crop((0, H // 2, m.width, H))
    for x0, x1, top, bot in ((0, third, violet_l, violet), (third, W - third, WHITE, GREY), (W - third, W, teal_l, teal)):
        m = cut(x0, x1, body)
        p.blit(half(m), OX + x0, OY, top); p.blit(low(m), OX + x0, OY + H // 2, bot)
    # light edges on the coloured ends
    p.rect(OX + third - 1, OY + 4, OX + third - 1, OY + H - 5, BLACK)
    p.rect(OX + W - third, OY + 4, OX + W - third, OY + H - 5, BLACK)
    p.rect(OX + third, OY + 4, OX + third, OY + H - 5, WHITE)
    p.rect(OX + W - third - 1, OY + 4, OX + W - third - 1, OY + H - 5, G_DARK)
    for (x0, x1, c, label) in ((OX + 20, OX + third - 6, violet, "BE"), (OX + W - third + 6, OX + W - 20, teal, "LE")):
        m, _ = mask_text(label, 34, track=1)
        mx = x0 + (x1 - x0 - m.width) // 2
        outlined(p, m, mx, OY + 15, WHITE, BLACK, shadow=None, grow=1)
        sm, _ = mask_text("big" if label == "BE" else "little", 11, track=2)
        p.blit(sm, x0 + (x1 - x0 - sm.width) // 2, OY + 56, WHITE)
    wm, _ = mask_text("shoji", 38)
    wx = OX + third + (W - 2 * third - wm.width) // 2
    p.blit(wm, wx + 2, OY + 8 + 2, WHITE); p.blit(wm, wx, OY + 8, 49, data=False)
    sm, _ = mask_text("DUAL-ENDIAN", 10, track=3)
    p.blit(sm, OX + third + (W - 2 * third - sm.width) // 2, OY + 52, G_DARK)
    return W, H


# ---- 5: slogan. A speed banner with racing stripes and the era's imperative voice
def badge_slogan(p):
    W, H, SL = 372, 40, 22
    plate = [new_colour(c) for c in ((75, 0, 131), (58, 0, 100))]
    teal = new_colour((24, 140, 150))

    def pg(x0, x1, y0, y1, colour, inset=0):
        p.colour(colour)
        for r in range(y0 + inset, y1 + 1 - inset):
            sh = round(SL * (y1 - r) / (y1 - y0))
            p.fill(x0 + sh + inset, r, x1 + sh - inset, r)
    pg(OX, OX + W - SL - 1, OY, OY + H - 1, BLACK)
    pg(OX, OX + W - SL - 1, OY, OY + H - 1, WHITE, 1)
    for r in range(OY + 2, OY + H - 2):
        sh = round(SL * (OY + H - 1 - r) / (H - 1))
        p.colour(plate[0] if r < OY + 20 else plate[1])
        p.fill(OX + 2 + sh, r, OX + W - SL - 3 + sh, r)
    for k, c in enumerate((48, teal, WHITE)):                     # racing stripes, tail end
        pg(OX + W - SL - 3 - 22 + k * 8, OX + W - SL - 3 - 19 + k * 8, OY + 2, OY + H - 3, c)
    m, _ = mask_text("TURN IT ON. TURN IT UP.", 18, track=1, shear=0.22)
    outlined(p, m, OX + 22, OY + 11, WHITE, BLACK, shadow=BLACK, sh=(2, 2), grow=0)
    # tag under the banner: window, wordmark, firmware
    wy = OY + H + 8
    s = window(p, OX + SL - 4, wy, 2, 10, 2, (G_LIGHT, G_MID), G_LIGHT, [(5, new_colour((112, 208, 212))), (5, teal)], outer=2)
    wm, _ = mask_text("shoji", 24, track=0, shear=0.22)
    outlined(p, wm, OX + SL + 26, wy - 2, WHITE, BLACK, shadow=49, sh=(2, 2), grow=0)
    sm, _ = mask_text("FIRMWARE", 11, track=4, shear=0.2)
    p.blit(sm, OX + SL + 26 + wm.width + 12, wy + 8, 48)
    return W, H + 8 + s


# ---- 6: seal and ribbon. A round medal with a window, a swallow-tail ribbon carrying the name
def badge_seal(p):
    D, RH = 76, 42
    plate = [new_colour(c) for c in ((75, 0, 131), (58, 0, 100))]
    violet = new_colour((118, 78, 190))
    teal, teal_l = new_colour((24, 140, 150)), new_colour((112, 208, 212))
    rx0, rx1, ry0 = OX + 38, OX + 296, OY + 17
    # ribbon with a swallow-tail notch: each row stops short of the end near the middle
    for r in range(RH):
        notch = max(0, 16 - abs(r - RH // 2) * 16 // (RH // 2))
        edge = BLACK if r in (0, RH - 1) else plate[0] if r < 21 else plate[1]
        p.colour(edge)
        p.fill(rx0, ry0 + r, rx1 - notch, ry0 + r)
        p.colour(BLACK); p.fill(rx1 - notch - 1, ry0 + r, rx1 - notch, ry0 + r)
    p.rect(rx0 + 1, ry0 + 1, rx1 - 17, ry0 + 1, G_LIGHT)
    p.rect(rx0 + 1, ry0 + 4, rx1 - 17, ry0 + 4, 48)
    p.rect(rx0 + 1, ry0 + RH - 5, rx1 - 17, ry0 + RH - 5, 48)
    # the medal
    disc = lambda inset, off=0: shape(D, D, lambda dr, w, h: dr.ellipse([inset + off, inset + off, w - 1 - inset, h - 1 - inset], fill=255))
    p.blit(disc(0), OX, OY, BLACK)
    p.blit(disc(1), OX, OY, G_DARK)
    p.blit(disc(2), OX, OY, G_LIGHT)
    p.blit(shape(D, D, lambda dr, w, h: dr.ellipse([6, 6, w - 7, h - 7], fill=255)), OX + 1, OY + 1, G_MID)
    p.blit(shape(D, D, lambda dr, w, h: dr.ellipse([8, 8, w - 9, h - 9], fill=255)), OX, OY, BLACK)
    p.blit(shape(D, D, lambda dr, w, h: dr.ellipse([9, 9, w - 10, h - 10], fill=255)), OX, OY, plate[0])
    s = window(p, OX + 18, OY + 18, 3, 10, 2, (G_LIGHT, G_MID), G_LIGHT, [(5, teal_l), (5, teal)], outer=2)
    glint(p, OX + 18 + s - 3, OY + 20, 8)
    wm, _ = mask_text("shoji", 38, track=0, shear=0.22)
    outlined(p, wm, OX + 90, OY + 14, WHITE, BLACK, shadow=BLACK, sh=(2, 2), grow=0)
    tag, _ = mask_text("firmware", 15, track=0, shear=0.22)
    p.blit(tag, rx1 - tag.width - 10, ry0 + RH + 6, 48)
    return rx1 - OX + 1, 76 + 4


# ---- 7: chrome. Heavy capitals with a horizon-line chrome face, a drop shadow and a small "powered" tag
def badge_chrome(p):
    sky, sky_d = new_colour((170, 196, 235)), new_colour((90, 110, 160))
    swoosh = new_colour((112, 208, 212))
    m, base = mask_text("SHOJI", 54, track=1, shear=0.2, heavy=1)
    x, y = OX, OY + 2
    outlined(p, m, x, y, WHITE, BLACK, shadow=49, sh=(4, 4), grow=2)
    n = m.height
    p.bands(m, x, y, [(n * 2 // 10, WHITE), (n * 2 // 10, sky), (n // 10, sky_d), (n // 12, G_DARK), (n * 2 // 10, G_LIGHT), (n, G_MID)])
    # tapered swoosh under the word
    sw = shape(m.width, 28, lambda dr, w, h: dr.polygon([(0, 22), (w * 35 // 100, 18), (w * 7 // 10, 10), (w - 1, 0), (w * 72 // 100, 16), (w * 35 // 100, 26), (0, 22)], fill=255))
    p.blit(sw, x, y + m.height - 6, swoosh)
    tag, _ = mask_text("powered", 20, track=0, shear=0.22)
    outlined(p, tag, x + m.width - tag.width - 4, y + m.height + 2, 48, BLACK, shadow=None, grow=1)
    return m.width + 8, m.height + 26


BADGES = {
    "1-sticker": ("shoji powered: chip sticker", badge_sticker),
    "2-ticket": ("powered by shoji: ticket", badge_ticket),
    "3-moon": ("sh(o)ji firmware: moon-window wordmark", badge_moon),
    "4-dual": ("shoji dual-endian: mirror plate", badge_dual),
    "5-slogan": ("\"turn it on, turn it up\": speed banner", badge_slogan),
    "6-seal": ("shoji firmware: seal and ribbon", badge_seal),
    "7-chrome": ("SHOJI powered: chrome capitals", badge_chrome),
}


def make_badges(out):
    out = Path(out) / "badges"
    out.mkdir(parents=True, exist_ok=True)
    stats, cells = {}, []
    for key, (title, fn) in BADGES.items():
        NEW.clear()
        for i in list(PAL):
            if i in FREE:
                del PAL[i]
        im = load("o2-menu-rebuilt.png")
        p = Pen(im)
        w, h = fn(p)
        finish(im, out / f"{key}-menu.png")
        rgb = im.convert("RGB")
        box = (OX - 6, OY - 6, OX + w + 6, OY + h + 6)
        big = rgb.crop(box)
        big.resize((big.width * 4, big.height * 4), Image.NEAREST).save(out / f"{key}-4x.png", optimize=True)
        stats[key] = {"title": title, "size": [w, h], "fills": p.fills, "blits": p.blits, "bitmap_bytes": p.bitmap_bytes,
                      "table_rects": p.table_rects, "strings": p.strings, "new_entries": len(NEW)}
        cells.append((key, title, rgb.crop((120, 770, 640, 990))))
    sheet_w, cw, ch = 2 * 540 + 20, 520, 220
    rows = (len(cells) + 1) // 2
    sheet = Image.new("RGB", (sheet_w, rows * (ch + 34) + 10), (255, 255, 255))
    d = ImageDraw.Draw(sheet)
    f = ImageFont.truetype(SANS, 15)
    for k, (key, title, cell) in enumerate(cells):
        x, y = 10 + (k % 2) * 540, 10 + (k // 2) * (ch + 34)
        d.text((x, y), f"{key[0]}. {title}", fill=(20, 20, 20), font=f)
        sheet.paste(cell, (x, y + 22))
    sheet.save(out / "overview.png", optimize=True)
    (out / "stats.json").write_text(json.dumps(stats, indent=1))
    print(json.dumps(stats, indent=1))


# =====================================================================================================
# The chosen badge (7) as the PROM draws it: upright one-bit masks in the logo's run-length rows, the
# italic as a per-row shift, the outline as shifted draws of the same rows with each run widened, the
# chrome face as row bands. `art()` is the single source of the masks and placements; `--art` writes
# them as the shojiart crate's data (crates/shojiart/src/badge_data.rs), `--verify SHOT` compares a
# console=g screendump of the PROM with the mockup.  Coordinates here are the toolkit's (y up).
# =====================================================================================================
SHOJI_SHEAR, TAG_SHEAR = 51, 56      # 256ths: 0.20 and 0.22
CANVAS = (256, 160)                  # the unit test's canvas, and the text origin it draws at
TEXT_ORIGIN = (10, 150)
BADGE_COLOURS = [(170, 196, 235), (90, 110, 160), (112, 208, 212)]   # palette entries 11 to 13
SKY, SKY_D, SWOOSH_C = 11, 12, 13
# the badge's top-left is this far from the "WELCOME TO" text's origin (the plaque's slot in the mockups)
ANCHOR_DX, ANCHOR_DY = 0, -44


def row_shift(i, rows, k):
    return ((rows - 1 - i) * k + 128) >> 8


def mask_rows(m):
    """Rows of a PIL mask as lists of bools."""
    px = m.load()
    return [[px[x, y] > 0 for x in range(m.width)] for y in range(m.height)]


def rle_row(bits):
    """One row in the logo's format: alternating gap and run lengths, a byte each, summing to the width."""
    out, run, i = [], False, 0
    while i < len(bits):
        j = i
        while j < len(bits) and bits[j] == run:
            j += 1
        assert j - i < 256, "a run of 256 or more needs a split"
        out.append(j - i)
        i, run = j, not run
    return out


def sheared_extent(rows, k):
    """(left, width) of the sheared mask: the leftmost and rightmost inked column over all rows."""
    lo = min(row_shift(i, len(rows), k) + r.index(True) for i, r in enumerate(rows) if True in r)
    hi = max(row_shift(i, len(rows), k) + len(r) - r[::-1].index(True) for i, r in enumerate(rows) if True in r)
    return lo, hi - lo


def swoosh_mask(w):
    return shape(w, 28, lambda dr, w, h: dr.polygon([(0, 22), (w * 35 // 100, 18), (w * 7 // 10, 10), (w - 1, 0), (w * 72 // 100, 16), (w * 35 // 100, 26), (0, 22)], fill=255))


def art():
    """The badge's masks (rows of bools, shear, left, offset from the badge's top-left) and the face bands."""
    word, _ = mask_text("SHOJI", 54, track=1, shear=0, heavy=1)
    tag, _ = mask_text("powered", 20, track=0, shear=0)
    wr, tr = mask_rows(word), mask_rows(tag)
    wl, ww = sheared_extent(wr, SHOJI_SHEAR)
    tl, tw = sheared_extent(tr, TAG_SHEAR)
    sr = mask_rows(swoosh_mask(ww))
    n = len(wr)
    bands = [(n * 2 // 10, WHITE), (n * 2 // 10, SKY), (n // 10, SKY_D), (n // 12, 0x24), (n * 2 // 10, 0x26), (n, 0x25)]
    masks = {"word": (wr, SHOJI_SHEAR, wl, 0, 2), "swoosh": (sr, 0, 0, 0, 2 + n - 6),
             "tag": (tr, TAG_SHEAR, tl, ww - tw - 4, 2 + n + 2)}
    return masks, bands, (ww + 8, n + 26)


def draw_art(fill, colour, x, top):
    """The PROM's drawing procedure: the same calls the firmware makes, in the same order."""
    masks, bands, _ = art()

    def passes(name, dx, dy, grow, colours):
        rows, k, left, ox, oy = masks[name]
        h = len(rows)
        for i, bits in enumerate(rows):
            c = colours(i)
            colour(c)
            at = x + ox - left + row_shift(i, h, k) + dx
            pos = 0
            for j, ln in enumerate(rle_row(bits)):
                if j % 2 and ln:
                    fill(at + pos - grow, top - oy - i + dy, at + pos + ln - 1 + grow, top - oy - i + dy)
                pos += ln

    def flat(c):
        return lambda i: c

    def banded(i):
        r = 0
        for rows, c in bands:
            r += rows
            if i < r:
                return c
        return bands[-1][1]

    passes("word", 4, -4, 0, flat(49))
    for dy in range(-2, 3):
        passes("word", 0, dy, 2, flat(0))
    passes("word", 0, 0, 0, banded)
    passes("swoosh", 0, 0, 0, flat(SWOOSH_C))
    for dy in range(-1, 2):
        passes("tag", 0, dy, 1, flat(0))
    passes("tag", 0, 0, 0, flat(48))


def canvas_hash():
    """FNV-1a over the unit test's canvas (palette indices, rows from y = 0 up) after the badge is drawn on it."""
    w, h = CANVAS
    cv = [bytearray(w) for _ in range(h)]
    cur = [0]

    def colour(c):
        cur[0] = c

    def fill(x0, y0, x1, y1):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                cv[y][x] = cur[0]

    draw_art(fill, colour, TEXT_ORIGIN[0] + ANCHOR_DX, TEXT_ORIGIN[1] + ANCHOR_DY)
    hsh = 0x811C9DC5
    for row in cv:
        for b in row:
            hsh = ((hsh ^ b) * 0x01000193) & 0xFFFFFFFF
    return hsh


CRATE_ART = "crates/shojiart/src/badge_data.rs"


def write_art(path):
    """The badge data as Rust, for the shojiart crate."""
    masks, bands, (bw, bh) = art()
    data, offsets = bytearray(), {}
    data.append(len(bands))
    for rows, c in bands:
        data += bytes([rows, c])
    for name, (rows, k, left, ox, oy) in masks.items():
        body = bytearray()
        for bits in rows:
            body += bytes(rle_row(bits))
        offsets[name] = len(data)
        assert len(body) < 65536 and len(rows[0]) < 256 and left < 256 and ox < 256 and oy < 256
        data += bytes([len(rows[0]), len(rows), k, left, ox, oy, len(body) >> 8, len(body) & 255]) + body
    lines = ["// Generated by docs/designs/prom-boot-art/render.py --art; do not edit.",
             "// Layout: band count, (rows, colour) pairs, then per mask: width, rows, shear in 256ths, left, x, y, data length (2), row bytes.",
             "", "pub const PALETTE: [(u8, u8, u8, u8); 3] = [" + ", ".join(f"({11 + i}, {r}, {g}, {b})" for i, (r, g, b) in enumerate(BADGE_COLOURS)) + "];",
             f"pub const MASK_WORD: usize = {offsets['word']};", f"pub const MASK_SWOOSH: usize = {offsets['swoosh']};",
             f"pub const MASK_TAG: usize = {offsets['tag']};", f"pub const WIDTH: i32 = {bw};", f"pub const HEIGHT: i32 = {bh};",
             f"pub const ANCHOR: (i32, i32) = ({ANCHOR_DX}, {ANCHOR_DY});",
             f"pub const TEST_CANVAS: (usize, usize) = ({CANVAS[0]}, {CANVAS[1]});", f"pub const TEST_ORIGIN: (i32, i32) = ({TEXT_ORIGIN[0]}, {TEXT_ORIGIN[1]});",
             f"pub const TEST_HASH: u32 = {canvas_hash()};", "",
             "// The O2 PROM's read-only chunk is full, so its build puts this in the data chunk.",
             '#[cfg_attr(feature = "data-section", unsafe(link_section = ".data.boot_art"))]',
             f"pub static ART: [u8; {len(data)}] = ["]
    for i in range(0, len(data), 24):
        lines.append("    " + ", ".join(f"{b}" for b in data[i:i + 24]) + ",")
    lines.append("];")
    Path(path).write_text("\n".join(lines) + "\n")
    print(f"{len(data)} bytes of art data, badge {bw} by {bh}, test hash {canvas_hash():#010x}")


def verify(shot, limit=800):
    """Compare the badge area of a console=g screendump (PPM or PNG) with the mockup (badges/7-chrome-menu.png).

    A pixel differs when a channel is more than 12 apart (the mockup's background ramp is a step or two
    off the PROM's). The rest is edge pixels: the mockup shears with an image transform, the PROM shifts each row."""
    want = Image.open(Path(__file__).parent / "badges" / "7-chrome-menu.png").convert("RGB")
    got = Image.open(shot).convert("RGB")
    _, _, (bw, bh) = art()
    box = (OX - 8, OY - 8, OX + bw + 8, OY + bh + 8)
    diff = sum(1 for a, b in zip(want.crop(box).getdata(), got.crop(box).getdata()) if max(abs(p - q) for p, q in zip(a, b)) > 12)
    print(f"badge area {box}: {diff} pixels differ from the mockup (limit {limit})")
    got.crop(box).resize(((box[2] - box[0]) * 4, (box[3] - box[1]) * 4), Image.NEAREST).save(Path(shot).with_suffix(".4x.png"))
    return diff > limit


# The lockup (mark, 12 pixels, wordmark) from x = 150, 868 down 79 rows, with 10 pixels round it.
ART_BOX = (140, 858, 440, 958)


def check(shot, ref, box="badge"):
    """Count the pixels of a screendump that differ from the reference outside BOX: `badge` (ART_BOX, which holds the badge), `none`
    (the whole image must be equal) or X0,Y0,X1,Y1. Exact: the PROM draws the same bytes every time."""
    want, got = Image.open(ref).convert("RGB"), Image.open(shot).convert("RGB")
    if want.size != got.size:
        print(f"size {got.size} is not the reference's {want.size}")
        return 1
    if box == "badge":
        box = ART_BOX
    elif box != "none":
        box = tuple(int(v) for v in box.split(","))
    else:
        box = (0, 0, 0, 0)
    r, g, b = ImageChops.difference(want, got).split()
    diff = ImageChops.lighter(ImageChops.lighter(r, g), b).point(lambda v: 255 if v else 0)
    diff.paste(0, box)
    bad = diff.histogram()[255]
    print(f"{bad} pixels differ from {Path(ref).name} outside {box}" + (f", first in {diff.getbbox()}" if bad else ""))
    return bad


def glint_pair(a, b):
    """Count the pixels that differ between two screendumps of one boot as (inside ART_BOX, outside it), or None when the sizes differ."""
    im_a, im_b = Image.open(a).convert("RGB"), Image.open(b).convert("RGB")
    if im_a.size != im_b.size:
        print(f"{Path(a).name} is {im_a.size} but {Path(b).name} is {im_b.size}")
        return None
    r, g, bl = ImageChops.difference(im_a, im_b).split()
    diff = ImageChops.lighter(ImageChops.lighter(r, g), bl).point(lambda v: 255 if v else 0)
    total = diff.histogram()[255]
    inside = diff.crop(ART_BOX).histogram()[255]
    return inside, total - inside


def glint(a, b):
    """Exit status for --glint: 0 when the shots differ only inside ART_BOX, 1 on any pixel outside it, 2 when the sizes differ."""
    got = glint_pair(a, b)
    if got is None:
        return 2
    inside, outside = got
    print(f"{inside} pixels differ inside {ART_BOX}, {outside} outside")
    return 1 if outside else 0


def glint_any(shots):
    """Exit status for --glint-any: every shot matches the first outside ART_BOX and at least one differs inside it."""
    if len(shots) < 2:
        print("need at least two shots")
        return 2
    moved, status = 0, 0
    for shot in shots[1:]:
        got = glint_pair(shots[0], shot)
        if got is None:
            return 2
        print(f"{Path(shot).name}: {got[0]} inside, {got[1]} outside")
        moved += got[0]
        status |= got[1] > 0
    if not moved:
        print("no shot differs inside the box: the animation never moved")
    return 1 if status or not moved else 0


if __name__ == "__main__":
    if sys.argv[1] == "--art":
        write_art(sys.argv[2] if len(sys.argv) > 2 else CRATE_ART)
    elif sys.argv[1] == "--check":
        sys.exit(1 if check(*sys.argv[2:5]) else 0)
    elif sys.argv[1] == "--glint":
        sys.exit(glint(*sys.argv[2:4]))
    elif sys.argv[1] == "--glint-any":
        sys.exit(glint_any(sys.argv[2:]))
    elif sys.argv[1] == "--verify":
        sys.exit(1 if verify(sys.argv[2]) else 0)
    else:
        main(sys.argv[1])
        make_badges(sys.argv[1])
