#!/usr/bin/env python3
"""Pair the functions of the two base I/O PROM builds: the copy nested in the CPU PROM and the base I/O card's.

    xmap.py NESTED.elf NESTED_FUNCTIONS CARD.elf CARD_FUNCTIONS > map.txt

The two 6.156 builds (11:05:48 and 11:26:28 AM, 18 Nov 2003) differ: the card's has about 32 KB more code. A function
is matched when its words agree once call targets and the immediates that build an address (lui, ori, addiu, daddiu
and the like) are set aside, and the two sequences of functions are aligned in order, so a repeated small function is
paired with its neighbour's. Output lines are `nested-offset card-offset nested-size card-size`, offsets from the load
address; `=` after the sizes marks bytes that are equal outright. A pair says the code is the same up to addresses, not that
a rebuilt function for one build is right for the other.
"""
import difflib
import struct
import sys
from pathlib import Path

ADDRESS_OPS = {0x0F, 0x0D, 0x09, 0x19, 0x08, 0x18, 0x0C, 0x0A, 0x0B, 0x0E}      # lui ori addiu daddiu addi daddi andi slti sltiu xori


def functions(path):
    out = []
    for line in Path(path).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off, size, _ = line.split()
            out.append((int(off, 16), int(size, 16)))
    return out


def skeleton(data, off, size):
    out = bytearray()
    for i in range(off, off + size, 4):
        w, = struct.unpack_from(">I", data, i)
        op = w >> 26
        if op in (2, 3):
            w &= 0xFC000000
        elif op in ADDRESS_OPS:
            w &= 0xFFFF0000
        out += struct.pack(">I", w)
    return bytes(out)


def main(argv):
    a, b = Path(argv[1]).read_bytes(), Path(argv[3]).read_bytes()
    fa, fb = functions(argv[2]), functions(argv[4])
    ka, kb = [skeleton(a, *f) for f in fa], [skeleton(b, *f) for f in fb]
    sm = difflib.SequenceMatcher(None, ka, kb, autojunk=False)
    print("# nested-offset card-offset nested-size card-size; = when the bytes are equal. Functions paired by their words with addresses set aside (xmap.py)")
    n = 0
    for blk in sm.get_matching_blocks():
        for k in range(blk.size):
            (oa, sa), (ob, sb) = fa[blk.a + k], fb[blk.b + k]
            same = a[oa:oa + sa] == b[ob:ob + sb]
            print("0x%05x 0x%05x 0x%x 0x%x%s" % (oa, ob, sa, sb, " =" if same else ""))
            n += 1
    print("xmap: %d of %d and %d functions paired" % (n, len(fa), len(fb)), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
