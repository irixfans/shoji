"""Record SGI's 64-bit ELF loader (entry 0x810343c4) and its relocation helpers under Unicorn against
scripted file reads, memory descriptors and console output, on synthetic ELF64 images. Writes
tests/loader_elf64_stock.txt, which the loader_elf64 host test replays.

    tools/re-run --workspace DIR python3 rec/loader_elf64_stock.py > loader_elf64_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
The file, descriptor, allocation and console routines the loader calls are replaced by Python
routines at their entry addresses; the string, memory and 64-bit helpers run as stock code.
"""
import random
import struct
import sys
import zlib

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import load_flat, se

ENTRY = 0x810343C4
OPEN, READ, CLOSE, SEEK = 0x8100E900, 0x8100ECC0, 0x8100F0B8, 0x8100F180
GET_ENTRY, REPORT, PRINTF, PUTCHAR = 0x81017148, 0x81015E2C, 0x810442DC, 0x810439D4
MALLOC, FREE = 0x8103B734, 0x8103B75C
DESC_MAX, DESC_AT, RANGE = 0x8103F830, 0x8103F8B4, 0x81039980
REGISTER, SETENV, FLUSH = 0x81014DE0, 0x81040810, 0x81004D18
DEBUG_WORD, VERBOSE_WORD = 0x810720D0, 0x810720D4
STATE_WORDS = [0x81071820, 0x81071824, 0x81071828, 0x8107182C, 0x81071830, 0x81071838, 0x8107183C, 0x81071840,
               0x81071844, 0x81071848, 0x8107184C, 0x81071860, 0x81071868, 0x8107186C, 0x81071870, 0x81071880,
               0x81071888, 0x8107188C, 0x810720D4]
NETWORK_DRIVER = 0x81029CD8
HEAP_BASE = 0x81400000

PREFILL = [(0x80200000, 0x300), (0x80210000, 0x300), (0x809FFC00, 0x400)]
NAME, EHDR, ENTRY_OUT, IOB, DESC = 0x80600000, 0x80601000, 0x80602000, 0x80603000, 0x80604000
DESC_BASE_PAGE, DESC_PAGES = 0x900, 0x100
DESC_END = (DESC_BASE_PAGE + DESC_PAGES) << 12
FIRST_FD = 5
ELF_IDENT = bytes([0x7F, 0x45, 0x4C, 0x46, 2])

# Conversions whose value stock takes from a register it never set (0-based, by conversion).
STALE_REPORT = {0x81051CA8: [1], 0x81051CE8: [1]}
STALE = {0x81051E78: [0], 0x81051F14: [0], 0x810520B0: [0]}


def be(fmt, *v):
    return struct.pack(">" + fmt, *v)


def hexs(b):
    """Hex, with each run of four or more zero bytes written (count)."""
    b = bytes(b)
    out, i = [], 0
    while i < len(b):
        j = i
        while j < len(b) and b[j] == 0:
            j += 1
        if j - i >= 4:
            out.append("(%d)" % (j - i))
            i = j
        else:
            out.append("%02x" % b[i])
            i += 1
    return "".join(out)


def fnv(b):
    h = 0xCBF29CE484222325
    for x in bytes(b):
        h = ((h ^ x) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return "%016x" % h


def r32(fw, a):
    return struct.unpack(">I", bytes(fw.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]


def reg(fw, n):
    return fw.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF


def text(fw, a):
    return fw.cstr(a).decode("latin1")


def consumed(fmt, words, dword_on_odd, stale):
    word = lambda i: words[i] if i < len(words) else 0
    out, index, n, i = [], 0, 0, 0
    while i < len(fmt):
        if fmt[i] != "%":
            i += 1
            continue
        i += 1
        longs = 0
        while fmt[i] == "l":
            longs += 1
            i += 1
        i += 1
        if longs == 2:
            while (index % 2 == 1) != dword_on_odd:
                index += 1
            index += 2
            item = "%x:%x" % (word(index - 2), word(index - 1))
        else:
            index += 1
            item = "%x" % word(index - 1)
        out.append("*" if n in stale else item)
        n += 1
    return " ".join(out)


def escape(s):
    return s.replace("\n", "\\n")


EXECUTED = set()


def watch(fw):
    """With the argument "coverage", note every loader instruction that runs; the summary goes to stderr."""
    if "coverage" in sys.argv:
        fw.mu.hook_add(UC_HOOK_CODE, lambda mu, addr, size, ud: EXECUTED.add(addr & 0xFFFFFFFF),
                       begin=se(0x81032E00), end=se(0x81035818))


class Run:
    def __init__(self, image, opts):
        self.fw = load_flat("/work/rec/fw418.flat")
        watch(self.fw)
        self.opts = opts
        self.image = image
        self.pos = len(ELF_IDENT)
        self.log = []
        self.heap = HEAP_BASE
        self.allocs = 0
        self.reads = 0
        self.fd_next = FIRST_FD + 1
        fw = self.fw
        fw.w32(DEBUG_WORD, 1 if opts.get("debug") else 0)
        fw.w32(VERBOSE_WORD, 1 if opts.get("verbose") else 0)
        for at, n in PREFILL:
            fw.wb(at, b"\xa5" * n)
        fw.wb(NAME, b"/dev/disk/kernel\0")
        fw.wb(EHDR, ELF_IDENT)
        fw.w32(IOB + 0x58, NETWORK_DRIVER if opts.get("net") else 0)
        fw.w32(DESC + 4, DESC_BASE_PAGE)
        fw.w32(DESC + 8, DESC_PAGES)
        self.fit_calls = 0
        hooks = {
            OPEN: self.open, READ: self.read, CLOSE: self.close, SEEK: self.seek, GET_ENTRY: self.get_entry,
            REPORT: self.report, PRINTF: self.printf, PUTCHAR: self.putchar, MALLOC: self.malloc, FREE: self.free,
            DESC_MAX: self.desc_max, DESC_AT: self.desc_at, RANGE: self.range, REGISTER: self.register,
            SETENV: self.setenv, FLUSH: self.flush,
        }
        for addr, fn in hooks.items():
            fw.mu.hook_add(UC_HOOK_CODE, self.wrap(fn), begin=se(addr), end=se(addr))

    def wrap(self, fn):
        def cb(mu, addr, size, ud):
            ret = fn()
            mu.reg_write(mc.UC_MIPS_REG_2, se((ret or 0) & 0xFFFFFFFF))
            mu.reg_write(mc.UC_MIPS_REG_PC, mu.reg_read(mc.UC_MIPS_REG_31))
        return cb

    def stack_words(self, n):
        sp = reg(self.fw, 29)
        return [r32(self.fw, sp + 0x10 + 4 * i) for i in range(n)]

    def args(self):
        return [reg(self.fw, 4 + i) for i in range(4)]

    def open(self):
        a0, a1, a2, _ = self.args()
        if self.opts.get("open_fail"):
            rc = self.opts["open_fail"]
        else:
            rc = 0
            self.pos = 0
            self.fw.w32(a2, self.fd_next)
            self.fd_next += 1
        self.log.append("open %s -> %d" % (text(self.fw, a0), rc))
        return rc

    def close(self):
        self.log.append("close %d" % self.args()[0])

    def read(self):
        fd, buf, count, out = self.args()
        self.reads += 1
        fail = self.opts.get("read_fail")
        rc, n = 0, 0
        if fail and fail[0] == self.reads:
            rc = fail[1]
        else:
            n = min(count, max(len(self.image) - self.pos, 0))
            short = self.opts.get("short_read")
            if short and short[0] == self.reads:
                n = min(n, short[1])
            self.fw.wb(buf, self.image[self.pos:self.pos + n])
            self.pos += n
        self.fw.w32(out, n)
        self.log.append("read %d %#x -> %d %#x" % (fd, count, rc, n))
        return rc

    def seek(self):
        fd, pos, mode, _ = self.args()
        hi, lo = r32(self.fw, pos), r32(self.fw, pos + 4)
        rc = self.opts.get("seek_fail", 0)
        if not rc:
            self.pos = (hi << 32) | lo
        self.log.append("seek %d %#x %#x -> %d" % (fd, hi, lo, rc))
        return rc

    def get_entry(self):
        fd = self.args()[0]
        valid = self.opts.get("valid_fd", [FIRST_FD, FIRST_FD + 1, FIRST_FD + 2])
        return IOB if fd in valid else 0

    def report(self):
        a0, fmt, a2, a3 = self.args()
        words = [a2, a3] + self.stack_words(2)
        f = text(self.fw, fmt)
        self.log.append("report %s | %s" % (escape(f), consumed(f, words, False, STALE_REPORT.get(fmt, []))))

    def printf(self):
        fmt, a1, a2, a3 = self.args()
        words = [a1, a2, a3] + self.stack_words(12)
        f = text(self.fw, fmt)
        self.log.append("printf %s | %s" % (escape(f), consumed(f, words, True, STALE.get(fmt, []))))

    def putchar(self):
        self.log.append("putc %x" % self.args()[0])

    def malloc(self):
        n = self.args()[0]
        self.allocs += 1
        fail = self.opts.get("malloc_fail_after")
        if fail is not None and self.allocs > fail:
            a = 0
        else:
            a = self.heap
            self.heap += (n + 7) & ~7
        self.log.append("malloc %#x -> %#x" % (n, a))
        return a

    def free(self):
        self.log.append("free_dma %#x" % self.args()[0])

    def desc_max(self):
        d = DESC if self.opts.get("desc", True) else 0
        self.log.append("desc_max -> %#x" % d)
        return d

    def desc_at(self):
        addr, size = self.args()[:2]
        fits = self.opts.get("fits", [1])
        self.fit_calls += 1
        r = fits[min(self.fit_calls, len(fits)) - 1]
        self.log.append("desc_at %#x %#x -> %#x" % (addr, size, r))
        return r

    def range(self):
        addr, size = self.args()[:2]
        r = self.opts.get("range", 0)
        self.log.append("range %#x %#x -> %#x" % (addr, size, r))
        return r

    def register(self):
        a, b = self.args()[:2]
        r = self.opts.get("register", 0)
        self.log.append("register %#x %#x -> %#x" % (a, b, r))
        return r

    def setenv(self):
        _, value = self.args()[:2]
        self.log.append("kernname %s" % text(self.fw, value))

    def flush(self):
        self.log.append("flush")

    def go(self):
        mu = self.fw.mu
        for i, a in enumerate((NAME, FIRST_FD, ENTRY_OUT, EHDR)):
            mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a))
        mu.reg_write(mc.UC_MIPS_REG_29, se(0x80800000 - 0x100))
        mu.reg_write(mc.UC_MIPS_REG_31, se(0x80700000))
        mu.emu_start(se(ENTRY), se(0x80700000), count=20000000)
        return reg(self.fw, 2)


# ---- images

def ehdr_bytes(etype, entry, phoff, shoff, phnum, shnum, phentsize=0x38, shentsize=0x40):
    h = ELF_IDENT + bytes([2, 1]) + bytes(9)
    h += be("HHI", etype, 8, 1) + be("QQQ", entry, phoff, shoff) + be("I", 0)
    h += be("HHHHHH", 0x40, phentsize, phnum, shentsize, shnum, 0)
    assert len(h) == 0x40
    return h


def phdr(ptype, flags, off, vaddr, filesz, memsz, align=0x1000):
    return be("II", ptype, flags) + be("QQQQQQ", off, vaddr, vaddr, filesz, memsz, align)


def seg(vaddr, data, memsz, foff=None, ptype=1):
    return (ptype, vaddr, data, memsz, foff)


def exec_image(entry, segments, etype=2, pad_to=0, phoff=0x40, phnum=None):
    """segments: seg() tuples; a segment at file offset 0 takes its bytes from the file itself."""
    n = len(segments) if phnum is None else phnum
    off = phoff + 0x38 * len(segments)
    heads = []
    for ptype, vaddr, data, memsz, foff in segments:
        if foff is None:
            foff = (off + 15) & ~15
            off = foff + len(data)
        heads.append((ptype, vaddr, data, memsz, foff))
    img = bytearray(ehdr_bytes(etype, entry, phoff, 0, n, 0))
    img += bytes(phoff - 0x40)
    for ptype, vaddr, data, memsz, foff in heads:
        img += phdr(ptype, 5, foff, vaddr, len(data), memsz)
    size = max([len(img)] + [f + len(d) for _, _, d, _, f in heads])
    img += bytes(size - len(img))
    for ptype, vaddr, data, memsz, foff in heads:
        if foff != 0:
            img[foff:foff + len(data)] = data
    if pad_to:
        img += bytes(max(0, pad_to - len(img)))
    return bytes(img)


def shdr(name, stype, flags, off, size, link=0, info=0, align=1, entsize=0, addr=0):
    return be("II", name, stype) + be("QQQQ", flags, addr, off, size) + be("II", link, info) + be("QQ", align, entsize)


def sym(name, info, shndx, value, size=0):
    return be("IBBHQQ", name, info, 0, shndx, value, size)


def rel(offset, symidx, rtype, ssym=0, t3=0, t2=0, addend=None):
    e = be("QIBBBB", offset, symidx, ssym, t3, t2, rtype)
    return e + (be("Q", addend & 0xFFFFFFFFFFFFFFFF) if addend is not None else b"")


def rel_image(rng, relocs_text, relocs_data, use_rela, entry=0, names=("__start",),
              loaded_tables=False, bad=None, second=None):
    text_size, data_size, bss_size = 0x40, 0x20, 0x20
    text_bytes = bytes(rng.randrange(256) for _ in range(text_size))
    data_bytes = bytes(rng.randrange(256) for _ in range(data_size))
    strtab = b"\0"
    name_off = []
    for n in list(names) + ["alpha", "beta", "gamma"]:
        name_off.append(len(strtab))
        strtab += n.encode() + b"\0"
    # symbol 0 null; 1.. : named symbols in various sections
    syms = [sym(0, 0, 0, 0)]
    kinds = [(0x12, 1), (0x11, 2), (0x01, 3), (0x03, 1), (0x00, 2), (0x12, 2), (0x11, 3), (0x13, 1)]
    for k in range(6):
        info, shndx = kinds[k % len(kinds)]
        nm = name_off[k % len(name_off)] if k < len(name_off) else 0
        syms.append(sym(nm, info, shndx, rng.randrange(0, 0x38) & ~1, 4))
    if bad == "common":
        syms.append(sym(0, 0x11, 0xFFF2, 0))
    if bad == "scommon":
        syms.append(sym(0, 0x11, 0xFF03, 0))
    symtab = b"".join(syms)
    esize = 0x18 if use_rela else 0x10

    def pack(rels):
        return b"".join(rels)

    rel_text, rel_data = pack(relocs_text), pack(relocs_data)
    # file layout
    secs = []   # (name, type, flags, data, link, info, align, entsize, memsize)
    secs.append((0, 0, 0, b"", 0, 0, 0, 0))
    secs.append((1, 1, 6, text_bytes, 0, 0, 16, 0))
    secs.append((2, 1, 3, data_bytes, 0, 0, 8, 0))
    secs.append((3, 8, 3, bytes(bss_size), 0, 0, 8, 0))
    secs.append((4, 2, 0, symtab, 5, 1, 8, 0x18))
    secs.append((5, 3, 0, strtab, 0, 0, 1, 0))
    if loaded_tables in (True, "both", "sym"):
        secs[4] = (4, 1, 2, symtab, 5, 1, 8, 0x18)
    if loaded_tables in (True, "both", "str"):
        secs[5] = (5, 1, 2, strtab, 0, 0, 1, 0)
    secs.append((6, 4 if use_rela else 9, 0, rel_text, 4, 1, 8, esize))
    secs.append((7, 4 if use_rela else 9, 0, rel_data, 4, 2, 8, esize))
    if second:
        second_syms = b"".join([sym(0, 0, 0, 0)] + [sym(1 + 6 * k % 5, 0x12, 1 + k % 3, 4 * k) for k in range(6)])
        second_strs = b"\0start\0__start\0zz\0"
        if second == "loaded":
            secs.append((8, 1, 2, second_syms, 9, 0, 8, 0x18))
            secs.append((9, 1, 2, second_strs, 0, 0, 1, 0))
        else:
            secs.append((8, 2, 0, second_syms, 9, 1, 8, 0x18))
            secs.append((9, 3, 0, second_strs, 0, 0, 1, 0))
        secs[7] = secs[7][:4] + (8,) + secs[7][5:]
    off = 0x40
    placed = []
    for s in secs:
        off = (off + 7) & ~7
        placed.append(off)
        off += len(s[3])
    shoff = (off + 7) & ~7
    img = bytearray(ehdr_bytes(1, entry, 0, shoff, 0, len(secs), phentsize=0x38))
    img += bytes(shoff + 0x40 * len(secs) - len(img))
    for s, o in zip(secs, placed):
        img[o:o + len(s[3])] = s[3]
    for i, (s, o) in enumerate(zip(secs, placed)):
        name, stype, flags, data, link, info, align, entsize = s
        size = len(data)
        img[shoff + 0x40 * i:shoff + 0x40 * (i + 1)] = shdr(name, stype, flags, o if stype != 8 else 0, size, link, info,
                                                              align, entsize)
    return bytes(img)


WORKING = [0, 1, 2, 3, 4, 5, 6, 18, 24, 28, 29, 32]


def reloc_set(rng, count, use_rela, types=WORKING, symmax=7, offmax=0x3C, chain=0.2):
    out = []
    for i in range(count):
        t = rng.choice(types)
        off = rng.randrange(0, offmax) & ~3
        if out and rng.random() < chain:
            off = struct.unpack(">Q", out[-1][:8])[0]
        sym_ = rng.randrange(0, symmax)
        ssym = rng.choice([0, 0, 0, 3]) if rng.random() < 0.15 else 0
        t2 = rng.choice(types) if rng.random() < 0.15 else 0
        t3 = rng.choice(types) if t2 and rng.random() < 0.5 else 0
        addend = rng.randrange(0, 0x10000) if use_rela else None
        out.append(rel(off, sym_, t, ssym, t3, t2, addend))
        if t == 5 and not use_rela and rng.random() < 0.8:
            out.append(rel((off + 4) & 0x3C, sym_, 6))
    return out


IMAGES = {}
LAST = {}


def file_line(name, image):
    """The image whole, or as patches to the last image of the same length."""
    prev = LAST.get(len(image))
    LAST[len(image)] = name
    IMAGES[name] = image
    if prev:
        old = IMAGES[prev]
        runs, i = [], 0
        while i < len(image):
            if image[i] == old[i]:
                i += 1
                continue
            j = i
            gap = 0
            while j < len(image) and gap < 8:
                gap = gap + 1 if image[j] == old[j] else 0
                j += 1
            end = j - gap
            runs.append("%x:%s" % (i, hexs(image[i:end])))
            i = j
        if sum(len(r) for r in runs) < len(hexs(image)) // 2:
            return "file @%s %s" % (prev, " ".join(runs))
    return "file %s" % hexs(image)


def scenario(name, image, opts, dumps=None):
    run = Run(image, opts)
    ret = run.go()
    lines = ["scenario %s" % name, file_line(name, image)]
    for k in sorted(opts):
        v = opts[k]
        if isinstance(v, (list, tuple)):
            v = ",".join(str(x) for x in v)
        lines.append("opt %s=%s" % (k, int(v) if isinstance(v, bool) else v))
    lines.append("return %#x" % ret)
    lines += run.log
    regions = [(EHDR, 0x40), (ENTRY_OUT, 4)] + (dumps or [])
    regions.append((HEAP_BASE, min(run.heap - HEAP_BASE, 0x1000)))
    for addr, n in regions:
        lines.append("mem %#x %d %s" % (addr, n, fnv(run.fw.mu.mem_read(addr & 0x1FFFFFFF, n))))
    lines.append("state " + " ".join("%x" % r32(run.fw, a) for a in STATE_WORDS))
    lines.append("end")
    print("\n".join(lines))


# ---- direct calls of the relocation helpers

SYMTAB, SECTIONS, SHDRS, RELOCS, BASE, CELL = 0x80610000, 0x80611000, 0x80612000, 0x80613000, 0x80614000, 0x80615000
RELOCS2 = 0x80616000
FAIL = 0x810346D0
ACCUM, WORK, LOCATION, KS_PTR, SYMTAB_PTR, SHDRS_CELL, LOCAL = (0x81071868, 0x81071840, 0x81071888, 0x81071860,
                                                                0x81071870, 0x81071850, 0x81071880)
HELPERS = {"op": 0x810353A8, "rel": 0x81034C30, "rela": 0x81034BA8, "sym": 0x81034A70, "fetch": 0x81034870,
           "store": 0x81034974, "lo16": 0x810346F8, "reg": 0x81034818}
POOL32 = [0, 1, 2, 3, 0x7FFF, 0x8000, 0x8001, 0xFFFF, 0x10000, 0x7FFFFFFF, 0x80000000, 0x80007FFF, 0x80008000, 0xFFFF7FFF,
          0xFFFF8000, 0xFFFFFFFF, 0x03FFFFFF, 0x0FFFFFFC, 0x10000004, 0x9FC00000, 0x80200000, 0xA0200040]


def fixtures(rng):
    syms = [sym(0, 0, 0, 0)]
    for k in range(6):
        info = [0x12, 0x11, 0x01, 0x03, 0x00, 0x13][k]
        syms.append(sym(0, info, [1, 2, 3, 1, 2, 0xFFF2][k], rng.randrange(0, 0x100) * 4))
    secs = b"".join(be("IIII", 0, 0, rng.choice(POOL32), rng.choice(POOL32)) for _ in range(8))
    secs = b"".join(be("IIII", 0, 0, rng.choice([0, 0xA8000000, 0, 0x80000000]), rng.choice(POOL32)) for _ in range(8))
    shdrs = b"".join(shdr(0, 1, rng.choice([0, 2, 6, 0x20000002, 0x20000006]), 0, 0x40) for _ in range(8))
    relocs = b"".join(rel(rng.randrange(0, 0x40) & ~3, rng.choice([1, 2, 2, 3]), rng.choice([5, 6, 6, 2, 4, 6, 1]))
                      for _ in range(8))
    base = bytes(rng.randrange(256) for _ in range(0x40))
    # sixteen entries of symbol 1 with decoys (a LO16 of symbol 2, a non-LO16 of symbol 1) and one match
    far = b"".join(rel(4 * i, 2 if i in (3, 6, 9) else 1, 6 if i in (3, 6, 9, 13) else (5 if i % 5 == 4 else 2))
                   for i in range(16))
    return {"SYMTAB": b"".join(syms), "SECTIONS": secs, "SHDRS": shdrs, "RELOCS": relocs, "BASE": base, "RELOCS2": far}


class Helper:
    def __init__(self, fix, acc, work, loc, local, base_changes=None):
        self.fw = fw = load_flat("/work/rec/fw418.flat")
        watch(fw)
        self.failed = None
        for name, addr in (("SYMTAB", SYMTAB), ("SECTIONS", SECTIONS), ("SHDRS", SHDRS), ("RELOCS", RELOCS), ("BASE", BASE),
                           ("RELOCS2", RELOCS2)):
            fw.wb(addr, fix[name])
        fw.w32(KS_PTR, SECTIONS)
        fw.w32(SYMTAB_PTR, SYMTAB)
        fw.w32(SHDRS_CELL, CELL)
        fw.w32(CELL, SHDRS)
        fw.w32(ACCUM, acc[0])
        fw.w32(ACCUM + 4, acc[1])
        for i, w in enumerate(work):
            fw.w32(WORK + 4 * i, w)
        fw.w32(LOCATION, loc[0])
        fw.w32(LOCATION + 4, loc[1])
        fw.w32(LOCAL, local)
        fw.wb(FAIL, be("II", 0x03E00008, 0))
        fw.mu.hook_add(UC_HOOK_CODE, self.on_fail, begin=se(FAIL), end=se(FAIL))

    def on_fail(self, mu, addr, size, ud):
        self.failed = reg(self.fw, 4)
        mu.emu_stop()

    def call(self, name, args, stack=()):
        fw, mu = self.fw, self.fw.mu
        for i, a in enumerate(args):
            mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a & 0xFFFFFFFF))
        sp = 0x80800000 - 0x100
        for i, a in enumerate(stack):
            fw.w32(sp + 0x10 + 4 * i, a)
        mu.reg_write(mc.UC_MIPS_REG_29, se(sp))
        mu.reg_write(mc.UC_MIPS_REG_31, se(0x80700000))
        mu.emu_start(se(HELPERS[name]), se(0x80700000), count=100000)
        return reg(fw, 2), reg(fw, 3)

    def outputs(self):
        fw = self.fw
        acc = [r32(fw, ACCUM), r32(fw, ACCUM + 4)]
        work = [r32(fw, WORK + 4 * i) for i in range(4)]
        return acc, work


def hx(*v):
    return " ".join("%x" % (x & 0xFFFFFFFF) for x in v)


def vectors():
    rng = random.Random(0xE1F64)
    fix = fixtures(rng)
    for name in ("SYMTAB", "SECTIONS", "SHDRS", "RELOCS", "BASE", "RELOCS2"):
        print("fix %s %s" % (name, hexs(fix[name])))

    def fresh(acc=None, work=None, loc=None, local=None):
        acc = acc or [rng.choice(POOL32), rng.choice(POOL32)]
        work = work or [rng.choice(POOL32) for _ in range(4)]
        loc = loc or [rng.choice(POOL32), rng.choice([0, 0, 0x80200000, 0x90000000, 0x10000000, 0x7FFFFFFC])]
        local = rng.choice([0, 1]) if local is None else local
        return acc, work, loc, local

    # apply_reloc_op: every type, both flags
    for t in range(0, 0x24):
        hot = t in (0, 1, 2, 3, 4, 5, 6, 18, 24, 28, 29, 32)
        for flag in (0, 1):
            for _ in range(10 if hot else 1):
                acc, work, loc, local = fresh()
                v = [rng.choice(POOL32), rng.choice(POOL32)]
                h = Helper(fix, acc, work, loc, local)
                st, _ = h.call("op", (v[0], v[1], t, flag))
                a, w = h.outputs()
                print("op %s -> %s" % (hx(*acc, *work, *loc, local, *v, t, flag), hx(st, *a, *w)))
    for target in (0x7FFF, 0x8000, 0xFFFF8000, 0xFFFF7FFF, 0, 1, 0xFFFFFFFF):
        for half in (0, 1, 0x7FFF):
            for acc_lo in (0, 1, 0x7FFF, 0x8000, 0xFFFF):
                s16 = acc_lo - 0x10000 if acc_lo & 0x8000 else acc_lo
                v_lo = (target - half - s16) & 0xFFFFFFFF
                work = [0x12345678, half << 16, 0xAAAAAAAA, 0x55555555]
                h = Helper(fix, [0, acc_lo], work, [0, 0], 0)
                st, _ = h.call("op", (0, v_lo, 1, 0))
                a, w = h.outputs()
                print("op %s -> %s" % (hx(0, acc_lo, *work, 0, 0, 0, 0, v_lo, 1, 0), hx(st, *a, *w)))
    # RELA accumulate: code and the entry's addend
    for code in range(0, 14):
        for _ in range(3):
            acc, work, loc, local = fresh()
            h = Helper(fix, acc, work, loc, local)
            st, _ = h.call("rela", (code, BASE, 0, 0))
            a, w = h.outputs()
            print("rela %s -> %s" % (hx(*acc, code), hx(h.failed if h.failed is not None else 0xFFFF, *a)))
    # REL accumulate
    for code in range(0, 14):
        for _ in range(8):
            acc, work, loc, local = fresh()
            idx, n = rng.randrange(0, 8), rng.choice([8, 8, 5, 3])
            base = BASE - rng.choice([0, 0, 4]) + rng.choice([0, 1, 2, 3])
            h = Helper(fix, acc, work, loc, local)
            h.call("rel", (code, idx, n, base), (RELOCS,))
            a, w = h.outputs()
            print("rel %s -> %s" % (hx(*acc, *work, local, code, idx, n, base - BASE + 0x100), hx(h.failed if h.failed is not None else 0xFFFF, *a)))
    # symbol_value
    for symbol in range(0, 7):
        for mode in range(0, 8):
            acc, work, loc, local = fresh()
            h = Helper(fix, acc, work, loc, local)
            v0, v1 = h.call("sym", (symbol, mode, 0, 0))
            print("sym %s -> %s" % (hx(symbol, mode), "%x -" % h.failed if h.failed is not None else hx(0xFFFF, v0, v1)))
    # operand fetch and store
    for size in (0, 1, 2, 3, 4, 5, 8, 9):
        for off in (0, 4, 8, 0x13):
            acc, work, loc, local = fresh()
            h = Helper(fix, acc, work, loc, local)
            if size in (0, 2, 4, 8):
                h.call("fetch", (size, BASE, 0, off))
                a, w = h.outputs()
                print("fetch %s -> %s" % (hx(size, off, *work), hx(*w)))
            acc, work, loc, local = fresh()
            h = Helper(fix, acc, work, loc, local)
            h.call("store", (size, BASE, 0, off))
            print("store %s -> %s %s" % (hx(size, off, *work), h.failed if h.failed is not None else "ok", fnv(h.fw.mu.mem_read(BASE & 0x1FFFFFFF, 0x40))))
    # LO16 search
    for idx in range(0, 8):
        for n in (8, 6, 3):
            h = Helper(fix, [0, 0], [0] * 4, [0, 0], 0)
            v0, _ = h.call("lo16", (idx, n, RELOCS))
            print("lo16 %s -> %x" % (hx(idx, n), (v0 - RELOCS) & 0xFFFFFFFF if v0 else 0xFFFFFFFF))
    for idx in range(0, 16):
        for n in (16, 14, 9):
            h = Helper(fix, [0, 0], [0] * 4, [0, 0], 0)
            v0, _ = h.call("lo16", (idx, n, RELOCS2))
            print("lo16b %s -> %x" % (hx(idx, n), (v0 - RELOCS2) & 0xFFFFFFFF if v0 else 0xFFFFFFFF))
    # region check
    for _ in range(40):
        a = [rng.choice(POOL32), rng.choice(POOL32), rng.choice(POOL32), rng.choice(POOL32 + [0xFFFFFFFC, 0xFFFFFFFD])]
        if rng.random() < 0.5:
            a[2], a[3] = a[0] if rng.random() < 0.7 else a[2], (a[1] & 0xF0000000) | rng.randrange(0, 0x1000)
        h = Helper(fix, [0, 0], [0] * 4, [0, 0], 0)
        v0, _ = h.call("reg", tuple(a))
        print("reg %s -> %x" % (hx(*a), v0))


def main():
    text_seg = bytes((i * 7 + 1) & 0xFF for i in range(0x200))
    data_seg = bytes((i * 3 + 5) & 0xFF for i in range(0x80))
    two = [seg(0x80200000, text_seg, 0x200, 0), seg(0x80210000, data_seg, 0x180)]
    split = [seg(0x80200000, text_seg, 0x200, 0), seg(0x80210000, data_seg, 0x180, 0x400)]
    back = [seg(0x80210000, data_seg, 0x180, 0x300), seg(0x80200000, text_seg, 0x200, 0x100)]

    def run_exec(name, entry, segs, opts=None, **kw):
        dumps = [(((v & 0x1FFFFFFF) | 0x80000000), min(m, 0x300)) for t, v, d, m, o in segs if t == 1]
        scenario(name, exec_image(entry, segs, **kw), opts or {}, dumps)

    run_exec("exec-basic", 0x80200040, two)
    run_exec("exec-basic-debug", 0x80200040, two, {"debug": True, "verbose": True})
    run_exec("exec-verbose-only", 0x80200040, two, {"verbose": True})
    run_exec("exec-entry-uncached", 0xFFFFFFFFA0200040, two)
    run_exec("exec-entry-high-single", 0x1000000080200040, two)
    run_exec("exec-entry-high-both", 0x9000000080200040, two)
    run_exec("exec-note-only", 0x80200000, [seg(0x80200000, b"note", 4, None, 4)])
    run_exec("exec-no-program-headers", 0x80200000, [], phnum=0)
    run_exec("exec-zero-size", 0x80200000, [seg(0x80200000, b"", 0), seg(0x80210000, b"", 0x40, 0x100)],
             {"debug": True, "verbose": True}, pad_to=0x200)
    run_exec("exec-offset-zero-short", 0x80200000, [seg(0x80200000, text_seg[:0x30], 0x30, 0)])
    run_exec("exec-offset-zero-fits", 0x80200000, [seg(0x80200000, text_seg[:0x100], 0x100, 0)], pad_to=0x100)
    run_exec("exec-offset-zero-fits-exact", 0x80200000, [seg(0x80200000, text_seg[:0x78], 0x78, 0)], pad_to=0x78)
    run_exec("exec-offset-zero-fits-one-less", 0x80200000, [seg(0x80200000, text_seg[:0x77], 0x77, 0)], pad_to=0x77)
    run_exec("exec-offset-zero-phdrs-late", 0x80200000, [seg(0x80200000, text_seg[:0x100], 0x100, 0)], phoff=0x60,
             pad_to=0x100)
    run_exec("exec-no-fit", 0x80200000, two, {"fits": [1, 0]})
    run_exec("exec-no-fit-first", 0x80200000, two, {"fits": [0]})
    run_exec("exec-range", 0x80200000, two, {"range": 1})
    run_exec("exec-range-2nd", 0x80200000, two, {"range": 5})
    run_exec("exec-short-segment", 0x80200000, two, {"short_read": (2, 0x10)})
    run_exec("exec-read-error", 0x80200000, two, {"read_fail": (3, 9)})
    run_exec("exec-phdr-read-error", 0x80200000, two, {"read_fail": (2, 5)})
    run_exec("exec-seek-error", 0x80200000, split, {"seek_fail": 7}, pad_to=0x500)
    run_exec("exec-seek-forward", 0x80200000, split, pad_to=0x500)
    run_exec("exec-seek-forward-debug", 0x80200000, split, {"debug": True}, pad_to=0x500)
    run_exec("exec-back-disk", 0x80200000, back, pad_to=0x600)
    run_exec("exec-back-net", 0x80200000, back, {"net": True}, pad_to=0x600)
    run_exec("exec-back-net-debug", 0x80200000, back, {"net": True, "debug": True, "verbose": True}, pad_to=0x600)
    run_exec("exec-back-net-open-fail", 0x80200000, back, {"net": True, "open_fail": 3}, pad_to=0x600)
    run_exec("exec-no-iob", 0x80200000, back, {"valid_fd": [], "net": True}, pad_to=0x600)
    run_exec("exec-register-fail", 0x80200000, two, {"register": 0x10})
    run_exec("exec-overlap-order", 0x80200000, [seg(0x80210000, data_seg, 0x180), seg(0x80200000, text_seg, 0x200)])
    run_exec("exec-bss-large", 0x80200000, [seg(0x80200000, data_seg, 0x2000)], {"verbose": True})
    run_exec("exec-malloc-fail", 0x80200000, two, {"malloc_fail_after": 0})
    run_exec("exec-wrong-type", 0x80200000, two, etype=3)
    run_exec("exec-type-none", 0x80200000, two, etype=0)
    scenario("exec-short-header", exec_image(0, [], phnum=0)[:0x20], {}, [])
    scenario("exec-header-read-error", exec_image(0, [], phnum=0), {"read_fail": (1, 5)}, [])
    scenario("exec-debug-header-error", exec_image(0, [], phnum=0)[:0x30], {"debug": True}, [])

    # relocatable objects
    def run_rel(name, rels_text, rels_data, rela, opts=None, **kw):
        rr = random.Random(zlib.crc32(name.split("-")[0].encode() + (name.split("-")[1][:4].encode() if "type" in name else name.encode())))
        img = rel_image(rr, rels_text, rels_data, rela, **kw)
        scenario(name, img, opts or {}, [(DESC_END - 0x200, 0x200)])

    for rela in (False, True):
        tag = "rela" if rela else "rel"
        run_rel("%s-empty" % tag, [], [], rela)
        run_rel("%s-empty-debug" % tag, [], [], rela, {"debug": True, "verbose": True})
        for t in (range(0, 0x27) if not rela else [0, 1, 2, 4, 5, 6, 7, 9, 10, 12, 18, 19]):
            r1 = [rel(0x10, 2, t, addend=0x1234 if rela else None), rel(0x14, 4, 6, addend=0x20 if rela else None)]
            run_rel("%s-type-%02x" % (tag, t), r1, [], rela)
    for seed in range(24):
        rela = bool(seed & 1)
        r = random.Random(seed)
        a = reloc_set(r, r.randrange(1, 9), rela)
        b = reloc_set(r, r.randrange(0, 5), rela, offmax=0x1C)
        tag = "rela" if rela else "rel"
        run_rel("%s-fuzz-%d" % (tag, seed), a, b, rela, {"debug": bool(seed % 7 == 0)}, entry=0 if seed % 3 else 0x40,
                names=("__start",) if seed % 4 else ("foo", "start"))
    run_rel("rel-sym-out-of-range", [rel(0x10, 40, 2)], [], False)
    run_rel("rel-common", [rel(0x10, 7, 2)], [], False, bad="common")
    run_rel("rel-scommon", [rel(0x10, 7, 2)], [], False, bad="scommon")
    run_rel("rel-offset-out-of-section", [rel(0x100, 2, 2)], [], False)
    run_rel("rel-offset-on-end", [rel(0x40, 2, 2)], [], False)
    run_rel("rel-chain", [rel(0x10, 3, 1), rel(0x10, 3, 2), rel(0x10, 3, 6)], [], False)
    run_rel("rel-hi-lo", [rel(0x10, 2, 5), rel(0x14, 2, 6)], [], False)
    run_rel("rel-hi-no-lo", [rel(0x10, 2, 5)], [], False)
    run_rel("rel-jump", [rel(0x10, 2, 4), rel(0x20, 3, 4)], [], False)
    run_rel("rel-loaded-tables", [rel(0x10, 2, 2), rel(0x14, 3, 2)], [rel(0x4, 2, 2)], False, loaded_tables=True)
    run_rel("rel-three-op", [rel(0x10, 2, 2, 3, 6, 5)], [], False)
    run_rel("rel-three-op-add", [rel(0x10, 2, 2, 3, 0, 2)], [], False)
    run_rel("rel-three-op-chain", [rel(0x10, 2, 2, 3, 2, 2), rel(0x10, 2, 2, 0, 0, 2)], [], False)
    run_rel("rel-entry-nonzero", [rel(0x10, 2, 2)], [], False, entry=0x40)
    run_rel("rel-entry-carry", [rel(0x10, 2, 2)], [], False, entry=0xFFFFFFFFFFFFFFF0)
    run_rel("rel-entry-no-start", [rel(0x10, 2, 2)], [], False, names=("foo",))
    run_rel("rel-entry-startsc", [rel(0x10, 2, 2)], [], False, names=("startsc",))
    run_rel("rel-entry-start", [rel(0x10, 2, 2)], [], False, names=("x", "start"))
    for tag, second in (("file", "file"), ("loaded", "loaded")):
        run_rel("rel-two-tables-%s" % tag, [rel(0x10, 2, 2), rel(0x14, 3, 2)], [rel(0x4, 2, 2), rel(0x8, 5, 2)], False,
                second=second, names=("foo",))
        run_rel("rel-two-tables-%s-loaded-first" % tag, [rel(0x10, 2, 2)], [rel(0x4, 2, 2)], False, second=second,
                loaded_tables=True)
        run_rel("rela-two-tables-%s" % tag, [rel(0x10, 2, 2, addend=3)], [rel(0x4, 2, 2, addend=4)], True, second=second)
    for n in range(4, 14):
        run_rel("rel-two-tables-error-%d" % n, [rel(0x10, 2, 2)], [rel(0x4, 2, 2)], False, {"read_fail": (n, 5)},
                second="file")
    for n in range(8, 14):
        run_rel("rel-two-tables-loaded-error-%d" % n, [rel(0x10, 2, 2)], [rel(0x4, 2, 2)], False, {"read_fail": (n, 5)},
                second="loaded")
    run_rel("rel-two-tables-loaded-reloc-fail", [rel(0x10, 2, 2)], [rel(0x4, 40, 2)], False, second="loaded")
    run_rel("rel-two-tables-file-reloc-fail", [rel(0x10, 2, 2)], [rel(0x4, 40, 2)], False, second="file")
    run_rel("rel-entry-uncached", [rel(0x10, 2, 2)], [], False, entry=0x9000000000000040)
    for which in ("sym", "str"):
        run_rel("rel-loaded-%s-only" % which, [rel(0x10, 2, 2), rel(0x14, 3, 2)], [rel(0x4, 2, 2)], False, loaded_tables=which)
        run_rel("rel-loaded-%s-only-fail" % which, [rel(0x10, 2, 2), rel(0x14, 40, 2)], [], False, loaded_tables=which)
        for n in (5, 6, 7, 8):
            run_rel("rel-loaded-%s-only-error-%d" % (which, n), [rel(0x10, 2, 2)], [rel(0x4, 2, 2)], False,
                    {"read_fail": (n, 5)}, loaded_tables=which)
    run_rel("rel-sym-edge", [rel(0x10, 7, 2)], [], False)
    run_rel("rel-sym-last", [rel(0x10, 6, 2)], [], False)
    for seed in range(12):
        r = random.Random(1000 + seed)
        rela = bool(seed & 1)
        chain = [rel(0x10, r.randrange(1, 7), t, 0, 0, 0, addend=r.randrange(0, 0x100) if rela else None)
                 for t in r.sample(WORKING, 4)]
        run_rel("%s-same-offset-%d" % ("rela" if rela else "rel", seed), chain, [], rela)
    run_rel("rel-loaded-tables-fail", [rel(0x10, 2, 2), rel(0x14, 40, 2)], [], False, loaded_tables=True)
    run_rel("rel-tables-fail", [rel(0x10, 2, 2), rel(0x14, 40, 2)], [], False)
    run_rel("rel-three-op-bad-ssym", [rel(0x10, 2, 2, 1, 6, 5)], [], False)
    run_rel("rel-with-segments", [], [], False, entry=0)
    run_rel("rel-no-memory", [rel(0x10, 2, 2)], [], False, {"desc": False})
    run_rel("rel-no-fit", [rel(0x10, 2, 2)], [], False, {"fits": [0]})
    run_rel("rel-malloc-sections", [], [], False, {"malloc_fail_after": 0})
    run_rel("rel-malloc-shdrs", [], [], False, {"malloc_fail_after": 1})
    run_rel("rel-malloc-reloc", [rel(0x10, 2, 2)], [], False, {"malloc_fail_after": 2})
    run_rel("rel-malloc-strtab", [rel(0x10, 2, 2)], [], False, {"malloc_fail_after": 3})
    run_rel("rel-malloc-symtab", [rel(0x10, 2, 2)], [], False, {"malloc_fail_after": 4})
    for n in range(1, 12):
        run_rel("rel-read-error-%d" % n, [rel(0x10, 2, 2)], [rel(0x4, 2, 2)], False, {"read_fail": (n, 5), "debug": n == 5})
    run_rel("rel-short-read", [rel(0x10, 2, 2)], [], False, {"short_read": (3, 4)})
    run_rel("rel-register-fail", [rel(0x10, 2, 2)], [], False, {"register": 0x10})
    run_rel("rel-debug-verbose", [rel(0x10, 2, 2), rel(0x14, 3, 4)], [rel(0x4, 2, 2)], False, {"debug": True, "verbose": True})
    run_rel("rela-debug-verbose", [rel(0x10, 2, 2, addend=1), rel(0x14, 3, 4, addend=2)], [rel(0x4, 2, 2, addend=3)], True,
            {"debug": True, "verbose": True})
    img = rel_image(random.Random(1), [], [], False)
    # a relocatable file with a program header table
    scenario("rel-phdrs", img[:0x38] + be("H", 1) + img[0x3A:], {}, [(DESC_END - 0x200, 0x200)])


vectors()
main()
if EXECUTED:
    missing = [a for a in range(0x81032E00, 0x81035818, 4) if a not in EXECUTED]
    print("never executed: %d of %d words" % (len(missing), (0x81035818 - 0x81032E00) // 4), file=sys.stderr)
    for a in missing:
        print("  %#x" % a, file=sys.stderr)
