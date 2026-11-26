#!/usr/bin/env python3
"""List the function starts of a flat big-endian MIPS PROM segment, in the format overlay.py reads.

    funcmap.py SEGMENT.bin --code-end 0x8bbb0 [--slots 0x60] [--hand FILE] [--text] [--name SGI-IMAGE-NAME] > functions.txt
    funcmap.py SEGMENT.bin --code 0:0x18758 --code 0x30000:0x92200 --slots 0:0x3c0 --slots 0x30100:0x304e8 ... > functions.txt

A start is the target of a `jal`, the target of a `j` in the entry-slot area at the segment's head (the
reset-vector table), the word after a `jr ra` and its delay slot when no branch of the function reaches
past it, and every start in the hand list. Code and data share the segment, so a data word that looks like
a call gives a false start: the hand list's `-0xOFFSET` lines remove one, and a run (tools/compare
`executed`) shows which starts matter. The last function ends at --code-end.

An image with data between its code (the Octane's has a boot stage, a gap and the main PROM) names each code
range with --code LO:HI instead of --code-end: nothing outside a range is a start or a call target, and a
function ends at its range's end. Each --slots LO:HI names one more table of vector slots.

With --text, runs of printable text that the compiler left between functions (the Indy PROM's string
pool) are entries of their own, `data_OFFSET`, so rebuilding the function before one never clears it, and
a call-looking word inside the text starts nothing.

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


def scan(data, code_end, slots=0x100, hand=(), drop=(), base=0x1FC00000, skip=(), ranges=None):
    """Sorted function start offsets below `code_end`, and the (site, target) pairs of direct calls. Words in the
    `skip` ranges (inline text) are not read as instructions. `ranges`, (lo, hi) pairs, restricts the code to
    those spans (default: 0 to `code_end`). `slots` is the byte count of vector table at the head, or a list of
    (lo, hi) spans of such tables."""
    w = words(data)
    n = min(len(w), code_end // 4)
    ranges = ranges or [(0, code_end)]
    tables = [(0, slots)] if isinstance(slots, int) else list(slots)

    def in_code(off):
        return any(lo <= off < hi for lo, hi in ranges)

    def in_table(off):
        return any(lo <= off < hi for lo, hi in tables)

    starts = {lo for lo, _ in ranges} | set(hand)
    calls = []
    text = [False] * n
    for lo, hi in skip:
        for i in range(lo // 4, min(hi // 4, n)):
            text[i] = True
    for i in range(n):
        pc = i * 4
        if text[i] or not in_code(pc):
            continue
        op = w[i] >> 26
        if op == OP_JAL:
            t = jump_offset(w[i], base)
            if in_code(t):       # a data word that looks like a call may point anywhere
                calls.append((pc, t))
                starts.add(t)
        elif op == OP_J and in_table(pc):
            t = jump_offset(w[i], base)
            if in_code(t):
                starts.add(t)
    reach = 0
    for i in range(n):
        pc = i * 4
        if text[i] or not in_code(pc) or in_table(pc):
            reach = 0
            continue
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
    return sorted(s for s in starts - set(drop) if in_code(s) and s % 4 == 0), calls


def is_text_word(w):
    """Four bytes that are all printable, white space or NUL."""
    return all(b in (0, 9, 10, 13) or 0x20 <= b < 0x7F for b in w.to_bytes(4, "big"))


def text_blocks(data, code_end, lo=0, min_words=3):
    """(start, end) of each run of word-aligned text in [lo, code_end): at least `min_words` words of text
    with nothing but printable bytes and at least eight of them, then the all-zero padding that follows
    up to the next word that is not zero."""
    w = words(data)
    out, i, n = [], lo // 4, min(len(w), code_end // 4)
    while i < n:
        j = i
        while j < n and is_text_word(w[j]):
            j += 1
        body = [x for x in w[i:j]]
        printable = sum(1 for x in body for b in x.to_bytes(4, "big") if 0x20 <= b < 0x7F)
        if j - i >= min_words and printable >= 8 and any(x for x in body):
            first = min(k for k in range(i, j) if w[k])
            last = max(k for k in range(i, j) if w[k])
            e = last + 1
            while e < n and w[e] == 0:
                e += 1
            out.append((first * 4, e * 4))
            i = e
        else:
            i = max(j, i + 1)
    return out


def plan(data, code_end, slots=0x100, hand=(), drop=(), text=False, base=0x1FC00000, ranges=None):
    """The sorted entry starts, the set of them that are text, and the direct calls. With `text`, a start
    inside a text run is dropped (a word of text that looks like a call) and the run's ends are starts."""
    blocks = text_blocks(data, code_end, slots if isinstance(slots, int) else 0) if text else []
    starts, calls = scan(data, code_end, slots, hand, drop, base, blocks, ranges)
    starts = sorted({s for s in starts if not any(lo < s < hi for lo, hi in blocks)}
                    | {x for b in blocks for x in b if x < code_end})
    return starts, {lo for lo, _ in blocks}, calls


def read_hand(path):
    add, drop = [], []
    for line in open(path):
        line = line.split("#")[0].strip()
        if line:
            (drop if line.startswith("-") else add).append(int(line.lstrip("-"), 16))
    return add, drop


def format_list(starts, code_end, header, data=(), ranges=None):
    """One line a function. A function ends at the next start or its range's end, whichever is first."""
    width = max(5, len("%x" % max(starts)))
    ends = sorted(hi for _, hi in (ranges or []))
    out = ["# " + header]
    for a, b in zip(starts, starts[1:] + [code_end]):
        b = min([b] + [e for e in ends if e > a])
        out.append("0x%0*x 0x%x %s_%0*x" % (width, a, b - a, "data" if a in data else "fn", width, a))
    return "\n".join(out) + "\n"


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("segment")
    ap.add_argument("--code-end", type=lambda s: int(s, 0))
    ap.add_argument("--code", action="append", default=[], metavar="LO:HI",
                    help="a code range; repeat for an image with data between its code (instead of --code-end)")
    ap.add_argument("--slots", action="append", metavar="N|LO:HI",
                    help="the reset-vector table's `j` words: N bytes at the head (default 0x100), or a span LO:HI; repeatable")
    ap.add_argument("--hand", help="extra starts, one hex offset a line; a leading - removes a start")
    ap.add_argument("--text", action="store_true", help="make each run of inline text a `data_OFFSET` entry")
    ap.add_argument("--name", default="the image", help="what the header says the starts were found in")
    a = ap.parse_args(argv)
    data = open(a.segment, "rb").read()
    add, drop = read_hand(a.hand) if a.hand else ([], [])
    ranges = [tuple(int(x, 0) for x in r.split(":")) for r in a.code]
    if bool(ranges) == (a.code_end is not None):
        ap.error("give --code-end or one or more --code LO:HI")
    code_end = a.code_end if not ranges else max(hi for _, hi in ranges)
    slots = [tuple(int(x, 0) for x in t.split(":")) if ":" in t else (0, int(t, 0)) for t in a.slots or ["0x100"]]
    starts, data_starts, calls = plan(data, code_end, slots, add, drop, a.text, ranges=ranges or None)
    sys.stdout.write(format_list(
        starts, code_end,
        "offset size name: every function start found in %s, segment offsets (%d calls read)" % (a.name, len(calls)),
        data_starts, ranges))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
