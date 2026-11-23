#!/usr/bin/env python3
"""Build checks for the first-stage loader image.

    check_build.py [--rev 4.8] ELF BIN SRC_DIR OBJDUMP NM

  size        the segment is exactly 0x4000 bytes
  contract    the addresses SGI's firmware depends on hold what they must:
              reset 0xbfc00000, the re-entry 0xbfc00100 and the five routines
              the firmware patches into ARCS slots (where they sit depends on
              the PROM release, 4.18 unless --rev 4.8), each calling the
              re-entry with its reason code
  isa         no instruction in the code sections outside MIPS IV (QEMU runs
              MIPS32 instructions on an R5000 and cannot catch one)
  raw address no hexadecimal literal of 8 digits or more outside regs.rs and
              the reset assembly
  denylist    no decompiler-generated identifier in any source

OBJDUMP and NM are binutils that read big-endian MIPS ELF (the toolchain
container of sgi-retools has them). Exit status 1 when a check fails.
"""
import pathlib
import re
import struct
import subprocess
import sys

CODE_SECTIONS = [".text.start", ".text.reset", ".text.slots", ".text"]
DENY = re.compile(
    r"\b(FUN_|DAT_|LAB_|uVar|iVar|param_|local_|extraout_|CONCAT|temp_|phi_|M2C_|var_|saved_reg_)"
    r"|\bfunc_[0-9a-f]{4,}|\.L[0-9a-f]{4,}")
HEX = re.compile(r"\b0x[0-9a-fA-F_]{8,}\b")
# Header and pattern words that sit among the code and are data, not code.
DATA = set(range(0xBFC00008, 0xBFC00040, 4)) | set(range(0xBFC00210, 0xBFC00220, 4))
SLOTS = {
    "4.18": {0xBFC015F0: 2, 0xBFC0161C: 3, 0xBFC01648: 4, 0xBFC01674: 5, 0xBFC016A0: 6},
    "4.8": {0xBFC01590: 2, 0xBFC015BC: 3, 0xBFC015E8: 4, 0xBFC01614: 5, 0xBFC01640: 6},
}


def run(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout


def main():
    args = sys.argv[1:]
    rev = "4.18"
    if args[0] == "--rev":
        rev = args[1]
        args = args[2:]
    elf, binf, src, objdump, nm = args[:5]
    failures = []

    def check(name, ok, detail=""):
        print("%-12s %s %s" % (name, "ok" if ok else "FAILED", detail))
        if not ok:
            failures.append(name)

    image = pathlib.Path(binf).read_bytes()
    check("size", len(image) == 0x4000, "%#x bytes" % len(image))

    syms = {}
    for line in run(nm, elf).splitlines():
        parts = line.split()
        if len(parts) == 3:
            syms[parts[2]] = int(parts[0], 16) & 0xFFFFFFFF   # binutils 2.40 sign-extends
    word = lambda addr: struct.unpack(">I", image[addr - 0xBFC00000:addr - 0xBFC00000 + 4])[0]
    ok = syms.get("_start") == 0xBFC00000 and syms.get("reenter") == 0xBFC00100
    for slot, reason in SLOTS[rev].items():
        # Each slot ends in `li a0, reason` at +0x10 and `jalr t9` at +0x14.
        ok &= word(slot + 0x10) == 0x24040000 | reason and word(slot + 0x14) == 0x0320F809
        ok &= word(slot + 8) == 0xAFBF0014 and word(slot + 4) == 0x3C19BFC0
    ok &= word(0xBFC00008) == 0x53484452 and word(0xBFC0000C) == 0x4000
    for vec, n in ((0xBFC00200, 0), (0xBFC00280, 1), (0xBFC00300, 2), (0xBFC00380, 3)):
        ok &= word(vec) >> 26 == 4 and word(vec + 0xC) == 0x24040000 | n   # beqz $s8; li $a0, n
    check("contract", ok)

    bad = []
    for sec in CODE_SECTIONS:
        out = run(objdump, "-d", "-j", sec, "-m", "mips:5000", elf)
        for line in out.splitlines():
            m = re.match(r"\s*([0-9a-f]+):\t\w+ \t(.*)", line)
            if not m or int(m.group(1), 16) in DATA:
                continue
            if re.search(r"\.word|unknown|\(bad\)", m.group(2)):
                bad.append(line.strip())
    check("isa", not bad, "%d suspect lines" % len(bad) + ("\n  " + "\n  ".join(bad[:8]) if bad else ""))

    raw, deny = [], []
    for path in sorted(pathlib.Path(src).rglob("*.rs")):
        text = path.read_text().split("#[cfg(test)]")[0]      # unit tests may use any literal
        is_exempt = path.name in ("regs.rs", "reset.rs") or "tests" in path.parts
        for n, line in enumerate(text.splitlines(), 1):
            code = line.split("//")[0]
            if not is_exempt and HEX.search(code):
                raw.append("%s:%d: %s" % (path, n, line.strip()))
            if DENY.search(line):
                deny.append("%s:%d: %s" % (path, n, line.strip()))
    check("raw address", not raw, "\n  ".join([""] + raw[:8]))
    check("denylist", not deny, "\n  ".join([""] + deny[:8]))
    sys.exit(1 if failures else 0)



if __name__ == "__main__":
    main()
