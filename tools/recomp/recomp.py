#!/usr/bin/env python3
"""Lift a SGI PROM image's routines to Rust and write the modules, the manifest and the names sidecar. See README.md.

usage: recomp IMAGE OUTDIR [--chips DIR] [--bench DIR] [--tier0] [--only ADDR,...] [--no-dispatch] [--compile WORKDIR] [--timeout S]
IMAGE is o2, indy, ip27 or ip35. Inputs: SHOJI_BENCH (the SGI images) and CHIPS_DIR (a checkout of chips)."""
import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build
import emit
import images
import sgifree


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("image", choices=images.NAMES)
    ap.add_argument("out")
    ap.add_argument("--chips", default=os.environ.get("CHIPS_DIR", ""))
    ap.add_argument("--bench", default=None)
    ap.add_argument("--tier0", action="store_true", help="also emit instruction-level Rust for the routines the structurer declines (o32 images)")
    ap.add_argument("--only", default="", help="comma-separated routine addresses")
    ap.add_argument("--no-dispatch", action="store_true", help="send every call to the guest's bytes, for a harness that stubs the callees")
    ap.add_argument("--compile", metavar="WORKDIR", help="build the output for both byte orders in the toolchain container")
    ap.add_argument("--timeout", type=int, default=30, help="CPU seconds per routine")
    a = ap.parse_args(argv)
    if not a.chips:
        sys.exit("recomp: set CHIPS_DIR or pass --chips (a checkout of the chips repository)")
    img = images.load(a.image, a.bench)
    only = {int(x, 0) for x in a.only.split(",") if x} or None
    res = emit.lift_image(img, a.chips, only, a.tier0, a.timeout)
    emit.write(res, a.out, dispatch=not a.no_dispatch)
    cov = emit.coverage(res)
    print(json.dumps(cov, indent=1))
    bad = sgifree.check_tree(img, a.out)
    for where, n, what in bad:
        print("SGI code in the output: %s:%d: %s" % (where, n, what))
    if bad:
        return 1
    if a.compile:
        work = os.path.abspath(a.compile)
        os.makedirs(work, exist_ok=True)
        name = "recomp-" + a.image
        build.crate(os.path.abspath(a.out), work, name)
        for order in ("be", "le"):
            try:
                elf = build.build(work, name, order, img.abi)
                print("%s: built %s" % (order, elf))
            except SystemExit as e:
                print("%s: FAILED\n%s" % (order, e))
                return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
