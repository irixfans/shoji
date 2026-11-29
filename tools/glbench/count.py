#!/usr/bin/env python3
"""Counts the MIPS instructions gl-core's benchmark scenes take, by function, running guest/ (see mips-count.sh) in Unicorn.

usage: python3 -I count.py ELF [--scene NAME|fuzzN ...] [--top N] [--hot N] [--json FILE]

The count is exact and covers only the draw (between `mark_begin` and `mark_end`). "Cycles" is an estimate from fixed R4000-family
latencies with no overlap, cache or stalls: it ranks changes and is not a time.
"""
import argparse
import collections
import json
import re
import struct
import subprocess
import sys

from unicorn import UC_ARCH_MIPS, UC_HOOK_BLOCK, UC_HOOK_CODE, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS32, Uc
import unicorn.mips_const as mc

PHYS = 0x1FFFFFFF
RAM = 64 << 20
STACK = 0x83FFFFF0

CYCLES = {
    "mult": 10, "multu": 10, "div": 69, "divu": 69, "mul": 10,
    "add.s": 4, "sub.s": 4, "mul.s": 7, "div.s": 23, "sqrt.s": 54, "abs.s": 2, "neg.s": 2,
    "cvt.s.w": 5, "cvt.w.s": 5, "trunc.w.s": 5, "floor.w.s": 5, "round.w.s": 5, "ceil.w.s": 5,
    "c.lt.s": 3, "c.le.s": 3, "c.eq.s": 3, "c.ult.s": 3, "c.ule.s": 3, "c.un.s": 3, "c.ueq.s": 3,
    "mtc1": 2, "mfc1": 2, "cfc1": 2, "ctc1": 2,
}
FP_CLASSES = {"add.s": "fadd", "sub.s": "fadd", "mul.s": "fmul", "div.s": "fdiv", "sqrt.s": "fdiv", "cvt.s.w": "fcvt",
              "cvt.w.s": "fcvt", "trunc.w.s": "fcvt", "floor.w.s": "fcvt", "round.w.s": "fcvt", "ceil.w.s": "fcvt",
              "mult": "imul", "multu": "imul", "mul": "imul", "div": "idiv", "divu": "idiv"}


def cycles(mn):
    return CYCLES.get(mn, 4 if mn.startswith("c.") else 1)


def run(cmd):
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


class Image:
    def __init__(self, path):
        self.path = path
        self.data = open(path, "rb").read()
        d = self.data
        assert d[:4] == b"\x7fELF" and d[4] == 1 and d[5] == 1, "not a little-endian ELF32"
        self.entry = struct.unpack_from("<I", d, 24)[0]
        phoff, = struct.unpack_from("<I", d, 28)
        phentsize, phnum = struct.unpack_from("<HH", d, 42)
        self.loads = []
        for i in range(phnum):
            t, off, va, _, fsz, msz, *_ = struct.unpack_from("<8I", d, phoff + i * phentsize)
            if t == 1:
                self.loads.append((va, d[off:off + fsz], msz))
        self.syms = {}
        funcs = []
        for line in run(["llvm-nm", "-n", "-C", "--defined-only", path]).splitlines():
            m = re.match(r"([0-9a-f]+) (\w) (.*)", line)
            if m:
                a = int(m[1], 16)
                self.syms[m[3]] = a
                if m[2] in "tT":
                    funcs.append((a, m[3]))
        self.funcs = sorted(funcs)
        self.starts = [a for a, _ in self.funcs]
        self.mnemonic = {}
        for line in run(["llvm-objdump", "-d", "--no-show-raw-insn", path]).splitlines():
            m = re.match(r"\s*([0-9a-f]+):\s+(\S+)", line)
            if m:
                self.mnemonic[int(m[1], 16)] = m[2]

    def func_at(self, addr):
        import bisect
        i = bisect.bisect_right(self.starts, addr) - 1
        return self.funcs[i][1] if i >= 0 else "?"


def run_scene(img, sel):
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS32 | UC_MODE_LITTLE_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS32_74KF)
    mu.mem_map(0, RAM)
    for va, blob, msz in img.loads:
        mu.mem_write(va & PHYS, blob)
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, mu.reg_read(mc.UC_MIPS_REG_CP0_STATUS) | (1 << 29))
    mu.reg_write(mc.UC_MIPS_REG_SP, STACK)
    mailbox = img.syms["MAILBOX"] & PHYS
    mu.mem_write(mailbox, struct.pack("<I", sel))
    state = {"on": False}
    hits = collections.Counter()

    def block(_, addr, size, __):
        if state["on"]:
            hits[(addr, size)] += 1

    def flip(on):
        def cb(*_):
            state["on"] = on
        return cb

    mu.hook_add(UC_HOOK_BLOCK, block)
    b, e = img.syms["mark_begin"], img.syms["mark_end"]
    mu.hook_add(UC_HOOK_CODE, flip(True), begin=b, end=b)
    mu.hook_add(UC_HOOK_CODE, flip(False), begin=e, end=e)
    mu.emu_start(img.entry, img.syms["done"])
    lo, hi, frags, tris = struct.unpack("<4I", bytes(mu.mem_read(mailbox + 4, 16)))
    total, cyc, by_fn, by_class = 0, 0, collections.Counter(), collections.Counter()
    fn_cycles = collections.Counter()
    for (addr, size), n in hits.items():
        fn = img.func_at(addr)
        for a in range(addr, addr + size, 4):
            mn = img.mnemonic.get(a, "?")
            c = cycles(mn)
            total += n
            cyc += n * c
            by_fn[fn] += n
            fn_cycles[fn] += n * c
            by_class[FP_CLASSES.get(mn, "other")] += n
    hot = sorted(hits.items(), key=lambda kv: -kv[1] * kv[0][1])
    return {"hot": [(a, sz, n, img.func_at(a)) for (a, sz), n in hot[:64]], "hash": lo | hi << 32, "fragments": frags, "triangles": tris, "instructions": total, "cycles": cyc,
            "classes": {k: v for k, v in by_class.items() if k != "other"}, "functions": by_fn, "function_cycles": fn_cycles}


def scenes():
    # the order of SCENES in benches/raster/scenes.rs
    return ["fixed", "spheres", "ground", "blend", "tiny", "fill"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("elf")
    ap.add_argument("--scene", action="append")
    ap.add_argument("--top", type=int, default=12)
    ap.add_argument("--hot", type=int, default=0, help="also list the N busiest basic blocks with their instructions")
    ap.add_argument("--json")
    a = ap.parse_args()
    img = Image(a.elf)
    names = scenes()
    todo = a.scene or names
    out = {}
    for s in todo:
        sel = 100 + int(s[4:]) if s.startswith("fuzz") else names.index(s)
        r = run_scene(img, sel)
        out[s] = r
        print(f"{s}: hash {r['hash']:#018x} fragments {r['fragments']} triangles {r['triangles']} instructions {r['instructions']} "
              f"est. cycles {r['cycles']} per fragment {r['instructions'] / max(r['fragments'], 1):.1f} insns {r['cycles'] / max(r['fragments'], 1):.1f} cycles")
        print("  ops:", " ".join(f"{k} {v}" for k, v in sorted(r["classes"].items())))
        for fn, n in r["functions"].most_common(a.top):
            print(f"  {n:>12} {100 * n / r['instructions']:5.1f}%  {r['function_cycles'][fn] / r['cycles'] * 100:5.1f}% cyc  {fn[:100]}")
        for addr, size, n, fn in r["hot"][:a.hot]:
            print(f"  block {addr:#x} x{n} ({size // 4} insns, {100 * n * size / 4 / r['instructions']:.1f}%) in {fn[:60]}")
            print("    " + " | ".join(img.mnemonic.get(x, "?") for x in range(addr, addr + size, 4)))
        sys.stdout.flush()
    if a.json:
        json.dump({k: {kk: vv for kk, vv in v.items() if kk not in ("functions", "function_cycles", "hot")} for k, v in out.items()}, open(a.json, "w"), indent=1)


if __name__ == "__main__":
    main()
