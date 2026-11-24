"""Lay the 4.18 firmware segment out at its run-time addresses, for the recorders.

    python3 fw418_flat.py SEGMENT.bin fw418.flat

SEGMENT.bin is the promkit unpack of the image's firmware segment (sha256 below). Each load-map
chunk is copied from its own offset in the segment, which the promkit region records give: text
starts at 0, read-only data at 0x48e78 and initialised data at 0x54110, past the 8-byte and
0x10-byte chunk records. Copying the segment from offset 0 would put both later chunks 8 and 16
bytes off.
"""
import hashlib
import sys

SEGMENT_SHA256 = "9cfc303d756516248f9ffb24894dda06a152feff21efd761655787e131235242"
BASE = 0x81000000
SIZE = 0x60000
# (run-time address, offset in the segment, length)
CHUNKS = [
    (0x81000000, 0x0, 0x48E70),
    (0x81048E70, 0x48E78, 0xB290),
    (0x81054100, 0x54110, 0xBEE0),
]


def main():
    seg = open(sys.argv[1], "rb").read()
    if hashlib.sha256(seg).hexdigest() != SEGMENT_SHA256:
        sys.exit("not the 4.18 firmware segment")
    flat = bytearray(SIZE)
    for addr, off, n in CHUNKS:
        flat[addr - BASE:addr - BASE + n] = seg[off:off + n]
    with open(sys.argv[2], "xb") as out:
        out.write(bytes(flat))


if __name__ == "__main__":
    main()
