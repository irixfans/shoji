#!/usr/bin/env python3
"""List the translation blocks a stock capture ran in the PROM, as flash offsets.

    executed.py TRACE [SIZE] [--window BASE ...] > executed.d/NAME.txt

TRACE is a stock capture made with `--tb`. A block counts when its virtual address lies in the reset
alias (0xbfc00000) or the mapped window (0x1fc00000), whether the PROM ran it from flash or, after the
copy, from its RAM copy at the same addresses. The offset is the address minus its window's base; a
start that ran under both aliases keeps the longer length. SIZE (default 0xdddd0, the IP27 PROM's)
is where the PROM's code ends. --window names the aliases instead (the Indy PROM, on iris, runs from
0xbfc00000 and from the cached 0x9fc00000; iris's blocks carry sign-extended addresses, which the
32-bit mask drops).
"""
import json
import sys

WINDOWS = (0xBFC00000, 0x1FC00000)
SIZE = 0xDDDD0


def main(argv):
    argv = list(argv)
    windows = []
    while "--window" in argv:
        i = argv.index("--window")
        windows.append(int(argv[i + 1], 0))
        del argv[i:i + 2]
    path = argv[1]
    size = int(argv[2], 0) if len(argv) > 2 else SIZE
    best = {}
    with open(path) as f:
        for line in f:
            if '"k":"tb"' not in line:
                continue
            rec = json.loads(line)
            va = int(rec["va"], 16) & 0xFFFFFFFF
            for base in windows or WINDOWS:
                if base <= va < base + size:
                    off = va - base
                    best[off] = max(best.get(off, 0), rec["len"])
    for off in sorted(best):
        print("%#07x %#x" % (off, best[off]))


if __name__ == "__main__":
    main(sys.argv)
