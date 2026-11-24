#!/usr/bin/env python3
"""Lay the rebuilt PROM functions over the user's stock IP27 PROM payload.

    overlay.py STOCK.bin ELF FUNCTIONS.txt OUT.bin

STOCK.bin is the payload promkit unpacks (`segments/ip27prom.bin`). ELF is the rebuild's output. Each of
its `.text.fn_<offset>` and `.text.k1.fn_<offset>` sections replaces the stock function of that name: the
stock function's whole range is cleared to zero words first, then ours is written at the start, and ours
must fit. Other loadable sections (`.rodata*`) are written at their address's flash offset (its low 20
bits). OUT.bin is the stock payload with those changes, the same length. A report of what was replaced
goes to stdout. Nothing of SGI's is read except STOCK.bin.
"""
import struct
import sys

FLASH_MASK = 0xFFFFF


def sections(elf):
    """(name, addr, bytes) for each allocated section with contents of a big-endian ELF64."""
    if elf[:4] != b"\x7fELF" or elf[4] != 2 or elf[5] != 2:
        raise SystemExit("not a big-endian ELF64 file")
    shoff, = struct.unpack_from(">Q", elf, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from(">HHH", elf, 0x3A)
    hdrs = []
    for i in range(shnum):
        name, typ, flags, addr, off, size = struct.unpack_from(">IIQQQQ", elf, shoff + i * shentsize)
        hdrs.append((name, typ, flags, addr, off, size))
    stroff = hdrs[shstrndx][4]
    out = []
    for name, typ, flags, addr, off, size in hdrs:
        if not flags & 2 or typ != 1 or not size:      # SHF_ALLOC, PROGBITS
            continue
        end = elf.index(b"\0", stroff + name)
        out.append((elf[stroff + name:end].decode(), addr, elf[off:off + size]))
    return out


def function_sizes(path):
    sizes = {}
    for line in open(path):
        if line.startswith("#") or not line.strip():
            continue
        off, size, name = line.split()
        sizes[name] = (int(off, 16), int(size, 16))
    return sizes


def main(argv):
    if len(argv) != 5:
        raise SystemExit(__doc__)
    stock = bytearray(open(argv[1], "rb").read())
    elf = open(argv[2], "rb").read()
    sizes = function_sizes(argv[3])
    errors = []
    replaced = []
    for name, addr, data in sections(elf):
        flash = addr & FLASH_MASK
        if ".fn_" in name:
            fn = "fn_" + name.rsplit("fn_", 1)[1]
            if fn not in sizes:
                errors.append("%s: no such function in the list" % name)
                continue
            off, size = sizes[fn]
            if flash != off:
                errors.append("%s: placed at %#x, SGI's is at %#x" % (name, flash, off))
            elif len(data) > size:
                errors.append("%s: %d bytes, SGI's function has %d" % (name, len(data), size))
            else:
                stock[off:off + size] = bytes(size)
                stock[off:off + len(data)] = data
                replaced.append((fn, len(data), size))
        elif name.startswith(".rodata"):
            if flash + len(data) > len(stock):
                errors.append("%s: runs past the end of the payload" % name)
            else:
                stock[flash:flash + len(data)] = data
                replaced.append((name, len(data), None))
        else:
            errors.append("%s: not a section the overlay places" % name)
    for e in errors:
        print("overlay: " + e, file=sys.stderr)
    if errors:
        return 1
    open(argv[4], "wb").write(stock)
    fns = [r for r in replaced if r[2] is not None]
    print("overlay: %d functions replaced (%d of SGI's bytes cleared, %d written)" %
          (len(fns), sum(r[2] for r in fns), sum(r[1] for r in fns)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
