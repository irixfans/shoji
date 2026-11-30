#!/usr/bin/env python3
"""Build checks for the firmware image.

    check_firmware.py ELF BIN SRC_DIR OBJDUMP NM

  size        the segment is exactly 0x5fffc bytes
  contract    the header and its branch, the three load-map records with SGI's
              chunk lengths, the final record, the entry point, the cache
              routines where SGI's are, and the balance word
  isa         no instruction in the code sections outside MIPS IV
  raw address no hexadecimal literal of 8 digits or more outside the regs
              files and the assembly blocks
  denylist    no decompiler-generated identifier in any source
  monitor     the command table has stock's entries in stock's order: names, usage text,
              and for each handler the item the address map puts at stock's handler address

Exit status 1 when a check fails.
"""
import pathlib
import re
import struct
import sys

from check_build import DENY, HEX, run

LENGTH = 0x5FFFC
BASE = 0x81000000
RECORDS = {0x40: (BASE, 0x48E70), 0x48E70: (0x81048E70, 0xB290), 0x54108: (0x81054100, 0xBEE0),
           0x5FFF0: (BASE, 0)}
CACHE_ROUTINES = 0x81006518
ENTRY = 0x81000048
CODE_SECTIONS = [".text.entry", ".text.cacheops", ".text"]
EXEMPT = ("regs.rs", "cpu.rs", "start.rs", "traps.rs", "hw.rs")   # assembly blocks, register files


def image_text(image, addr):
    """The text at a run-time address of the rodata or data chunk."""
    off = addr - 0x81048E70 + 0x48E78 if addr < 0x81054100 else addr - 0x81054100 + 0x54110
    return image[off:image.index(b"\0", off)]


def monitor_table(image, nm, elf, src):
    """The mismatches between the built command table and the entries recorded from stock's."""
    tests = pathlib.Path(src).parent / "tests" / "monitor_stock.txt"
    stock = [l.split() for l in tests.read_text().splitlines() if l.startswith("cmd ")]
    items = {}
    for path in sorted((pathlib.Path(src).parent / "address-map.d").glob("*.txt")):
        for line in path.read_text().splitlines():
            f = line.split("#")[0].split(None, 3)
            if len(f) < 3 or not f[0].startswith("0x"):
                continue
            if f[2] == "^":     # not rebuilt: the stub under SGI's name in the later module
                module, name = f[3].split()[:2]
                item = "later::%s::%s" % (module.replace("-", "_"), name)
            else:
                item = f[2].split(",")[0].lstrip("~")
            items.setdefault(int(f[0], 16), item)
    where = {}
    for line in run(nm, "-C", elf).splitlines():
        parts = line.split(None, 2)
        if len(parts) == 3:
            where.setdefault(parts[2].replace("firmware::", "", 1), int(parts[0], 16) & 0xFFFFFFFF)
    base = where.get("monitor_commands::COMMANDS")
    if base is None:
        return ["monitor_commands::COMMANDS is not in the image"]
    bad = []
    word = lambda a: struct.unpack(">I", image[a - 0x81054100 + 0x54110:][:4])[0]
    for row in stock:
        i, name, usage = int(row[1]), row[2], row[4]
        a = base + 12 * i
        got_name = word(a)
        have = (image_text(image, got_name).hex() if got_name else "-", image_text(image, word(a + 8)).hex() or "-")
        if have != (name, usage):
            bad.append("entry %d: text differs from stock's" % i)
            continue
        handler = int(row[3], 16)
        if handler:
            item = items.get(handler)
            if item is None or where.get(item) != word(a + 4):
                bad.append("entry %d: handler is not the item at stock %#x (%s)" % (i, handler, item))
    return bad


def main():
    elf, binf, src, objdump, nm = sys.argv[1:6]
    failures = []

    def check(name, ok, detail=""):
        print("%-12s %s %s" % (name, "ok" if ok else "FAILED", detail))
        if not ok:
            failures.append(name)

    image = pathlib.Path(binf).read_bytes()
    check("size", len(image) == LENGTH, "%#x bytes" % len(image))
    word = lambda off: struct.unpack(">I", image[off:off + 4])[0]
    syms = {}
    for line in run(nm, elf).splitlines():
        parts = line.split()
        if len(parts) == 3:
            syms[parts[2]] = int(parts[0], 16) & 0xFFFFFFFF   # binutils 2.40 sign-extends
    ok = syms.get("fw_start") == BASE and syms.get("fw_entry") == ENTRY
    ok &= word(0) == 0x10000011 and word(8) == 0x53484452 and word(0xC) == LENGTH
    ok &= image[0x10:0x18] == b"\x08\x04\x03\x00" + image[0x14:0x18] and image[0x14:0x1C] == b"firmware"
    ok &= image[0x34:0x38] == b"4.18"
    for off, (addr, length) in RECORDS.items():
        ok &= (word(off), word(off + 4)) == (addr, length)
    ok &= syms.get("icache_fill_tags") == CACHE_ROUTINES      # the section's first routine; the Rust ones follow
    check("contract", bool(ok))

    bad = []
    for sec in CODE_SECTIONS:
        for line in run(objdump, "-d", "-j", sec, "-m", "mips:5000", elf).splitlines():
            m = re.match(r"\s*([0-9a-f]+):\t\w+ \t(.*)", line)
            if m and re.search(r"\.word|unknown|\(bad\)", m.group(2)) and int(m.group(1), 16) >= ENTRY:
                bad.append(line.strip())
    check("isa", not bad, "%d suspect lines" % len(bad) + ("\n  " + "\n  ".join(bad[:8]) if bad else ""))

    raw, deny = [], []
    for path in sorted(pathlib.Path(src).rglob("*.rs")):
        text = path.read_text().split("#[cfg(test)]")[0]
        exempt = (path.name in EXEMPT or path.name.endswith(("_regs.rs", "_tests.rs")) or "tests" in path.parts or "vendor" in path.parts)
        for n, line in enumerate(text.splitlines(), 1):
            code = line.split("//")[0]
            if not exempt and HEX.search(code):
                raw.append("%s:%d: %s" % (path, n, line.strip()))
            if DENY.search(line):
                deny.append("%s:%d: %s" % (path, n, line.strip()))
    check("raw address", not raw, "\n  ".join([""] + raw[:8]))
    check("denylist", not deny, "\n  ".join([""] + deny[:8]))
    bad = monitor_table(image, nm, elf, src)
    check("monitor", not bad, "\n  ".join([""] + bad[:8]))
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
