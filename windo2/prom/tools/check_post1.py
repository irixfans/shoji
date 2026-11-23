#!/usr/bin/env python3
"""Build checks for the post1 image.

    check_post1.py ELF BIN SRC_DIR OBJDUMP NM

  size        the segment is exactly 0x4d44 bytes
  contract    the addresses SGI's first-stage loader and the copy stub depend on
              hold what they must: the segment header and its branch to the
              entry at 0xbfc04448, the diagnostic linked to run at 0xa0004000
              and stored at 0xbfc06fd0 inside the range the stub copies, and
              the balance word where the header's length puts it
  isa         no instruction in the code sections outside MIPS IV
  raw address no hexadecimal literal of 8 digits or more outside regs.rs and
              the assembly
  denylist    no decompiler-generated identifier in any source

Exit status 1 when a check fails.
"""
import pathlib
import re
import struct
import sys

from check_build import DENY, HEX, run

LENGTH = 0x4D44
BASE = 0xBFC04400
ENTRY = 0xBFC04448
DIAG_RAM, DIAG_FLASH, DIAG_FLASH_END = 0xA0004000, 0xBFC06FD0, 0xBFC09120
CODE_SECTIONS = [".text.header", ".text.main", ".text", ".diag"]
# The segment header's name, length and version words sit among the code.
DATA = set(range(BASE + 8, BASE + 0x40, 4))
EXEMPT = ("regs.rs", "cache.rs", "boot.rs")   # boot.rs: the header and stub assembly


def main():
    elf, binf, src, objdump, nm = sys.argv[1:6]
    failures = []

    def check(name, ok, detail=""):
        print("%-12s %s %s" % (name, "ok" if ok else "FAILED", detail))
        if not ok:
            failures.append(name)

    image = pathlib.Path(binf).read_bytes()
    check("size", len(image) == LENGTH, "%#x bytes" % len(image))
    word = lambda addr: struct.unpack(">I", image[addr - BASE:addr - BASE + 4])[0]

    syms = {}
    for line in run(nm, elf).splitlines():
        parts = line.split()
        if len(parts) == 3:
            syms[parts[2]] = int(parts[0], 16) & 0xFFFFFFFF   # binutils 2.40 sign-extends
    sections = {}
    for line in run(objdump, "-h", elf).splitlines():
        f = line.split()
        if len(f) >= 6 and f[0].isdigit():
            sections[f[1]] = (int(f[2], 16), int(f[3], 16), int(f[4], 16))   # size, vma, lma
    diag = sections.get(".diag", (0, 0, 0))
    ok = syms.get("post1_start") == BASE and syms.get("post1_main") == ENTRY
    ok &= word(BASE) == 0x10000011 and word(BASE + 8) == 0x53484452 and word(BASE + 0xC) == LENGTH
    ok &= image[0x10:0x19] == b"\x05\x03\x01\x00post1" and image[0x34:0x37] == b"1.0"
    ok &= syms.get("diag_entry") == DIAG_RAM
    ok &= diag[1] == DIAG_RAM and diag[2] == DIAG_FLASH and DIAG_FLASH + diag[0] <= DIAG_FLASH_END
    ok &= sections.get(".tail", (0, 0, 0))[2] == BASE + LENGTH - 4
    check("contract", ok)

    bad = []
    for sec in CODE_SECTIONS:
        for line in run(objdump, "-d", "-j", sec, "-m", "mips:5000", elf).splitlines():
            m = re.match(r"\s*([0-9a-f]+):\t\w+ \t(.*)", line)
            if not m or int(m.group(1), 16) in DATA:
                continue
            if re.search(r"\.word|unknown|\(bad\)", m.group(2)):
                bad.append(line.strip())
    check("isa", not bad, "%d suspect lines" % len(bad) + ("\n  " + "\n  ".join(bad[:8]) if bad else ""))

    raw, deny = [], []
    for path in sorted(pathlib.Path(src).rglob("*.rs")):
        text = path.read_text()
        exempt = path.name in EXEMPT or "tests" in path.parts
        for n, line in enumerate(text.splitlines(), 1):
            code = line.split("//")[0]
            if not exempt and HEX.search(code):
                raw.append("%s:%d: %s" % (path, n, line.strip()))
            if DENY.search(line):
                deny.append("%s:%d: %s" % (path, n, line.strip()))
    check("raw address", not raw, "\n  ".join([""] + raw[:8]))
    check("denylist", not deny, "\n  ".join([""] + deny[:8]))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
