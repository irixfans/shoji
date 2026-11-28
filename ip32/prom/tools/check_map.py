#!/usr/bin/env python3
"""Check address-map.txt against the image and a stock trace.

    check_map.py [--window LO HI]... MAP.txt ELF NM [EXECUTED.txt]

  - every function symbol of ELF inside a window (the loader's 0xbfc00000 to
    0xbfc04000 unless --window is given) is an item in the map;
  - every item the map names exists in ELF;
  - with EXECUTED.txt (promtrace.py executed STOCK_TRACE, blocks of the stock
    code that ran), every executed block lies in a stock range that has an item.

An item `-` marks stock code nothing reaches; `=` marks stock code that ran and
does nothing a request shows (an empty print routine), so the Rust has no item; `^` marks
stock code of a stage not rebuilt yet (the divergence list drops its requests).
"""
import re
import subprocess
import sys

WINDOWS = [(0xBFC00000, 0xBFC04000)]


def norm(name):
    name = re.sub(r"::<.*>$", "", name)
    return re.sub(r"\b(sloader|post1|firmware)::", "", name)


def main():
    args = sys.argv[1:]
    windows = []
    while args and args[0] == "--window":
        windows.append((int(args[1], 0), int(args[2], 0)))
        args = args[3:]
    mp, elf, nm = args[:3]
    sys.argv = [sys.argv[0]] + args
    ranges, items, inlined, support = [], set(), set(), set()
    for line in open(mp):
        if line.startswith("support "):     # names separated by " | ": some contain spaces and `#`
            support.update(n.strip() for n in line[8:].split(" | ") if n.strip())
            continue
        line = line.split("#")[0].split()
        if len(line) >= 3:
            if line[0] == "support":
                support.update(line[1:])
                continue
            lo, hi, item = int(line[0], 16), int(line[1], 16), line[2]
            ranges.append((lo, hi, item))
            for one in item.split(","):
                if one.startswith("~"):
                    inlined.add(one[1:])
                elif one not in ("-", "=", "^"):
                    items.add(one)
    syms = set()
    for line in subprocess.run([nm, "-C", "-n", elf], capture_output=True, text=True, check=True).stdout.splitlines():
        a, t, name = (line.split(None, 2) + ["", ""])[:3]
        if name.startswith("$anon"):      # a compiler-named constant, not a function
            continue
        if t in "Tt" and any(lo <= int(a, 16) < hi for lo, hi in windows or WINDOWS):
            syms.add(norm(name))
    bad = 0
    for s in sorted(syms - items - support):
        print("not in the map:", s)
        bad += 1
    for s in sorted(items - syms):
        print("in the map but not in the image:", s)
        bad += 1
    print("items: %d in the image, %d in the map" % (len(syms), len(items)))
    if len(sys.argv) > 4:
        missing = []
        for line in open(sys.argv[4]):
            if not line.strip() or not line.startswith("0x"):
                continue
            va = int(line.split()[0], 16)
            if 0xA1000000 <= va < 0xA1060000:     # the cache routines run from the uncached alias
                va -= 0x20000000
            hit = [r for r in ranges if r[0] <= va < r[1]]
            if not hit or hit[0][2] == "-":
                missing.append(va)
        for va in missing:
            print("stock block %#x ran and has no item" % va)
        bad += len(missing)
        print("stock blocks run: %d, without an item: %d" % (sum(1 for l in open(sys.argv[4]) if l.startswith("0x")), len(missing)))
    sys.exit(1 if bad else 0)


main()
