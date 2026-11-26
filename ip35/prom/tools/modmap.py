#!/usr/bin/env python3
"""Where the IP35 PROM rebuild stands: functions, the ones a stock slice executes, the ones rebuilt.

    modmap.py [SLICE ...]            run from ip35/prom; a table per slice (default: every executed.d/*.txt)
    modmap.py --unrebuilt SLICE      the executed functions not rebuilt yet, as `offset size`

functions.txt is the function list, each executed.d/NAME.txt the blocks (`offset length`) the stock run of slice NAME ran
from reset (tools/executed.py of origint/prom writes them), and the `.text.fn_<offset>` sections in src/ are the rebuilt
functions. A function counts as executed when a block starts inside it.
"""
import bisect
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent.parent


def functions():
    out = []
    for line in (HERE / "functions.txt").read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off, size, _ = line.split()
            out.append((int(off, 16), int(size, 16)))
    return sorted(out)


def rebuilt():
    found = set()
    for p in (HERE / "src").glob("*.rs"):
        found |= {int(m, 16) for m in re.findall(r"\.text\.(?:k1\.)?fn_([0-9a-f]+)", p.read_text())}
    return found


def executed(name, fns):
    starts = [f[0] for f in fns]
    hit = set()
    for line in (HERE / "executed.d" / (name + ".txt")).read_text().splitlines():
        if line.strip():
            i = bisect.bisect_right(starts, int(line.split()[0], 16)) - 1
            if i >= 0:
                hit.add(fns[i])
    return hit


def main(argv):
    fns, done = functions(), rebuilt()
    if argv[:1] == ["--unrebuilt"]:
        for off, size in sorted(executed(argv[1], fns)):
            if off not in done:
                print("%#07x %#x" % (off, size))
        return 0
    names = argv or sorted(p.stem for p in (HERE / "executed.d").glob("*.txt"))
    print("%d functions, %d bytes; %d rebuilt, %d bytes" % (len(fns), sum(s for _, s in fns), len(done),
                                                           sum(s for o, s in fns if o in done)))
    for n in names:
        ex = executed(n, fns)
        r = [f for f in ex if f[0] in done]
        print("slice %s: %d functions executed (%d bytes), %d rebuilt (%d bytes)" %
              (n, len(ex), sum(s for _, s in ex), len(r), sum(s for _, s in r)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
