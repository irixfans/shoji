# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools[woff]>=4.50"]
# ///
"""Turn the 13 pixel strike of Wine's MS Sans Serif stand-in into web fonts. usage: uv run ntfont.py

Browsers ignore bitmap strikes, so each lit pixel becomes a square outline. Bold smears one pixel right, as GDI does.
"""
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

FONTS = Path(__file__).resolve().parent.parent / "src" / "fonts"
ASCENT, DESCENT, UNIT = 11, 2, 100
EM = (ASCENT + DESCENT) * UNIT


def strike(font):
    """{glyph name: (rows of pixels as sets of columns by height above the baseline, advance)}"""
    index = next(i for i, s in enumerate(font["EBLC"].strikes) if s.bitmapSizeTable.ppemY == ASCENT + DESCENT)
    # glyphs that share one size keep their metrics in the index table
    shared = {n: t.metrics for t in font["EBLC"].strikes[index].indexSubTables if hasattr(t, "metrics") for n in t.names}
    out = {}
    for name, glyph in font["EBDT"].strikeData[index].items():
        glyph.decompile()
        m = shared[name] if name in shared else glyph.metrics
        left = getattr(m, "BearingX", getattr(m, "horiBearingX", 0))
        top = getattr(m, "BearingY", getattr(m, "horiBearingY", 0))
        advance = getattr(m, "Advance", getattr(m, "horiAdvance", 0))
        pixels = set()
        for row in range(m.height):
            bits = glyph.getRow(row, bitDepth=1, metrics=m)
            for col in range(m.width):
                if bits[col // 8] & (0x80 >> (col % 8)):
                    pixels.add((left + col, top - 1 - row))
        out[name] = (pixels, advance)
    return out


def build(source, glyphs, bold):
    order = source.getGlyphOrder()
    outlines, metrics = {}, {}
    for name in order:
        pixels, advance = glyphs.get(name, (set(), 0))
        if bold and advance:
            pixels = pixels | {(x + 1, y) for x, y in pixels}
            advance += 1
        pen = TTGlyphPen(None)
        for x, y in sorted(pixels):
            x0, y0 = x * UNIT, y * UNIT
            pen.moveTo((x0, y0))
            for point in ((x0, y0 + UNIT), (x0 + UNIT, y0 + UNIT), (x0 + UNIT, y0)):
                pen.lineTo(point)
            pen.closePath()
        outlines[name] = pen.glyph()
        metrics[name] = (advance * UNIT, min((x for x, _ in pixels), default=0) * UNIT)
    fb = FontBuilder(EM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(source.getBestCmap())
    fb.setupGlyf(outlines)
    fb.setupHorizontalMetrics(metrics)
    fb.setupHorizontalHeader(ascent=ASCENT * UNIT, descent=-DESCENT * UNIT)
    fb.setupNameTable({"familyName": "Wine Sans Serif", "styleName": "Bold" if bold else "Regular",
                       "copyright": source["name"].getDebugName(0)})
    fb.setupOS2(sTypoAscender=ASCENT * UNIT, sTypoDescender=-DESCENT * UNIT, usWinAscent=ASCENT * UNIT, usWinDescent=DESCENT * UNIT)
    fb.setupPost()
    fb.font.flavor = "woff2"
    fb.font.recalcTimestamp = False
    fb.font["head"].created = fb.font["head"].modified = source["head"].created
    fb.font.save(FONTS / f"wine-sserif-{'bold' if bold else 'regular'}.woff2")


def main():
    source = TTFont(FONTS / "wine-sserif.ttf")
    glyphs = strike(source)
    for bold in (False, True):
        build(source, glyphs, bold)


main()
