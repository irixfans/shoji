#!/usr/bin/env python3
"""List the translation blocks a stock capture ran in the base I/O PROM, as offsets from its load address.

    executed.py TRACE [--to-record N] [--functions FILE] > executed.d/NAME.txt

TRACE is a stock capture made with `--tb` from the monitor's first instruction (`dev from pc`). A block counts when
its address lies in the monitor's image at 0xc000000011c00000 or at the uncached alias 0xa800000001c00000 it runs
from before it maps itself. Output is `offset length` of the first run of each block, the longest length where one start
ran under both aliases. --to-record stops at that record number (a slice's end); --functions adds a count of the
functions the blocks fall in, to stderr.
"""
import bisect
import json
import sys

BASES = (0xC000000011C00000, 0xA800000001C00000)
SIZE = 0x400000


def main(argv):
    path = argv[1]
    limit = int(argv[argv.index("--to-record") + 1]) if "--to-record" in argv else None
    best = {}
    with open(path) as f:
        f.readline()
        for line in f:
            if '"k":"tb"' not in line:
                continue
            rec = json.loads(line)
            if limit is not None and rec["n"] > limit:
                break
            va = int(rec["va"], 16)
            for base in BASES:
                if 0 <= va - base < SIZE:
                    best[va - base] = max(best.get(va - base, 0), rec["len"])
    print("# offset length of the first run of each block the stock run executes in the base I/O PROM, from its first instruction%s (executed.py)"
          % ("" if limit is None else " to record %d" % limit))
    for off in sorted(best):
        print("0x%05x 0x%x" % (off, best[off]))
    if "--functions" in argv:
        starts, sizes = [], {}
        for line in open(argv[argv.index("--functions") + 1]):
            if line.strip() and not line.startswith("#"):
                o, s, _ = line.split()
                starts.append(int(o, 16))
                sizes[int(o, 16)] = int(s, 16)
        starts.sort()
        run = {starts[max(0, bisect.bisect_right(starts, off) - 1)] for off in best}
        print("executed: %d blocks, %d functions, %d bytes of them" % (len(best), len(run), sum(sizes[s] for s in run)), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
