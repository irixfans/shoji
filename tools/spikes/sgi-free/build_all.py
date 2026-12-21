#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["rabbitizer", "pyelftools"]
# ///
"""Tier-0 lift of the whole O2 4.18 firmware, built for both byte orders: does a tool-only lift of an entire PROM compile, and how big is it.

usage: build_all.py WORKDIR [--opt s|z|1|2]"""
import argparse
import os
import time

import build_lifted
import o2fw

a = argparse.ArgumentParser()
a.add_argument("work")
a.add_argument("--opt", default="s")
a.add_argument("--chips", default=os.environ.get("CHIPS_DIR", ""))
a = a.parse_args()
seg = o2fw.load()
fns = [(x, s) for x, s, n, c, g in o2fw.chips_functions(a.chips) if x < 0x81048E70]
fetch = lambda addr: int.from_bytes(o2fw.read(seg, addr, 4), "big")
crate = os.path.join(os.path.abspath(a.work), "all")
t = time.time()
stats, per = build_lifted.generate(crate, fns, fetch, opt=a.opt)
gen = os.path.join(crate, "src", "gen.rs")
print("lifted %d routines, %d instructions in %.1fs; gen.rs %d lines, %d bytes" % (stats["routines"], stats["insns"], time.time() - t,
                                                                               sum(1 for _ in open(gen)), os.path.getsize(gen)))
from elftools.elf.elffile import ELFFile
for order in ("be", "le"):
    t = time.time()
    try:
        elf = build_lifted.build(os.path.abspath(a.work), "all", order)
    except SystemExit as e:
        print(order, "FAILED", str(e)[:1500])
        continue
    e = ELFFile(open(elf, "rb"))
    sec = {s.name: s["sh_size"] for s in e.iter_sections() if s["sh_size"]}
    print(order, "built in %.0fs" % (time.time() - t), {k: v for k, v in sec.items() if k in (".text", ".rodata", ".data", ".bss")})
