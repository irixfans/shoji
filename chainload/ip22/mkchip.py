#!/usr/bin/env python3
"""usage: python3 -I mkchip.py PROM-PATCH.TXT STOCK-PROM.BIN OUT.BIN

Writes the image of a modified PROM chip: the user's stock IP24 5.3 Rev B10 or IP22 5.3 Rev E image with the words of
the patch file (`mkpatch.sh`'s output, the same file iris applies at load) written at their offsets. The stock image
is the user's own and is never committed. Refuses an image whose size or SHA-256 is not the one the patch names, and
says so when the image is one of the usual byte-swapped dumps of it. No checksum is recomputed: whether the stock PROM
tests one at power-on is unknown, and which flash part the image is programmed into is not identified here.
"""
import hashlib
import sys
from pathlib import Path

IMAGE_BYTES = 524288
# the patch file names its PROM by blake3 (what iris checks); the SHA-256 is what the gr2 and shoji notes record for the same file
PROMS = {
    "08712626f4b43cc3b42c439f73f48c2ecc45888643f0f1879b2f0809989bb7c5": ("IP24 5.3 Rev B10", "333a0b2e39bb828a28a758b6f633ae7290030129dc747297a1be68dc317b86ae"),
    "cb37a7122629b367e418eda87660a627a2e7d79a7cf28401bd1162b90328d57a": ("IP22 5.3 Rev E", "7b3eb33889bcc40c3dadc7093c06d3e221b6e2a5073acc556f62932b08b6cd8a"),
}


class Refused(Exception):
    pass


def parse(text):
    """The board's blake3 pin and the (offset, word) pairs of a patch file."""
    pin, words = None, {}
    for line in text.splitlines():
        if line.startswith("prom-blake3 "):
            pin = line.split()[1]
        elif line and not line.startswith("#"):
            off, word = line.split()
            off, word = int(off, 16), int(word, 16)
            if off in words or off % 4 or not 0 <= word <= 0xFFFFFFFF:
                raise Refused(f"patch line {line!r} repeats an offset, is not word aligned or is not a word")
            words[off] = word
    if pin not in PROMS:
        raise Refused(f"the patch is pinned to {pin}, which is neither known PROM")
    if not words:
        raise Refused("the patch has no words")
    return pin, words


def swapped(data):
    """The 16-bit and 32-bit byte-swapped forms of an image, which EPROM readers produce."""
    h = bytearray(data)
    h[0::2], h[1::2] = data[1::2], data[0::2]
    w = bytearray(data)
    for i in range(4):
        w[i::4] = data[3 - i::4]
    return {"16-bit byte-swapped": bytes(h), "32-bit byte-swapped": bytes(w)}


def apply(patch_text, image):
    """The modified image, or Refused."""
    pin, words = parse(patch_text)
    name, sha = PROMS[pin]
    if len(image) != IMAGE_BYTES:
        raise Refused(f"the image is {len(image)} bytes, the {name} PROM is {IMAGE_BYTES}")
    if hashlib.sha256(image).hexdigest() != sha:
        for form, data in swapped(image).items():
            if hashlib.sha256(data).hexdigest() == sha:
                raise Refused(f"this is the {name} PROM as a {form} dump, which this tool does not undo; swap it back first")
        raise Refused(f"the image is not the {name} PROM (SHA-256 {sha})")
    out = bytearray(image)
    for off, word in words.items():
        if off + 4 > len(out):
            raise Refused(f"patch offset {off:#x} is outside the image")
        out[off:off + 4] = word.to_bytes(4, "big")
    changed = [o for o in words if out[o:o + 4] != image[o:o + 4]]
    if not changed:
        raise Refused("the image already holds every patch word")
    return bytes(out)


def main(argv):
    if len(argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    try:
        out = apply(Path(argv[1]).read_text(), Path(argv[2]).read_bytes())
    except Refused as e:
        print(f"mkchip: {e}", file=sys.stderr)
        return 1
    Path(argv[3]).write_bytes(out)
    print(f"mkchip: {argv[3]}: {len(out)} bytes, SHA-256 {hashlib.sha256(out).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
