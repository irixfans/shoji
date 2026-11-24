"""Record SGI's version segment finder (0x81003fa4) on generated flash images. Writes
tests/version_segment_stock.txt, which the fw_version_segment tests replay.

    tools/re-run --workspace DIR python3 rec/version_segment_stock.py > version_segment_stock.txt

DIR/rec holds uc.py, fw418.flat and this script. The flash area descriptor the finder reads
(0x81054f58) is pointed at an image in RAM; the assertion routine is replaced by a stop that
reports its line argument.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_INTR
from uc import load_flat, se

AREA = 0x81054F58
FINDER = 0x81003FA4
ASSERT = 0x81003F5C
BASE = 0x80100000
SIZE = 0x800

# (name, offset, length, marker_at (offset in body or None), marker bytes, damage)
CASES = {
    "marker-at-body-start": [(b"version", 0x100, 0x480, 0, b"VSEGOK\0", "")],
    "marker-at-offset-8": [(b"version", 0x100, 0x480, 8, b"VSEGOK\0", "")],
    "marker-unaligned": [(b"version", 0x100, 0x480, 0x1d3, b"VSEGOK\0", "")],
    "marker-last-scanned-byte": [(b"version", 0x100, 0x480, 0x3ff, b"VSEGOK\0", "")],
    "marker-past-the-scan": [(b"version", 0x100, 0x480, 0x400, b"VSEGOK\0", "")],
    "marker-is-a-prefix": [(b"version", 0x100, 0x480, 0x10, b"VSEGOKX\0", "")],
    "marker-without-terminator-then-good": [(b"version", 0x100, 0x480, 0x10, b"VSEGOK", "")],
    "no-marker": [(b"version", 0x100, 0x480, None, b"", "")],
    "env-first": [(b"env", 0x100, 0x100, None, b"", ""), (b"version", 0x300, 0x480, 4, b"VSEGOK\0", "")],
    "damaged-version-header": [(b"version", 0x100, 0x480, 4, b"VSEGOK\0", "header"), (b"env", 0x600, 0x100, None, b"", "")],
    "two-versions-first-without-marker": [(b"version", 0x100, 0x440, None, b"", ""), (b"version", 0x540, 0x2c0, 4, b"VSEGOK\0", "")],
    "version-name-prefix-only": [(b"versio", 0x100, 0x480, 4, b"VSEGOK\0", "")],
    "version-name-longer": [(b"version2", 0x100, 0x480, 4, b"VSEGOK\0", "")],
    "no-segments": [],
}


def build(spec):
    img = bytearray(SIZE)
    for name, off, length, at, marker, damage in spec:
        seg = bytearray(min(length, SIZE - off))
        seg[8:12] = b"SHDR"
        seg[12:16] = struct.pack(">I", length)
        seg[16] = len(name)
        seg[20:20 + len(name)] = name
        if at is not None and 0x40 + at + len(marker) <= len(seg):
            seg[0x40 + at:0x40 + at + len(marker)] = marker
        hsum = sum(struct.unpack(">15I", seg[:0x3C])) & 0xFFFFFFFF
        seg[0x3C:0x40] = struct.pack(">I", -hsum & 0xFFFFFFFF)
        if damage == "header":
            seg[0x20] ^= 1
        img[off:off + len(seg)] = seg
    return bytes(img)


def run(image):
    fw = load_flat("/work/rec/fw418.flat")
    mu = fw.mu
    fw.wb(BASE, image)
    for i, v in enumerate((BASE, BASE + SIZE, 0x100, SIZE)):
        fw.w32(AREA + 4 * i, v)
    for i, c in enumerate([0x0000000C, 0x03E00008, 0]):
        fw.w32(ASSERT + 4 * i, c)
    stopped = []

    def intr(uc, no, ud):
        stopped.append(uc.reg_read(mc.UC_MIPS_REG_6) & 0xFFFFFFFF)
        uc.emu_stop()

    mu.hook_add(UC_HOOK_INTR, intr)
    fw.call(FINDER)
    if stopped:
        return "assert 0x%x" % stopped[0]
    return "at 0x%x" % ((mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF) - BASE)


def main():
    sys.stdout.write("# Recorded from the 4.18 firmware's version finder under an emulator; see tests/record/version_segment_stock.py\n")
    for name, spec in CASES.items():
        image = build(spec)
        sys.stdout.write("CASE %s\nIMAGE %s\nRESULT %s\nEND\n" % (name, image.hex(), run(image)))


main()
