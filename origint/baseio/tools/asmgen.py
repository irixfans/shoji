#!/usr/bin/env python3
"""Print a function of the base I/O PROM image as a `naked_asm!` body that assembles to the same bytes.

    asmgen.py IMAGE.elf FUNCTIONS.txt OFFSET [--objdump CMD]

Run it where mips-linux-gnu-objdump is (the toolchain image). Instructions are written with numeric registers and
no aliases, so each encodes back to the same word; calls to other functions name the symbol `fn_<offset>` the build
defines, and branches within the function use local labels. Raw decompiler output is not committed: this is for
reading SGI's instruction sequence into a source file that is then annotated and checked by the harness.
"""
import re
import subprocess
import sys
from pathlib import Path

BASE = 0x11C00000


IMMEDIATE = {0x09: "addiu", 0x0C: "andi", 0x0D: "ori", 0x0E: "xori", 0x18: "daddi", 0x19: "daddiu"}


def immediate(w):
    """The instruction an `li` or `dli` alias stands for, written out from its word."""
    name = IMMEDIATE[w >> 26]
    imm = w & 0xFFFF
    if name in ("addiu", "daddi", "daddiu") and imm & 0x8000:
        imm -= 0x10000
    return name, "$%d,$%d,%d" % ((w >> 16) & 31, (w >> 21) & 31, imm)


def functions(path):
    out = {}
    for line in Path(path).read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            off, size, name = line.split()
            out[int(off, 16)] = (int(size, 16), name)
    return out


def main(argv):
    objdump = "mips-linux-gnu-objdump"
    if "--objdump" in argv:
        i = argv.index("--objdump")
        objdump = argv[i + 1]
        del argv[i:i + 2]
    image, flist, off = argv[1], functions(argv[2]), int(argv[3], 0)
    size, name = flist[off]
    text = subprocess.run(
        [objdump, "-D", "-b", "binary", "-m", "mips:isa64", "-EB", "-M", "no-aliases,reg-names=numeric", "--adjust-vma=0x%x" % BASE,
         "--start-address=0x%x" % (BASE + off), "--stop-address=0x%x" % (BASE + off + size), image],
        capture_output=True, text=True, check=True).stdout
    rows = []
    for line in text.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\s+([0-9a-f]{8})\s+(\S+)\s*(.*)", line)
        if m:
            op, args = m.group(3), m.group(4).strip()
            if op in ("li", "dli"):         # objdump's alias hides which instruction made the constant
                op, args = immediate(int(m.group(2), 16))
            rows.append((int(m.group(1), 16) - BASE, op, args))
    inside = {r[0] for r in rows}
    targets = set()
    for pc, op, args in rows:
        m = re.search(r"0x([0-9a-f]+)$", args)
        if m and op not in ("jal", "j") and (int(m.group(1), 16) - BASE) in inside:
            targets.add(int(m.group(1), 16) - BASE)
    print("        \".set push\",\n        \".set noreorder\",\n        \".set noat\",")
    for pc, op, args in rows:
        if pc in targets:
            print('        "L%05x_%x:",' % (off, pc))
        m = re.search(r"0x([0-9a-f]+)$", args)
        if m:
            t = int(m.group(1), 16) - BASE
            if op in ("jal", "j"):
                args = args[:m.start()] + (("fn_%05x" % t) if t in flist and t != off else "fn_%05x" % t)
            elif t in inside:
                args = args[:m.start()] + "L%05x_%x" % (off, t)
        print('        "%s %s",' % (op, args) if args else '        "%s",' % op)
    print('        ".set pop",')
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
