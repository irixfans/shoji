#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["rabbitizer", "unicorn", "pyelftools"]
# ///
"""Lift the ten O2 routines at tier 0, build them for both byte orders, run them against SGI's bytes.

usage: run_spike.py WORKDIR [--tier NAME] [--only SUBSTR] [--no-build]
WORKDIR is scratch (it holds the generated crates and the build); nothing it writes belongs in the repository.
"""
import argparse
import os
import re
import sys
import time

import build_lifted
import harness
import o2fw
import scenarios

CHIPS = os.environ.get("CHIPS_DIR", "")
ROUTINES = [("fromBcd", 0x20), ("log2", 0x28), ("to_upper", 0x34), ("xdigit", 0x58), ("strcasecmp", 0xAC), ("strncpy", 0x78),
            ("in_cksum", 0xCC), ("ec_mdio_rd", 0x9C), ("read_codec_reg", 0x84), ("printenv", 0x64)]


def routines():
    return [(scenarios.ADDR[n], size) for n, size in ROUTINES]


def run_all(seg, builds, only=""):
    rows = []
    for s in scenarios.all_scenarios():
        if only not in s.name:
            continue
        row = {"name": s.name, "fn": s.fn}
        stock = harness.Run(s, seg).go()
        a = stock.result()
        row["stock_insns"], row["frame"] = stock.insns, stock.frame_stores
        row["pcs"] = stock.pcs
        for order, lifted in builds.items():
            ours = harness.Run(s, seg, lifted).go()
            b = ours.result()
            row[order] = [k for k in a if a[k] != b[k]]
            row[order + "_detail"] = (a, b) if row[order] else None
            row[order + "_frame"] = ours.frame_stores
        rows.append(row)
    return rows


def setup_arity(seg):
    """Tell the harness which argument registers each stubbed callee reads, so a call event compares only those."""
    sizes = {x: z for x, z, *_ in o2fw.chips_functions(CHIPS)} if CHIPS else {}
    fetch0 = lambda addr: int.from_bytes(o2fw.read(seg, addr, 4), "big")
    import restructure
    for s in scenarios.all_scenarios():
        for t in s.stubs:
            if t in sizes:
                harness.ARITY[t] = restructure.raw_arity(fetch0, t, sizes[t])
    harness.ARITY[0x810442DC] = 2  # printf is variadic: its two call sites here have one conversion each (in_cksum, printenv)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("work")
    ap.add_argument("--tier", default="t0")
    ap.add_argument("--only", default="")
    ap.add_argument("--no-build", action="store_true")
    ap.add_argument("--dump", action="store_true", help="print the tier-1 Rust")
    a = ap.parse_args()
    seg = o2fw.load()
    setup_arity(seg)
    work = os.path.abspath(a.work)
    crate = os.path.join(work, a.tier)
    if not a.no_build:
        fetch = lambda addr: int.from_bytes(o2fw.read(seg, addr, 4), "big")
        hand, kept = {}, {}
        if a.tier.startswith(("t1", "h")):
            import restructure
            sizes = {x: z for x, z, *_ in o2fw.chips_functions(CHIPS)} if CHIPS else None
            for addr, size in routines():
                try:
                    hand[addr], kept[addr] = restructure.restructure(fetch, addr, size, sizes)
                except restructure.Unsup as e:
                    print("tier 1 declined %#x: %s" % (addr, e))
            if a.dump:
                for addr, text in hand.items():
                    print("// ---- %#x" % addr)
                    print(text)
        if a.tier.startswith("h"):
            for f in sorted(os.listdir(os.path.join(os.path.dirname(os.path.abspath(__file__)), "hand"))):
                text = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "hand", f)).read()
                hand[int(re.search(r"fn h_([0-9a-f]{8})", text).group(1), 16)] = text
        stats, per = build_lifted.generate(crate, routines(), fetch, hand=hand)
        print("lifted", dict(stats))
        for order in ("be", "le"):
            t = time.time()
            build_lifted.build(work, a.tier, order)
            print("built", order, "%.1fs" % (time.time() - t))
    builds = {o: harness.Lifted(os.path.join(crate, "target-%s" % o, {"be": "mips-r5000-none", "le": "mipsel-r5000-none"}[o], "release", "lifted"), o)
              for o in ("be", "le")}
    rows = run_all(seg, builds, a.only)
    bad = 0
    for r in rows:
        ok = not r["be"] and not r["le"]
        bad += not ok
        print("%-5s %-34s stock=%5d insns frame=%2d/%2d/%2d be=%s le=%s" % ("ok" if ok else "DIFF", r["name"], r["stock_insns"], r["frame"], r["be_frame"],
                                                                         r["le_frame"], r["be"] or "-", r["le"] or "-"))
    cover = {}
    for row in rows:
        cover.setdefault(row["fn"], set()).update(row["pcs"])
    for name, size in ROUTINES:
        fn = scenarios.ADDR[name]
        hit = len([p for p in cover.get(fn, ()) if fn <= p < fn + size])
        print("coverage %-15s %3d of %3d SGI instructions executed by some scenario" % (name, hit, size // 4))
    print("%d scenarios, %d differ" % (len(rows), bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
