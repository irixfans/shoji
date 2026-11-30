#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["lz4==4.3.3", "brotli==1.1.0"]
# ///
"""Split a big-endian MIPS PROM into the code that must stay raw in flash and the rest, from an iris bus trace.

    preram.py IMAGE FUNCTIONS TRACE.jsonl [--code-end 0x4a8a0] [--skip FN ...] [--vector FN ...]

TRACE is an `iris-bus-trace/1` capture with RAM stores and block starts. The boundary is the first RAM store, after
the first cache operation, that the PROM reads back later. A function is pre-RAM when a block of it starts before
that. --skip names callees that enter the monitor proper. LZMA sizes are lc 1, lp 2, pb 2. Writes only stdout.
"""
import argparse
import bisect
import json
import os
import struct
import sys

import importlib.util  # noqa: E402

_spec = importlib.util.spec_from_file_location("packcodecs", os.path.join(os.path.dirname(os.path.abspath(__file__)), "codecs.py"))
pcodecs = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(pcodecs)

FLASH_BASE = 0x1FC00000
FLASH_END = 0x1FC80000
RAM_RANGES = ((0, 0x01000000), (0x08000000, 0x18000000), (0x20000000, 0x100000000))


def in_ram(pa):
    return any(lo <= pa < hi for lo, hi in RAM_RANGES)


def read_functions(path):
    fns = []
    for line in open(path):
        if line.startswith("#") or not line.strip():
            continue
        a, s, n = line.split()[:3]
        fns.append((int(a, 16), int(s, 16), n))
    return sorted(fns)


def read_trace(path):
    recs = [json.loads(line) for line in open(path)]
    return [r for r in recs if "n" in r and "k" in r]


class Image:
    def __init__(self, data, fns):
        self.data, self.fns = data, fns
        self.starts = [f[0] for f in fns]
        self.byname = {f[2]: f for f in fns}

    def fn_at(self, off):
        i = bisect.bisect_right(self.starts, off) - 1
        if i >= 0 and off < self.fns[i][0] + self.fns[i][1]:
            return self.fns[i]
        return None

    def word(self, off):
        return struct.unpack(">I", self.data[off:off + 4])[0]

    def callees(self, fn):
        """Functions that `fn` reaches by jal or j, as names."""
        out = set()
        for off in range(fn[0], fn[0] + fn[1], 4):
            w = self.word(off)
            if w >> 26 in (2, 3):
                t = (w & 0x3FFFFFF) << 2
                if (t >> 20) & 0xFF == 0xFC:
                    g = self.fn_at(t & 0xFFFFF)
                    if g and g[2] != fn[2]:
                        out.add(g[2])
        return out

    def closure(self, seeds, stop):
        seen, work = set(), list(seeds)
        while work:
            n = work.pop()
            if n in seen or n in stop:
                continue
            seen.add(n)
            work.extend(self.callees(self.byname[n]))
        return seen


def sext16(x):
    return x - 0x10000 if x & 0x8000 else x


def abs_refs(img, code_end, pre_names, ran_names):
    """Sites that build a flash address (lui 0x9fc0-7 or 0xbfc0-7, then an add, or or load or store within
    eight words), by function group and use. A heuristic: it does not follow a register past a branch."""
    counts = {}
    for f in img.fns:
        if f[2].startswith("data_"):
            continue
        grp = "pre-RAM" if f[2] in pre_names else "run after" if f[2] in ran_names else "not run"
        for off in range(f[0], f[0] + f[1], 4):
            w = img.word(off)
            imm = w & 0xFFFF
            if w >> 26 != 15 or imm >> 3 not in (0x9FC0 >> 3, 0xBFC0 >> 3):
                continue
            rt = (w >> 16) & 31
            for k in range(1, 9):
                if off + 4 * k >= f[0] + f[1]:
                    break
                x = img.word(off + 4 * k)
                op = x >> 26
                if (x >> 21) & 31 != rt or op not in (9, 13, 25, 32, 33, 35, 36, 37, 40, 41, 43, 55, 63):
                    continue
                tgt = (((imm & 15) << 16) + (x & 0xFFFF if op == 13 else sext16(x & 0xFFFF))) & 0x7FFFF
                key = (grp, "code" if tgt < code_end else "data", "address" if op in (9, 13, 25) else "load or store")
                counts[key] = counts.get(key, 0) + 1
                break
    return counts


def data_pointers(img, code_end):
    """Words past the code that hold a flash code address: (at a function start, inside a function)."""
    starts = set(img.starts)
    at = inside = 0
    for off in range(code_end, len(img.data) - 3, 4):
        w = img.word(off)
        if (w >> 20) in (0x9FC, 0xBFC) and (w & 3) == 0 and (w & 0xFFFFF) < code_end:
            if (w & 0xFFFFF) in starts:
                at += 1
            else:
                inside += 1
    return at, inside


def boundary(recs):
    """The record number of the first RAM store, after the first cache operation, that is read back later."""
    first_cache = next((r["n"] for r in recs if r["k"] == "cache"), 0)
    stored, found = {}, []
    for r in recs:
        if r["k"] != "io" or r["n"] <= first_cache:
            continue
        pa = int(r["pa"], 16)
        if not in_ram(pa):
            continue
        if r["d"] == "w":
            stored.setdefault(pa, r["n"])
        elif pa in stored:
            found.append(stored[pa])
    return (min(found) if found else None), first_cache


def first_entries(img, recs):
    first = {}
    for r in recs:
        if r["k"] == "tb":
            pa = int(r["pa"], 16)
            if FLASH_BASE <= pa < FLASH_END:
                f = img.fn_at(pa - FLASH_BASE)
                if f:
                    first.setdefault(f[2], r["n"])
    return first


def flash_words_read(recs, limit):
    words = set()
    for r in recs:
        if r["k"] == "io" and r["d"] == "r" and r["n"] < limit:
            pa = int(r["pa"], 16)
            if FLASH_BASE <= pa < FLASH_END:
                words.add((pa - FLASH_BASE) & ~3)
    return words


def lzma122(data):
    return pcodecs.xz(bytes(data), 1, 2, 2)


def split(data, fns_raw, words_raw):
    """(raw bytes, the image with the raw set cut out) for a set of functions and flash words."""
    spans = sorted([(f[0], f[0] + f[1]) for f in fns_raw] + [(w, w + 4) for w in words_raw])
    raw, rest, last = bytearray(), bytearray(), 0
    for lo, hi in spans:
        if hi <= last:
            continue
        lo = max(lo, last)
        rest += data[last:lo]
        raw += data[lo:hi]
        last = hi
    rest += data[last:]
    return bytes(raw), bytes(rest)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("functions")
    ap.add_argument("trace")
    ap.add_argument("--code-end", type=lambda x: int(x, 0), default=0x4A8A0)
    ap.add_argument("--skip", nargs="*", default=[], help="callees that enter the monitor proper; left out of the error-path set")
    ap.add_argument("--vector", nargs="*", default=[], help="vector-table targets, reported as a third set")
    a = ap.parse_args()
    data = open(a.image, "rb").read()
    fns = read_functions(a.functions)
    img = Image(data, fns)
    recs = read_trace(a.trace)
    b, first_cache = boundary(recs)
    if b is None:
        sys.exit("no RAM store is read back after the first cache operation")
    brec = next(r for r in recs if r["n"] == b)
    first = first_entries(img, recs)
    real = [f for f in fns if not f[2].startswith("data_")]
    pre = [f for f in real if f[2] in first and first[f[2]] < b]
    post = [f for f in real if f[2] in first and first[f[2]] >= b]
    pre_names = {f[2] for f in pre}
    print(f"boundary: record {b}, instruction {brec['ic']}, first cache op at record {first_cache}")
    print(f"executed functions {len(first)} ({sum(img.byname[n][1] for n in first)} bytes): "
          f"pre-RAM {len(pre)} ({sum(f[1] for f in pre)}), after {len(post)} ({sum(f[1] for f in post)})")
    print("pre-RAM (offset size first-record):")
    for f in pre:
        print(f"  {f[0]:#07x} {f[1]:#x} {first[f[2]]}")
    print("after the boundary (offset size):", " ".join(f"{f[0]:#x}:{f[1]:#x}" for f in post))
    words = flash_words_read(recs, b)
    outside = sorted(w for w in words if not any(f[0] <= w < f[0] + f[1] for f in pre))
    print("flash words read before the boundary outside the pre-RAM functions:", [hex(w) for w in outside])
    seeds = set()
    for f in pre:
        seeds |= img.callees(f)
    seeds -= pre_names | set(a.skip) | set(a.vector)
    err = img.closure(seeds, pre_names | set(a.skip) | set(a.vector))
    vec = img.closure(a.vector, pre_names | err | set(a.skip))
    sz = lambda s: sum(img.byname[n][1] for n in s)
    print(f"error-path callees never run: {len(err)} functions, {sz(err)} bytes:",
          " ".join(f"{img.byname[n][0]:#x}:{img.byname[n][1]:#x}" for n in sorted(err, key=lambda n: img.byname[n][0])))
    print(f"vector-table targets: {len(vec)} functions, {sz(vec)} bytes")
    whole = lzma122(data)
    print(f"whole image {len(data)} -> {whole}; code {lzma122(data[:a.code_end])}, data {lzma122(data[a.code_end:])}")
    for label, names in (("executed pre-RAM", pre_names), ("+ error-path callees", pre_names | err),
                         ("+ vector targets", pre_names | err | vec)):
        raw, rest = split(data, [img.byname[n] for n in names], outside)
        print(f"raw set '{label}': {len(names)} functions + {len(outside)} words = {len(raw)} bytes raw, "
              f"{lzma122(raw)} compressed alone; the rest {len(rest)} -> {lzma122(rest)}; "
              f"stream share of the raw set {whole - lzma122(rest)}")
    ran = set(first)
    print("flash-address constants built in code (heuristic):", dict(sorted(abs_refs(img, a.code_end, pre_names, ran).items())))
    print("words past the code that hold a flash code address (at a function start, inside one):", data_pointers(img, a.code_end))
    crossings = {"raw_to_ram": 0, "ram_to_raw": 0}
    for f in real:
        for g in img.callees(f):
            if f[2] in pre_names and g not in pre_names:
                crossings["raw_to_ram"] += 1
            elif f[2] not in pre_names and g in pre_names:
                crossings["ram_to_raw"] += 1
    print("distinct caller-callee pairs across the executed pre-RAM set:", crossings)


if __name__ == "__main__":
    main()
