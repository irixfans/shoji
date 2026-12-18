#!/usr/bin/env python3
"""Census of what a little-endian CPU would do differently in each function of the Indy PROM image.

usage: lecensus.py IMAGE FUNCTIONS.txt [--executed S1.txt S2.txt] > le-census.txt
       lecensus.py --check LE-CENSUS.txt IMAGE FUNCTIONS.txt [--executed ...]

A function that touches memory only through word loads and stores cannot observe the byte order: the word it reads
and writes is the same value on either CPU, so its own instructions run unchanged. A byte, halfword, doubleword or
unaligned (`lwl`, `lwr`, `swl`, `swr`, `ldl`, `ldr`, `sdl`, `sdr`) access sees the other lane or the other word half,
and needs the data or the code looked at. The census counts those accesses per function, follows `jal` and tail `j`
calls, and marks a function `closed` when it and everything it calls are word-only. A `jalr` is an unknown callee, so
the function stays `open`. Data words that sit inside code (jump tables) decode as `lwu` or `cache` and are not
counted; a table word that happens to look like a sub-word access would be, so the counts are an upper bound.

Output lines: `0xOFFSET 0xSIZE fn_OFFSET byte half unal dword jalr jr slice class`, class `closed`, `word` (word-only
itself, a callee is not) or `order`. `slice` is the first of the capture slices that runs a block of the function.
"""
import argparse
import os
import struct
import sys

SUB = {
    "byte": {0x20, 0x24, 0x28},                     # lb lbu sb
    "half": {0x21, 0x25, 0x29},                     # lh lhu sh
    "unal": {0x22, 0x26, 0x2A, 0x2E, 0x1A, 0x1B, 0x2C, 0x2D},   # lwl lwr swl swr ldl ldr sdl sdr
    "dword": {0x37, 0x3F, 0x34, 0x3C, 0x35, 0x3D, 0x36, 0x3E},  # ld sd lld scd ldc1 sdc1 ldc2 sdc2
}
COLUMNS = ("byte", "half", "unal", "dword")
BASE = 0xBFC00000


def entries(path):
    with open(path) as f:
        rows = [line.split() for line in f if line.strip() and not line.startswith("#")]
    return [(int(off, 16), int(size, 16), name) for off, size, name in rows]


def scan(words, off, size, starts):
    """Counts for the function at `off`: sub-word classes, `jalr`, `jr` through a register other than ra, and the callees."""
    n = dict.fromkeys(COLUMNS, 0)
    n["jalr"] = n["jr"] = 0
    calls = set()
    for i in range(off // 4, (off + size) // 4):
        w = words[i]
        op = w >> 26
        for col, ops in SUB.items():
            if op in ops:
                n[col] += 1
        if op in (2, 3):
            target = (BASE & 0xF0000000 | (w & 0x03FFFFFF) << 2) - BASE
            if op == 3 or not off <= target < off + size:
                calls.add(target)
        elif op == 0:
            funct = w & 0x3F
            if funct == 9:
                n["jalr"] += 1
            elif funct == 8 and (w >> 21) & 31 != 31:
                n["jr"] += 1
    return n, calls


def classify(rows):
    """rows: name -> (counts, calls). Returns name -> 'closed', 'word' or 'order' (greatest fixed point over the calls)."""
    word = {k for k, (n, _) in rows.items() if not any(n[c] for c in COLUMNS)}
    closed = {k for k in word if not rows[k][0]["jalr"]}
    while True:
        drop = {k for k in closed if any(c not in closed for c in rows[k][1])}
        if not drop:
            break
        closed -= drop
    return {k: "closed" if k in closed else "word" if k in word else "order" for k in rows}


def first_slice(listed, executed):
    """name -> 1, 2 or None: the first slice file that has a block start inside the function."""
    out = {}
    for slice_no, path in executed:
        with open(path) as f:
            starts = [int(line.split()[0], 16) for line in f if line.strip()]
        for off, size, name in listed:
            if name not in out and any(off <= s < off + size for s in starts):
                out[name] = slice_no
    return out


def census(image, functions, executed=()):
    listed = [e for e in entries(functions) if not e[2].startswith("data_")]
    words = struct.unpack(">%dI" % (len(image) // 4), image)
    by_start = {off: name for off, _, name in listed}
    scanned = {}
    for off, size, name in listed:
        n, calls = scan(words, off, size, by_start)
        scanned[name] = (n, {by_start[c] for c in calls if c in by_start})
    cls = classify(scanned)
    seen = first_slice(listed, executed)
    lines = []
    for off, size, name in listed:
        n = scanned[name][0]
        lines.append("0x%05x 0x%x %s %d %d %d %d %d %d %s %s" % (
            off, size, name, n["byte"], n["half"], n["unal"], n["dword"], n["jalr"], n["jr"], seen.get(name, "-"), cls[name]))
    return lines


def summary(lines):
    rows = [l.split() for l in lines]
    out = ["# little-endian census of IP24 5.3 Rev B10: %d functions" % len(rows)]
    for cls in ("closed", "word", "order"):
        out.append("#   %-6s %4d" % (cls, sum(1 for r in rows if r[-1] == cls)))
    out.append("# offset size name byte half unal dword jalr jr slice class")
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--check")
    ap.add_argument("image")
    ap.add_argument("functions")
    ap.add_argument("--executed", nargs="*", default=[])
    a = ap.parse_args()
    with open(a.image, "rb") as f:
        image = f.read()
    lines = census(image, a.functions, [(i + 1, p) for i, p in enumerate(a.executed)])
    text = "\n".join(summary(lines) + lines) + "\n"
    if a.check:
        with open(a.check) as f:
            if f.read() != text:
                sys.exit("%s is not what the image gives: regenerate it with lecensus.py" % a.check)
        return
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
