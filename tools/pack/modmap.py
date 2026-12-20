#!/usr/bin/env python3
"""Where a PROM rebuild stands: its functions, the ones a stock slice executes, the ones rebuilt.

    modmap.py CRATE [SLICE ...]          a table per slice (default: every executed.d/*.txt)
    modmap.py CRATE --unrebuilt SLICE    the executed functions not rebuilt yet, as `offset size`, smallest first

CRATE is the rebuild's directory (ip22/prom, ip35/prom). Its functions.txt is the function list, each
executed.d/NAME.txt the blocks (`offset length`) the stock run of slice NAME ran from reset
(ip27/prom/tools/executed.py writes them), and the `.text.fn_<offset>` sections in src/ are the rebuilt functions.
A function counts as executed when a block starts inside it. `data_` entries (inline text) are not functions.
"""
import bisect
import pathlib
import re
import sys


def functions(crate):
    out = []
    for line in (crate / "functions.txt").read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off, size, name = line.split()
            if not name.startswith("data_"):
                out.append((int(off, 16), int(size, 16)))
    return sorted(out)


def rebuilt(crate):
    found = set()
    for p in (crate / "src").glob("*.rs"):
        found |= {int(m, 16) for m in re.findall(r"\.text\.(?:k1\.|ovf\.)?fn_([0-9a-f]+)", p.read_text())}
    return found


def executed(crate, name, fns):
    starts = [f[0] for f in fns]
    hit = set()
    for line in (crate / "executed.d" / (name + ".txt")).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            i = bisect.bisect_right(starts, int(line.split()[0], 16)) - 1
            if i >= 0:
                hit.add(fns[i])
    return hit


def main(argv):
    if not argv:
        raise SystemExit(__doc__)
    crate = pathlib.Path(argv[0]).resolve()
    argv = argv[1:]
    fns, done = functions(crate), rebuilt(crate)
    if argv[:1] == ["--unrebuilt"]:
        for off, size in sorted(executed(crate, argv[1], fns), key=lambda f: (f[1], f[0])):
            if off not in done:
                print("%#07x %#x" % (off, size))
        return 0
    names = argv or sorted(p.stem for p in (crate / "executed.d").glob("*.txt"))
    print("%d functions, %d bytes; %d rebuilt, %d bytes" % (len(fns), sum(s for _, s in fns), len(done),
                                                           sum(s for o, s in fns if o in done)))
    for n in names:
        ex = executed(crate, n, fns)
        r = [f for f in ex if f[0] in done]
        print("slice %s: %d functions executed (%d bytes), %d rebuilt (%d bytes)" %
              (n, len(ex), sum(s for _, s in ex), len(r), sum(s for _, s in r)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
