#!/usr/bin/env python3
"""The flash image of a little-endian IP27 PROM that boots on its own: the image `freelink.py image` writes from a little-endian ELF, the
ARC layer in its slot, the mode word set little-endian, stored for the way a little-endian CPU reads the node's flash.

    ip27le.py image LE_IMAGE.bin LAYER.bin OUT [--lane pairs|words|bytes] [--origin200]
    ip27le.py check FLASH LE_IMAGE.bin LAYER.bin [--lane pairs|words|bytes] [--origin200]
    ip27le.py fits LAYER.bin        fails unless the layer and its record page fit their range

What a little-endian CPU reads from a flash word is not known for the real part (chips platforms/ip27/dual-boot.md does not exist yet;
`crates/nodeflash` names the readings). `--lane` says which reading the image is stored for, `pairs` being QEMU's IP27 model (commit `26d07c743ec`):
a doubleword arrives unchanged, so a word at A comes from A ^ 4. The image is the PROM's RAM image with every 8-byte block (`words`:
4-byte, `bytes`: none) reversed, so the CPU sees the flash as ordinary little-endian memory holding that image: instruction fetches,
byte reads of strings, and the PROM's copy and compare loops all work unchanged. Three ranges are stored as they are, because the
node controller or the PROM's lane helper reads them as bytes: the configuration record at 0x60 (the mode word and the signature),
the layer's slot table, and the layer's own range (`le_reserve` in freelink.py).

The slot table sits at flash 0x5b1b8, in a pointer table SGI's code never reads (data.txt, `dead`), where ip27pack.py also puts it;
the record page and the layer follow each other in the reserved range. The image's byte sum stays zero through the record's balance byte.
"""
import argparse
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import freelink  # noqa: E402
import layerslot  # noqa: E402

FLASH_END = 0xE0000         # the code area: 14 sectors of 64 KiB
RECORD = (0x60, 0xB0)       # the configuration record: 80 bytes
MODE_WORD = 0x64
MODE_BIG_ENDIAN = 1 << 15   # mode-word bit 15 (MemEnd): set is big-endian
BALANCE = 0x97              # the record byte the flash tools set so the PROM's byte sum stays zero
# The Origin 200's record words (offset, value): flash read cycles, machine type, flash write cycles. The stock payload carries the
# Origin 2000's (8, 0, 1); QEMU patches these three into an unbound `-bios` flash only, so a bound flash needs them. The cycle counts have
# no public source (QEMU prom-image.rst), the machine type is OpenBSD's.
ORIGIN200_RECORD = ((0x8C, 15), (0x90, 1), (0x9C, 4))
SLOT_TABLE = layerslot.TABLE["ip27"]
RESERVE = freelink.PORTS["ip27"]["le_reserve"]
LAYER_AT = RESERVE[0]
WORDS_AT = (0xDD700, 0xDD708)   # the end and start of the PROM's image, which give the length its byte sum covers
BLOCK = {"pairs": 8, "words": 4, "bytes": 1}


def raw_ranges():
    """The flash ranges stored as they are, not as the CPU reads them."""
    return [RECORD, (SLOT_TABLE, SLOT_TABLE + layerslot.TABLE_BYTES), RESERVE]


def encode(image, lane):
    """The flash bytes for `image` (or the image for flash bytes: the reversal is its own inverse)."""
    n = BLOCK[lane]
    out = bytearray(image)
    if n == 1:
        return bytes(out)
    for at in range(0, len(out) - len(out) % n, n):
        if not any(lo <= at < hi for lo, hi in raw_ranges()):
            out[at:at + n] = out[at:at + n][::-1]
    return bytes(out)


def sum_length(image):
    end, start = (struct.unpack_from("<Q", image, o)[0] for o in WORDS_AT)       # in the gp table, which a little-endian image stores in the CPU's order
    return end - start


def slot_blob(layer):
    """The record page and the layer, refused when the reserved range cannot hold them."""
    data = layerslot.blob("ip27", layer)
    if len(data) > RESERVE[1] - LAYER_AT:
        raise SystemExit("ip27le: the layer and its record page are %d bytes, the reserved range holds %d" % (len(data), RESERVE[1] - LAYER_AT))
    return data


def flash_image(le_image, layer, lane="pairs", origin200=False):
    if len(le_image) > FLASH_END:
        raise SystemExit("ip27le: the image is %d bytes, the code area %d" % (len(le_image), FLASH_END))
    img = bytearray(le_image) + b"\xff" * (FLASH_END - len(le_image))
    if any(b not in (0, 0xFF) for b in img[RESERVE[0]:RESERVE[1]]):
        raise SystemExit("ip27le: the image has code in the range reserved for the layer")
    data = slot_blob(layer)
    img[RESERVE[0]:RESERVE[1]] = b"\xff" * (RESERVE[1] - RESERVE[0])
    img[LAYER_AT:LAYER_AT + len(data)] = data
    img[SLOT_TABLE:SLOT_TABLE + layerslot.TABLE_BYTES] = b"\xff" * layerslot.TABLE_BYTES
    t = layerslot.table([(LAYER_AT, len(data))])
    img[SLOT_TABLE:SLOT_TABLE + len(t)] = t
    mode, = struct.unpack_from(">I", img, MODE_WORD)
    struct.pack_into(">I", img, MODE_WORD, mode & ~MODE_BIG_ENDIAN)
    for at, word in ORIGIN200_RECORD if origin200 else ():
        struct.pack_into(">I", img, at, word)
    n = sum_length(img)
    img[BALANCE] = (img[BALANCE] - sum(img[:n])) & 0xFF
    return encode(bytes(img), lane)


def check(flash, le_image, layer, lane="pairs", origin200=False):
    """What is wrong with `flash`; empty when it holds the image, the layer in its slot, a little-endian mode word and a zero sum."""
    errs = []
    if len(flash) != FLASH_END:
        return ["the flash is %d bytes, the code area %d" % (len(flash), FLASH_END)]
    img = encode(flash, lane)
    skip = raw_ranges() + [(BALANCE, BALANCE + 1), (MODE_WORD, MODE_WORD + 4)]
    for at in range(len(le_image)):
        if at < len(le_image) and img[at] != le_image[at] and not any(lo <= at < hi for lo, hi in skip):
            errs.append("flash byte %#x is not the image's" % at)
            break
    mode, = struct.unpack_from(">I", img, MODE_WORD)
    if mode & MODE_BIG_ENDIAN:
        errs.append("the mode word %#x is big-endian" % mode)
    for at, word in ORIGIN200_RECORD if origin200 else ():
        if struct.unpack_from(">I", img, at)[0] != word:
            errs.append("the record word at %#x is %#x, not the Origin 200's %d (%s)" % (at, struct.unpack_from(">I", img, at)[0], word, "machine type" if at == 0x90 else "flash cycles"))
    got = layerslot.read(img, SLOT_TABLE)
    if got != layerslot.blob("ip27", layer):
        errs.append("the slot table does not give the record page and the layer")
    if sum(img[:sum_length(img)]) & 0xFF:
        errs.append("the image's bytes do not sum to zero")
    return errs


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("cmd", choices=("image", "check", "fits"))
    ap.add_argument("files", nargs="+")
    ap.add_argument("--lane", choices=sorted(BLOCK), default="pairs")
    ap.add_argument("--origin200", action="store_true", help="set the Origin 200's machine type and flash cycles in the record")
    a = ap.parse_args(argv)
    if a.cmd == "image" and len(a.files) == 3:
        le, layer, out = (Path(f) for f in a.files)
        Path(out).write_bytes(flash_image(le.read_bytes(), layer.read_bytes(), a.lane, a.origin200))
        print("ip27le: %d byte flash, layer at %#x, slot table at %#x, lane %s" % (FLASH_END, LAYER_AT, SLOT_TABLE, a.lane))
        return 0
    if a.cmd == "check" and len(a.files) == 3:
        flash, le, layer = (Path(f).read_bytes() for f in a.files)
        errs = check(flash, le, layer, a.lane, a.origin200)
        for e in errs:
            print("ip27le: " + e, file=sys.stderr)
        if not errs:
            print("ip27le: ok")
        return 1 if errs else 0
    if a.cmd == "fits" and len(a.files) == 1:
        n = len(slot_blob(Path(a.files[0]).read_bytes()))
        print("ip27le: the layer and its record page are %d of %d bytes" % (n, RESERVE[1] - LAYER_AT))
        return 0
    ap.error("wrong number of files")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
