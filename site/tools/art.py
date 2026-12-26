# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=11"]
# ///
"""Regenerate site/src/art. usage: uv run art.py MARKS_DIR

MARKS_DIR holds wordmark.png and logos.png, written at scale 1 by shojiart's `wordmark` and `logos` examples.
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops

OUT = Path(__file__).resolve().parent.parent / "src" / "art"
MENU = (0x60, 0x60, 0x70)  # the examples' background colour


def keyed(path):
    img = Image.open(path).convert("RGB")
    diff = ImageChops.difference(img, Image.new("RGB", img.size, MENU)).convert("L")
    out = img.convert("RGBA")
    out.putalpha(diff.point(lambda v: 255 if v else 0))
    return out


def save_mark(img, name):
    img = img.crop(img.getbbox())
    img.resize((img.width * 4, img.height * 4), Image.NEAREST).save(OUT / name, optimize=True)


def main():
    marks = Path(sys.argv[1])
    save_mark(keyed(marks / "wordmark.png"), "badge.png")
    logos = keyed(marks / "logos.png")
    # the flag lockup is the lower of the two; the cube above it stays off the site
    save_mark(logos.crop((0, logos.height // 2, logos.width, logos.height)), "flag-lockup.png")


main()
