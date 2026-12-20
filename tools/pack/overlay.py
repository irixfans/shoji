#!/usr/bin/env python3
"""Lay the rebuilt PROM functions over the user's stock IP27 PROM payload.

    overlay.py [--profile ip27|ip30|ip35|ip24|io6|ip35baseio] STOCK.bin ELF FUNCTIONS.txt OUT.bin

STOCK.bin is the payload promkit unpacks (`segments/ip27prom.bin`). ELF is the rebuild's output. Each of
its `.text.fn_<offset>` and `.text.k1.fn_<offset>` sections replaces the stock function of that name: the
stock function's whole range is cleared to zero words first, then ours is written at the start, and ours
must fit. A `.text.ovf.fn_<offset>` section is a function that did not fit: it sits in the flash tail and a
jump written at SGI's address (the rest of the range cleared) enters it; one that continues in a second piece
(`.text.ovf.fn_<offset>.<word>`) has no jump of its own for that piece. Other loadable sections (`.rodata*`, and `.text.helpers`, the compiler-made functions) are written at their address's flash offset (its low 20
bits). OUT.bin is the stock payload with those changes; it grows (erased bytes) only to reach the flash tail. A report of what was replaced
goes to stdout, and OUT.bin.ovf lists the flash ranges of overflow functions with the offset of
the function each stands for. Nothing of SGI's is read except STOCK.bin.

The IP27 PROM sums the bytes of its image when it copies itself to RAM and stops unless the sum is zero modulo
256 (the image's length is the difference of the two address words at LEN_WORD and START_WORD). If STOCK.bin
has that property, so does OUT.bin: one byte of an unused, cleared word is set to make up the difference.
The profile (default ip27) picks that rule and the flash's size: ip35's sum covers the whole payload (no address
words) and is kept through the zero byte at 0xff, the end of the padding before the entry stubs at 0x100 (every rebuilt
function fills SGI's range, so no cleared word is free); its flash is reached through the 4 MiB boot window at 0x1fc00000,
and its free tail runs from the payload's end to the window's end at 0x400000 (the environment store lies beyond it, at 0x9e0000). ip24 (the Indy and Indigo2 PROM) is a
512 KiB flat image of 32-bit code, so its ELF is 32-bit; it has no sum, and its free tail (the last 1,536 bytes, from 0x7fa00) is kept for the boot badge.
"""
import struct
import sys

PROFILES = {
    # where the free tail ends (the environment sectors or the window's end); where the PROM
    # keeps the end and the start address of its image, or None when it sums nothing
    "ip27": dict(tail_end=0xE0000, sum_words=(0xDD700, 0xDD708)),
    "ip35": dict(tail_end=0x400000, sum_words=None, sum_whole=0xFF),
    # The Octane's flash is 1 MiB on QEMU's octane; the fitted part is not identified, so the tail is the model's.
    "ip30": dict(tail_end=0x100000, sum_words=None),
    # the last 1,536 bytes of the Indy PROM's 512 KiB are all the free flash it has: the boot badge's (docs/designs/prom-boot-art.md)
    "ip24": dict(tail_end=0x7FA00, sum_words=None),
    # The base I/O PROM's ELF: one segment loaded at 0xc000000011c00000 with file offsets equal to offsets from there,
    # so functions are replaced in place; it has no sum. The bytes after the file are its bss, so the only room for a function
    # that does not fit is past the memory size (0x35cbe0): `.text.ovf.fn_*` sections there, padded with zeros as the bss reads.
    "io6": dict(tail_end=0x400000, sum_words=None, base=0x11C00000, pad=0),
    # The IP35 base I/O monitor's ELF: the same shape as io6's, loaded at 0xc000000013000000.
    "ip35baseio": dict(tail_end=0, sum_words=None, base=0x13000000),
}
TAIL_END = 0xE0000
PAD = 0xFF
LEN_WORD, START_WORD = 0xDD700, 0xDD708
SUM_WHOLE = None


BASE = 0x1FC00000


def flash_offset(addr):
    """The flash offset of a PROM address through any alias: the boot window is 0x1fc00000 of the physical map."""
    return (addr & 0x1FFFFFFF) - BASE


def set_profile(name):
    global TAIL_END, LEN_WORD, START_WORD, BASE, SUM_WHOLE, PAD
    prof = PROFILES[name]
    PAD = prof.get("pad", 0xFF)
    SUM_WHOLE = prof.get("sum_whole")
    BASE = prof.get("base", 0x1FC00000)
    TAIL_END = prof["tail_end"]
    LEN_WORD, START_WORD = prof["sum_words"] or (None, None)


def sections(elf, any_order=False):
    """(name, addr, bytes) for each allocated section with contents of a big-endian ELF32 or ELF64, or with
    any_order of a little-endian one (only for reading sizes: the overlay itself takes big-endian code)."""
    if elf[:4] != b"\x7fELF" or elf[4] not in (1, 2) or elf[5] not in ((1, 2) if any_order else (2,)):
        raise SystemExit("not a big-endian ELF file")
    o = "<" if elf[5] == 1 else ">"
    wide = elf[4] == 2
    if wide:
        shoff, = struct.unpack_from(o + "Q", elf, 0x28)
        shentsize, shnum, shstrndx = struct.unpack_from(o + "HHH", elf, 0x3A)
        fmt = o + "IIQQQQ"
    else:
        shoff, = struct.unpack_from(o + "I", elf, 0x20)
        shentsize, shnum, shstrndx = struct.unpack_from(o + "HHH", elf, 0x2E)
        fmt = o + "IIIIII"
    hdrs = []
    for i in range(shnum):
        name, typ, flags, addr, off, size = struct.unpack_from(fmt, elf, shoff + i * shentsize)
        hdrs.append((name, typ, flags, addr, off, size))
    stroff = hdrs[shstrndx][4]
    out = []
    for name, typ, flags, addr, off, size in hdrs:
        if not flags & 2 or typ != 1 or not size:      # SHF_ALLOC, PROGBITS
            continue
        end = elf.index(b"\0", stroff + name)
        out.append((elf[stroff + name:end].decode(), addr, elf[off:off + size]))
    return out


def grow(stock, end):
    """Extend the payload with erased flash up to `end`: the tail past SGI's payload is free space."""
    if len(stock) < end:
        stock.extend(bytes([PAD]) * (end - len(stock)))


def keep_checksum(stock, orig, cleared, written):
    """Set one byte so the image sums to zero modulo 256 as `orig` does, over the length its address words
    give. The byte is the last of the highest word that lies in a cleared function range and holds none
    of our code. Returns its offset, or None when nothing is needed or `orig` has no such sum."""
    if SUM_WHOLE is not None:
        n = len(orig)
    elif LEN_WORD is None or len(orig) < START_WORD + 8:
        return None
    else:
        end, start = (struct.unpack_from(">Q", orig, o)[0] for o in (LEN_WORD, START_WORD))
        n = end - start
    if not 0 < n <= len(orig) or sum(orig[:n]) & 0xFF:
        return None
    fix = (-sum(stock[:n])) & 0xFF
    if not fix:
        return None
    if SUM_WHOLE is not None:       # a fixed spot: zero in SGI's image and in the output (a rebuilt zero pad may cover it)
        if orig[SUM_WHOLE] or stock[SUM_WHOLE]:
            raise SystemExit("overlay: byte %#x cannot hold the checksum byte" % SUM_WHOLE)
        stock[SUM_WHOLE] = fix
        return SUM_WHOLE
    free = bytearray(n)
    for ranges, v in ((cleared, 1), (written, 0)):
        for lo, hi in ranges:
            free[lo:min(hi, n)] = bytes([v]) * max(0, min(hi, n) - lo)
    for a in range((n & ~3) - 4, -1, -4):
        if all(free[a:a + 4]):
            stock[a + 3] = fix
            return a + 3
    raise SystemExit("overlay: no unused word to hold the checksum byte")


def sums_to_zero(image, orig):
    """True when `image` sums to zero modulo 256 over the length `orig`'s address words give."""
    end, start = (struct.unpack_from(">Q", orig, o)[0] for o in (LEN_WORD, START_WORD))
    return sum(image[:end - start]) & 0xFF == 0


def function_sizes(path):
    sizes = {}
    for line in open(path):
        if line.startswith("#") or not line.strip():
            continue
        off, size, name = line.split()
        sizes[name] = (int(off, 16), int(size, 16))
    return sizes


def main(argv):
    argv = list(argv)
    set_profile("ip27")
    if len(argv) > 2 and argv[1] == "--profile":
        set_profile(argv[2])
        del argv[1:3]
    if len(argv) != 5:
        raise SystemExit(__doc__)
    stock = bytearray(open(argv[1], "rb").read())
    elf = open(argv[2], "rb").read()
    sizes = function_sizes(argv[3])
    errors = []
    replaced = []
    overflow = []       # (start, end, function offset) of each overflow function
    later = []
    orig = bytes(stock)
    cleared, written = [], []       # flash ranges of replaced functions, and of what we wrote
    for name, addr, data in sections(elf):
        flash = flash_offset(addr)
        if ".ovf.fn_" in name:
            # Larger than SGI's function: ours sits in free flash (the tail, or the cleared remains of
            # rebuilt functions) and a jump at SGI's address enters it. Written after everything else.
            fn = "fn_" + name.rsplit("fn_", 1)[1]
            if fn.split(".")[0] not in sizes:
                errors.append("%s: no such function in the list" % name)
            elif "." in fn:
                later.append((name, fn, addr, data))
            elif sizes[fn][1] < 8:
                errors.append("%s: SGI's function has no room for the jump" % name)
            elif flash + len(data) > TAIL_END:
                errors.append("%s: runs past the flash tail" % name)
            else:
                later.append((name, fn, addr, data))
        elif ".fn_" in name:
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
                cleared.append((off, off + size))
                written.append((off, off + len(data)))
        elif name.startswith(".rodata") or name == ".text.helpers":
            if name == ".text.helpers" and flash < len(orig):
                errors.append("%s: at %#x, inside SGI's %#x-byte image" % (name, flash, len(orig)))
            elif flash + len(data) > TAIL_END:
                errors.append("%s: runs past the flash tail" % name)
            else:
                grow(stock, flash + len(data))
                stock[flash:flash + len(data)] = data
                replaced.append((name, len(data), None))
                written.append((flash, flash + len(data)))
        else:
            errors.append("%s: not a section the overlay places" % name)
    entered = {fn for _, fn, _, _ in later if "." not in fn}
    for name, fn, addr, data in later:
        if "." in fn and fn.split(".")[0] not in entered:
            errors.append("%s: no first piece of %s" % (name, fn.split(".")[0]))
        elif "." not in fn:
            off, size = sizes[fn]
            stock[off:off + size] = bytes(size)
            cleared.append((off, off + size))
    for name, fn, addr, data in later:
        off, size = sizes[fn.split(".")[0]]
        flash = flash_offset(addr)
        if "." in fn:       # a second piece: no jump at SGI's address, it is entered from the first piece
            replaced.append((fn, len(data), None))
        else:
            stock[off:off + 4] = struct.pack(">I", 2 << 26 | (addr & 0x0FFFFFFF) >> 2)
            replaced.append((fn, len(data), size))
            written.append((off, off + 8))
        grow(stock, flash + len(data))
        stock[flash:flash + len(data)] = data
        overflow.append((flash, flash + len(data), off))
        written.append((flash, flash + len(data)))
    for e in errors:
        print("overlay: " + e, file=sys.stderr)
    if errors:
        return 1
    fix = keep_checksum(stock, orig, cleared, written)
    open(argv[4], "wb").write(stock)
    with open(argv[4] + ".ovf", "w") as f:       # for the comparer: code in the tail stands for its function
        for lo, hi, off in sorted(overflow):
            f.write("%#x %#x %#x\n" % (lo, hi, off))
    fns = [r for r in replaced if r[2] is not None]
    print("overlay: %d functions replaced (%d of SGI's bytes cleared, %d written)" %
          (len(fns), sum(r[2] for r in fns), sum(r[1] for r in fns)))
    if fix is not None:
        print("overlay: checksum byte set at %#x" % fix)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
