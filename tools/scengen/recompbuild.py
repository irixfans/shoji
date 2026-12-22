#!/usr/bin/env python3
"""Build a recomp output directory for both byte orders (tools/recomp's own `build`), in a process of its own.

tools/recomp and tools/scengen each have a module called `mips`, so scengen never imports recomp's code: it runs this.

usage: recompbuild.py RECOMP_OUTDIR WORKDIR NAME     prints {"be": ELF, "le": ELF}. Run it through tools/bootslot/bootslot.
"""
import json
import os
import sys

RECOMP = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "recomp")


def main(outdir, work, name):
    sys.path.insert(0, RECOMP)
    import build
    with open(os.path.join(outdir, "manifest.json")) as f:
        abi = json.load(f)["image"]["abi"]
    os.makedirs(work, exist_ok=True)
    build.crate(os.path.abspath(outdir), os.path.abspath(work), name)
    print(json.dumps({o: build.build(os.path.abspath(work), name, o, abi) for o in ("be", "le")}))


if __name__ == "__main__":
    main(*sys.argv[1:4])
