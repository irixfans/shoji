#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["unicorn", "pyelftools"]
# ///
"""Differential check of lifted routines: SGI's bytes against the lifted build, both byte orders, same synthetic inputs.

usage: check WORKDIR [--only SUBSTR] [--no-build]    lifts the ten O2 routines of scenarios_o2.py, builds them for both orders in
the toolchain container, and compares each scenario's effects (return value, callee-saved registers, device accesses, stores,
calls, output buffers). Needs SHOJI_BENCH and CHIPS_DIR. Exit status 1 when any scenario differs."""
import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build
import emit
import harness
import images
import restructure
import scenarios_o2 as scn

ROUTINES = [("fromBcd", 0x20), ("log2", 0x28), ("to_upper", 0x34), ("xdigit", 0x58), ("strcasecmp", 0xAC), ("strncpy", 0x78),
            ("in_cksum", 0xCC), ("ec_mdio_rd", 0x9C), ("read_codec_reg", 0x84), ("printenv", 0x64)]


def routines():
    return [(scn.ADDR[n], size) for n, size in ROUTINES]


def setup_arity(img, chips):
    """Tell the harness which argument registers each stubbed callee reads, so a call event compares only those."""
    sizes = {r.addr: r.size for r in img.routines(chips)}
    for s in scn.all_scenarios():
        for t in s.stubs:
            if t in sizes:
                harness.ARITY[t] = restructure.raw_arity(img.word, t, sizes[t])
    harness.ARITY[0x810442DC] = 2  # printf is variadic: its two call sites here have one conversion each (in_cksum, printenv)


def run_all(img, builds, only=""):
    rows = []
    for s in scn.all_scenarios():
        if only not in s.name:
            continue
        row = {"name": s.name, "fn": s.fn}
        stock = harness.Run(s, img).go()
        a = stock.result()
        row["stock_insns"], row["frame"], row["pcs"] = stock.insns, stock.frame_stores, stock.pcs
        for order, lifted in builds.items():
            ours = harness.Run(s, img, lifted).go()
            b = ours.result()
            row[order] = [k for k in a if a[k] != b[k]]
            row[order + "_detail"] = (a, b) if row[order] else None
            row[order + "_frame"] = ours.frame_stores
        rows.append(row)
    return rows


def lift_and_build(img, chips, work, name="ten", tree=None):
    """Lift the ten routines into work/name-out and build both orders; returns {order: harness.Lifted}."""
    res = emit.lift_image(img, chips, {a for a, _ in routines()}, tier0_fallback=True)
    out = os.path.join(work, name + "-out")
    emit.write(res, out)
    build.crate(out, work, name)
    return {o: harness.Lifted(build.build(work, name, o), o) for o in ("be", "le")}, res


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("work")
    ap.add_argument("--only", default="")
    ap.add_argument("--chips", default=os.environ.get("CHIPS_DIR", ""))
    a = ap.parse_args()
    img = images.load("o2")
    setup_arity(img, a.chips)
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    builds, res = lift_and_build(img, a.chips, work)
    declined = [r for r in res["routines"] if r["status"] != "lifted"]
    for r in declined:
        print("not structured, instruction-level instead: %#x (%s)" % (r["address"], r["reason"]))
    rows = run_all(img, builds, a.only)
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
        fn = scn.ADDR[name]
        hit = len([p for p in cover.get(fn, ()) if fn <= p < fn + size])
        print("coverage %-15s %3d of %3d SGI instructions executed by some scenario" % (name, hit, size // 4))
    print("%d scenarios, %d differ" % (len(rows), bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
