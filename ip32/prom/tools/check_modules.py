#!/usr/bin/env python3
"""Check firmware-modules.json: the module map of the 4.18 firmware segment.

    check_modules.py MODULES.json [EXECUTED.txt]

  - no two functions overlap and every function lies in one of its module's ranges;
  - every module has a slice of 1, 2, 3, later or none, and depends only on modules that exist;
  - with EXECUTED.txt (promtrace.py executed STOCK_TRACE --window 0x81000000 0x81060000: the blocks
    the stock boot ran) every executed block lies in a function the map marks executed, and no
    function marked executed has none.
"""
import json
import sys


def num(s):
    return int(s, 16)


def main():
    mp = json.load(open(sys.argv[1]))
    mods = {m["id"]: m for m in mp["modules"]}
    bad = []
    funcs = []
    for m in mp["modules"]:
        if m["slice"] not in ("1", "2", "3", "later", "none"):
            bad.append("%s: slice %r" % (m["id"], m["slice"]))
        for d in m.get("depends", []):
            if d not in mods:
                bad.append("%s depends on unknown %s" % (m["id"], d))
        ranges = [(num(a), num(b)) for a, b in m["ranges"]]
        for f in m["functions"]:
            lo, hi = num(f["entry"]), num(f["end"])
            if not any(a <= lo and hi <= b for a, b in ranges):
                bad.append("%s: %s %#x-%#x outside the module's ranges" % (m["id"], f["name"], lo, hi))
            funcs.append((lo, hi, f["name"], bool(f.get("executed"))))
    funcs.sort()
    for (a, b, n, _), (c, d, n2, _) in zip(funcs, funcs[1:]):
        if c < b:
            bad.append("%s and %s overlap" % (n, n2))
    print("%d modules, %d functions" % (len(mods), len(funcs)))
    if len(sys.argv) > 2:
        starts = [f[0] for f in funcs]
        import bisect
        hit = set()
        for line in open(sys.argv[2]):
            if not line.startswith("0x"):
                continue
            va = num(line.split()[0]) & 0x1FFFFFFF | 0x80000000
            i = bisect.bisect_right(starts, va) - 1
            if i < 0 or va >= funcs[i][1]:
                bad.append("executed block %#x is in no function" % va)
            else:
                hit.add(i)
                if not funcs[i][3]:
                    bad.append("executed block %#x is in %s, not marked executed" % (va, funcs[i][2]))
        for i, f in enumerate(funcs):
            if f[3] and i not in hit:
                bad.append("%s is marked executed but no block ran in it" % f[2])
    for b in bad[:30]:
        print(b)
    print("%d problems" % len(bad))
    sys.exit(1 if bad else 0)


main()
