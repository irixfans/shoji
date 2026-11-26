#!/usr/bin/env python3
"""List the function starts of a flat big-endian MIPS PROM segment, in the format overlay.py reads.

    funcmap.py SEGMENT.bin --code-end 0x8bbb0 [--slots 0x60] [--hand FILE] [--name SGI-IMAGE-NAME] > functions.txt

A start is the target of a `jal`, the target of a `j` in the entry-slot area at the segment's head (the
reset-vector table), the word after a `jr ra` and its delay slot when no branch of the function reaches
past it, and every start in the hand list. Code and data share the segment, so a data word that looks like
a call gives a false start: the hand list's `-0xOFFSET` lines remove one, and a run (tools/compare
`executed`) shows which starts matter. The last function ends at --code-end.

Output lines are `0xOFFSET 0xSIZE fn_OFFSET`, offsets in the segment (a flash offset: the PROM runs
from flash). Offsets of 0x100000 and over keep their extra digits.
"""
import argparse
import struct
import sys

OP_J, OP_JAL = 2, 3
BRANCH_OPS = {4, 5, 6, 7, 20, 21, 22, 23}       # beq bne blez bgtz and the likely forms
REGIMM = 1                                      # bltz bgez bltzal bgezal and the likely forms
JR_RA = 0x03E00008
ERET = 0x42000018


def words(data):
    n = len(data) // 4
    return struct.unpack(">%dI" % n, data[:n * 4])


def branch_target(pc, w):
    op = w >> 26
    if op in BRANCH_OPS or (op == REGIMM and (w >> 16) & 0x1F < 0x10):
        off = w & 0xFFFF
        off -= 0x10000 if off & 0x8000 else 0
        return pc + 4 + off * 4
    return None


def jump_offset(w, base):
    """The segment offset a `j` or `jal` word names when the segment runs at `base` (the target's top
    four bits are the delay slot's, which are the segment's)."""
    return (((w & 0x3FFFFFF) << 2) | (base & 0xF0000000)) - base


def scan(data, code_end, slots=0x100, hand=(), drop=(), base=0x1FC00000):
    """Sorted function start offsets below `code_end`, and the (site, target) pairs of direct calls."""
    w = words(data)
    n = min(len(w), code_end // 4)
    starts = {0} | set(hand)
    calls = []
    for i in range(n):
        pc = i * 4
        op = w[i] >> 26
        if op == OP_JAL:
            t = jump_offset(w[i], base)
            if 0 <= t < code_end:       # a data word that looks like a call may point anywhere
                calls.append((pc, t))
                starts.add(t)
        elif op == OP_J and pc < slots:
            t = jump_offset(w[i], base)
            if 0 <= t < code_end:
                starts.add(t)
    reach = 0
    for i in range(slots // 4, n):
        pc = i * 4
        t = branch_target(pc, w[i])
        if t is not None and t > pc and t > reach:
            reach = t
        # The word after the delay slot starts a function once nothing earlier branches past it. An
        # `eret` has no delay slot.
        if w[i] == JR_RA and pc + 8 > reach:
            starts.add(pc + 8)
            reach = 0
        elif w[i] == ERET and pc + 4 > reach:
            starts.add(pc + 4)
            reach = 0
    return sorted(s for s in starts - set(drop) if s < code_end and s % 4 == 0), calls


def read_hand(path):
    add, drop = [], []
    for line in open(path):
        line = line.split("#")[0].strip()
        if line:
            (drop if line.startswith("-") else add).append(int(line.lstrip("-"), 16))
    return add, drop


def format_list(starts, code_end, header):
    width = max(5, len("%x" % max(starts)))
    out = ["# " + header]
    for a, b in zip(starts, starts[1:] + [code_end]):
        out.append("0x%0*x 0x%x fn_%0*x" % (width, a, b - a, width, a))
    return "\n".join(out) + "\n"


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("segment")
    ap.add_argument("--code-end", type=lambda s: int(s, 0), required=True)
    ap.add_argument("--slots", type=lambda s: int(s, 0), default=0x100,
                    help="bytes at the head that hold the reset-vector table's `j` words")
    ap.add_argument("--hand", help="extra starts, one hex offset a line; a leading - removes a start")
    ap.add_argument("--name", default="the image", help="what the header says the starts were found in")
    a = ap.parse_args(argv)
    data = open(a.segment, "rb").read()
    add, drop = read_hand(a.hand) if a.hand else ([], [])
    starts, calls = scan(data, a.code_end, a.slots, add, drop)
    sys.stdout.write(format_list(
        starts, a.code_end,
        "offset size name: every function start found in %s, segment offsets (%d calls read)" % (a.name, len(calls))))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
