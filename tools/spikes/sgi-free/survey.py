#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["rabbitizer"]
# ///
"""Tier-0 lift of every routine of the O2 4.18 PROM and the Indy 5.3 Rev B10 PROM: what a tool does alone, and what it leaves.

usage: survey.py [--chips DIR] [--indy-image FILE] [--write-o2 DIR]
Counts only (and, with --write-o2, the generated Rust of the O2 firmware's routines, for the compile measurement)."""
import argparse
import collections
import json
import os
import sys

import lift
import o2fw


def o2_images(proof):
    """[(segment, load address, bytes, [(addr, size)])] for sloader, post1 and the firmware of the 4.18 image."""
    j = json.load(open(os.path.join(proof, "ip32", "prom-unpack", "ip32prom.image.prom.json")))
    return j


def survey(fetch, funcs, label):
    tot, per = lift.new_stats(), {}
    clean = 0
    for a, size in funcs:
        st = lift.new_stats()
        lift.lift_function(fetch, a, size, set(), st)
        per[a] = st
        tot.update(st)
        clean += not st["unsupported"]
    return tot, per, clean


def summary(label, funcs, tot, per, clean):
    n = len(funcs)
    ins = tot["insns"]
    out = {"image": label, "routines": n, "instructions": ins, "bytes": 4 * ins, "clean_routines": clean,
           "routines_with_unsupported": n - clean, "unsupported_instructions": tot["unsupported"],
           "by_kind": {k[5:]: v for k, v in tot.items() if k.startswith("kind_")},
           "unsupported_by_kind": {k[12:]: v for k, v in tot.items() if k.startswith("unsupported_")},
           "calls": tot["calls"], "returns": tot["returns"], "jr_computed": tot["jr_computed"], "jalr": tot["jalr"], "tail_jumps": tot["tail_jumps"],
           "branches": tot["branches"], "likely": tot["likely"], "cp0_cache_sync_asm": tot["cp0_asm"],
           "size_buckets": {"lt_32B": sum(s <= 8 for _, s in funcs and [(0, 4 * per[a]["insns"]) for a, _ in funcs]) if False else None}}
    sizes = [4 * per[a]["insns"] for a, _ in funcs]
    out["size_buckets"] = {"<32B": sum(s < 32 for s in sizes), "32-99B": sum(32 <= s < 100 for s in sizes), "100-399B": sum(100 <= s < 400 for s in sizes),
                           "400-999B": sum(400 <= s < 1000 for s in sizes), ">=1000B": sum(s >= 1000 for s in sizes)}
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--chips", default=os.environ.get("CHIPS_DIR", ""))
    ap.add_argument("--indy-image", default="")
    ap.add_argument("--bench", default=os.environ.get("SHOJI_BENCH", ""))
    ap.add_argument("--json", default="")
    a = ap.parse_args()
    res = []
    seg = o2fw.load(os.path.join(a.bench, "ip32", "prom-unpack", "segments", "firmware.bin"))
    fns = [(x, s) for x, s, n, c, g in o2fw.chips_functions(a.chips) if x < 0x81048E70]
    fetch = lambda addr: int.from_bytes(o2fw.read(seg, addr, 4), "big")
    tot, per, clean = survey(fetch, fns, "o2")
    res.append(summary("O2 4.18 firmware (chips function map, code range)", fns, tot, per, clean))
    img = open(a.indy_image or os.path.join(a.bench, "ip24", "ip24prom-5.3revB10.bin"), "rb").read()
    fl = []
    for line in open(os.path.join(os.path.dirname(__file__), "..", "..", "..", "ip22", "prom", "functions.txt")):
        if line.startswith("#") or not line.strip():
            continue
        off, size, name = line.split()
        if name.startswith("fn_"):
            fl.append((0xBFC00000 + int(off, 16), int(size, 16)))
    fetch2 = lambda addr: int.from_bytes(img[addr - 0xBFC00000:addr - 0xBFC00000 + 4], "big")
    tot2, per2, clean2 = survey(fetch2, fl, "ip24")
    res.append(summary("Indy IP24 5.3 Rev B10 (shoji functions.txt, fn_ entries)", fl, tot2, per2, clean2))
    print(json.dumps(res, indent=1))
    if a.json:
        json.dump(res, open(a.json, "w"), indent=1)


if __name__ == "__main__":
    main()
