#!/usr/bin/env python3
"""Write the divergence list's `skipn` lines for the stock code a slice leaves out.

    skipwin.py MODULES.json STOCK_TRACE [--helper MODULE]... [--lead MODULE]...

A module the build does not rebuild (slice `later` in the module map; every other slice is rebuilt) still ran in the stock boot, and the
requests it made are not ours to match. They are not all issued from its own code: it calls shared helpers
(a delay, a doubleword store, memset). So the stock trace is cut into windows from the first request
made by omitted code to the last, and a window continues across the requests of the shared helpers
named with --helper (a module id), as long as no other code of the slice makes a request in between.
--lead names a helper whose requests belong to the omitted module on either side of its own (the
one-wire read that opens the ethernet installer). Each window is one `skipn LO HI` line.
"""
import argparse
import bisect
import json
import sys


UART_TX = 0x1F390007


# Rebuilt modules whose requests inside an omitted stretch belong to it: delays, cache operations,
# string, heap and print routines, the tree and file-table primitives. Each CPU family's cache routines
# count: stock's SCSI code flushes buffers through whichever family the machine runs.
HELPERS = ["hw-primitives", "cache-op-stubs", "cache-select", "cache-r10000", "cache-r5000", "cache-r4x00",
           "cache-r46xx", "cache-rm7000", "libc-string-mem", "malloc-heap", "libgcc-helpers", "env-core",
           "config-tree-core", "libc-stdio", "arcs-restart-block", "libc-strtol", "cpu-clock", "string-table",
           "print-lock", "crash-hooks", "arcs-io", "console-open"]
LEAD = ["ds2502-onewire"]


def num(s):
    return int(s, 16) if isinstance(s, str) else s


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("modules")
    ap.add_argument("trace")
    ap.add_argument("--helper", action="append", default=[],
                    help="a rebuilt module whose requests inside an omitted stretch belong to it")
    ap.add_argument("--lead", action="append", default=[],
                    help="a helper module whose requests just before an omitted stretch belong to it too")
    a = ap.parse_args()
    mp = json.load(open(a.modules))
    rng = sorted((num(f["entry"]), num(f["end"]), m["slice"], m["id"])
                 for m in mp["modules"] for f in m["functions"])
    starts = [r[0] for r in rng]
    helpers = set(a.helper or HELPERS) | set(a.lead or LEAD)
    lead = set(a.lead or LEAD)
    pending = None   # first record number of the lead-helper requests since the last other request

    def kind(pc):
        pc = pc & 0x1FFFFFFF | 0x80000000
        if not 0x81000000 <= pc < 0x81060000:
            return "K"
        i = bisect.bisect_right(starts, pc) - 1
        if i < 0 or pc >= rng[i][1]:
            return "K"
        lo, hi, sl, mod = rng[i]
        if mod in lead:
            return "L"
        if mod in helpers:
            return "H"
        return "S" if sl == "later" else "K"

    windows, cur, uart = [], None, []
    with open(a.trace, encoding="utf-8") as f:
        f.readline()
        for line in f:
            if '"pc"' not in line:
                continue
            rec = json.loads(line)
            if rec["k"] in ("tb", "xseg"):
                continue
            k = kind(num(rec["pc"]))
            if rec["k"] == "io" and rec["d"] == "w" and num(rec["pa"]) == UART_TX:
                uart.append(rec["n"])
            if k == "L":
                if cur is not None:
                    cur[1] = rec["n"]
                elif pending is None:
                    pending = rec["n"]
                continue
            if k == "S":
                if cur is None:
                    cur = [pending if pending is not None else rec["n"], rec["n"]]
                cur[1] = rec["n"]
                pending = None
            elif k == "K":
                pending = None
                if cur is not None:
                    windows.append(cur)
                    cur = None
    if cur:
        windows.append(cur)
    inside = [n for n in uart if any(lo <= n <= hi for lo, hi in windows)]
    if inside:
        print("# WARNING: %d console bytes fall inside a window (first at record %d)" % (len(inside), inside[0]),
              file=sys.stderr)
    total = sum(b - a + 1 for a, b in windows)
    print("# %d windows, %d stock records" % (len(windows), total), file=sys.stderr)
    for lo, hi in windows:
        print("skipn %d %d" % (lo, hi))


main()
