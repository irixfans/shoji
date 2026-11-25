#!/usr/bin/env python3
"""List the translation blocks a stock capture ran in the PROM, as flash offsets.

    executed.py TRACE > executed.d/NAME.txt

TRACE is a stock capture made with `--tb`. A block counts when its virtual address lies in the reset
alias (0xbfc00000) or the mapped window (0x1fc00000), whether the PROM ran it from flash or, after the
copy, from its RAM copy at the same addresses. The offset is the address minus its window's base; a
start that ran under both aliases keeps the longer length.
"""
import json
import sys

WINDOWS = (0xBFC00000, 0x1FC00000)
SIZE = 0xDDDD0


def main(argv):
    path = argv[1]
    best = {}
    with open(path) as f:
        for line in f:
            if '"k":"tb"' not in line:
                continue
            rec = json.loads(line)
            va = int(rec["va"], 16) & 0xFFFFFFFF
            for base in WINDOWS:
                if base <= va < base + SIZE:
                    off = va - base
                    best[off] = max(best.get(off, 0), rec["len"])
    for off in sorted(best):
        print("%#07x %#x" % (off, best[off]))


if __name__ == "__main__":
    main(sys.argv)
