#!/usr/bin/env python3
"""Write every function of the user's IP35 base I/O monitor as a Rust `naked_asm!` item that assembles back to the same bytes.

usage: genpk.py MONITOR.elf FUNCTIONS.txt OUTDIR [--objdump CMD]   (needs mips-linux-gnu-objdump: run it in the toolchain image)

One module per 64 KiB of code (`pk_a.rs` for 0x00000-0x0ffff, and so on). Registers are written with the n64 names the
assembler reads, a branch inside the function becomes a numeric label, a jump or branch to another function's first
word is `fn_<offset>` and to a word inside one `fn_<start> + n`. A word the assembler cannot be trusted to encode back
(coprocessor 1 and 2 operations other than register moves, data that decodes to nothing, a jump outside the code) is `.word`.
"""
import argparse
import bisect
import re
import subprocess
import sys
from pathlib import Path

BASE = 0x13000000
CODE_END = 0xE6778
N64 = "zero at v0 v1 a0 a1 a2 a3 a4 a5 a6 a7 t0 t1 t2 t3 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra".split()
COP0 = {"index": 0, "random": 1, "entrylo0": 2, "entrylo1": 3, "context": 4, "pagemask": 5, "wired": 6, "badvaddr": 8,
        "count": 9, "entryhi": 10, "compare": 11, "sr": 12, "cause": 13, "epc": 14, "prid": 15, "config": 16, "lladdr": 17,
        "watchlo": 18, "watchhi": 19, "xcontext": 20, "ecc": 26, "cacheerr": 27, "taglo": 28, "taghi": 29, "errorepc": 30}
BRANCH = {"beq", "bne", "blez", "bgtz", "bltz", "bgez", "bltzal", "bgezal", "beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl",
          "bltzall", "bgezall"}
JUMP = {"j", "jal"}
# coprocessor 1 and 2 words the soft-float target rejects: everything but the register moves
COP1_CONTROL = {"fir": 0, "fcsr": 31}
FP_OPS = {0x11, 0x12, 0x13, 0x31, 0x32, 0x35, 0x36, 0x39, 0x3A, 0x3D, 0x3E}
FP_MOVES = ("mfc1", "dmfc1", "mtc1", "dmtc1", "cfc1", "ctc1")
COP0_FORMS = ("mfc0", "mtc0", "dmfc0", "dmtc0")
MODULES = "abcdefghijklmnopqrstuvwxyz"


def functions(path):
    out = []
    for line in Path(path).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off, size, _ = line.split()
            out.append((int(off, 16), int(size, 16)))
    return out


def disassemble(objdump, image, lo, hi):
    cmd = [objdump, "-b", "binary", "-m", "mips:10000", "-EB", "-D", "-z", "-M", "gpr-names=numeric,no-aliases",
           "--adjust-vma=%#x" % BASE, "--start-address=%#x" % (BASE + lo), "--stop-address=%#x" % (BASE + hi), str(image)]
    rows = []
    for line in subprocess.run(cmd, check=True, capture_output=True, text=True).stdout.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t([0-9a-f]{8}) \t?(.*)", line)
        if m:
            rows.append((int(m.group(1), 16) - BASE, int(m.group(2), 16), m.group(3).strip()))
    return rows


def gpr(m):
    return "$" + N64[int(m.group(1))]


def operands(mn, ops):
    """Operand text with numeric general registers written as n64 names; coprocessor 0 and control registers stay numbers."""
    ops = re.sub(r"\bc0_(\w+)", lambda m: "$%d" % COP0[m.group(1)] if m.group(1) in COP0 else m.group(0), ops)
    ops = re.sub(r"\bc1_(\w+)", lambda m: "$%d" % COP1_CONTROL[m.group(1)] if m.group(1) in COP1_CONTROL else m.group(0), ops)
    keep = 1 if mn in COP0_FORMS + ("cfc1", "ctc1") else None
    out = []
    for i, p in enumerate(x.strip() for x in ops.split(",")):
        out.append(p if keep is not None and i == keep else re.sub(r"\$(\d+)\b", gpr, p))
    return ", ".join(out)


def parse(rows):
    """(offset, word, kind, mnemonic, operand-text, target) per row; kind is word, op, br or jp, target an offset."""
    out = []
    for off, word, text in rows:
        parts = text.split(None, 1)
        mn, ops = parts[0], (parts[1] if len(parts) > 1 else "")
        if word >> 26 in FP_OPS and mn not in FP_MOVES or mn.startswith(("bc1", "bc2", "(bad", ".", "0x")):
            out.append((off, word, "word", None, None, None))
        elif mn in BRANCH or mn in JUMP:
            head, _, tgt = ops.rpartition(",")
            tgt = (int(tgt, 16) & 0xFFFFFFFF) - BASE
            if not 0 <= tgt < CODE_END:
                out.append((off, word, "word", None, None, None))
            else:
                out.append((off, word, "br" if mn in BRANCH else "jp", mn, operands(mn, head) if head else "", tgt))
        elif mn in ("li", "dli"):  # objdump's alias for one real instruction
            real = {0x0D: "ori", 0x09: "addiu", 0x19: "daddiu"}[word >> 26]
            out.append((off, word, "op", real, "%s, $zero, %s" % (operands(mn, ops.split(",")[0]), ops.split(",")[1].strip()), None))
        else:
            out.append((off, word, "op", mn, operands(mn, ops), None))
    return out


def render(parsed, starts, name, start, size):
    lo, hi = start, start + size
    by_start = sorted(starts)
    inside = sorted({t for _, _, k, _, _, t in parsed if k == "br" and lo <= t < hi})
    label, n = {}, 0
    for off in inside:
        n += 1
        while set(str(n)) <= {"0", "1"}:  # `10b` reads as a binary literal
            n += 1
        label[off] = n

    def outside(t):
        s = by_start[bisect.bisect_right(by_start, t) - 1]
        return "fn_%05x" % s if s == t else "fn_%05x + %d" % (s, t - s)

    lines = ['        ".set noreorder",', '        ".set noat",']
    for off, word, kind, mn, ops, tgt in parsed:
        if off in label:
            lines.append('        "%d:",' % label[off])
        if kind == "word":
            lines.append('        ".word 0x%08x",' % word)
        elif kind == "op":
            lines.append('        "%s",' % ("%s %s" % (mn, ops)).strip())
        else:
            dest = ("%d%s" % (label[tgt], "f" if tgt > off else "b")) if kind == "br" and lo <= tgt < hi else outside(tgt)
            lines.append('        "%s",' % ("%s %s" % (mn, ", ".join(x for x in (ops, dest) if x))))
    head = ["/// 0x%05x: SGI's instructions, %d bytes." % (start, size), "#[unsafe(naked)]", '#[unsafe(export_name = "rb_fn_%05x")]' % start,
            '#[unsafe(link_section = ".text.fn_%05x")]' % start, 'pub unsafe extern "C" fn %s() {' % name, "    naked_asm!("]
    return head + lines + ["    )", "}"]


HEAD = """//! SGI's IP35 base I/O monitor, functions %#x to %#x: SGI's instructions in assembly at SGI's addresses (so their bytes equal SGI's),
//! written by tools/genpk.py from the image.

#![allow(dead_code)]

use core::arch::naked_asm;
"""


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("functions")
    ap.add_argument("outdir")
    ap.add_argument("--objdump", default="mips-linux-gnu-objdump")
    a = ap.parse_args(argv[1:])
    flist = functions(a.functions)
    starts = [s for s, _ in flist]
    rows = disassemble(a.objdump, a.image, flist[0][0], CODE_END)
    offs = [r[0] for r in rows]
    groups = {}
    for off, size in flist:
        groups.setdefault(off >> 16, []).append((off, size))
    for g, items in sorted(groups.items()):
        parts = [HEAD % (items[0][0], items[-1][0])]
        for off, size in items:
            i, j = bisect.bisect_left(offs, off), bisect.bisect_left(offs, off + size)
            parts.append("\n" + "\n".join(render(parse(rows[i:j]), starts, "f_%05x" % off, off, size)) + "\n")
        path = Path(a.outdir) / ("pk_%s.rs" % MODULES[g])
        path.write_text("".join(parts))
        print("%s: %d functions, %d bytes" % (path, len(items), sum(s for _, s in items)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
