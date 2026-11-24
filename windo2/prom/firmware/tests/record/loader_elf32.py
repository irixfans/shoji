"""Record SGI's 32-bit ELF loader (0x8102d308) loading synthetic ELF32 files under Unicorn, with the
firmware around it scripted, and write loader_elf32_stock.txt for the Rust host test.

    tools/re-run --workspace DIR python3 rec/loader_elf32.py

DIR/rec holds this script, uc.py and fw418.flat; the container sees DIR as /work. The stand-ins log
the way loader_elf32/sim.rs does, so both runs compare line by line. The libc routines the loader
uses (memmove, memset, strcmp, the 64-bit shift) run as they are in the segment.
"""
import random
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

IMG = open("/work/rec/fw418.flat", "rb").read()
OUT = "/work/loader_elf32_stock.txt"

LOAD_ELF32 = 0x8102D308
FN = dict(open=0x8100E900, read=0x8100ECC0, close=0x8100F0B8, seek=0x8100F180, entry=0x81017148, printf=0x810442DC,
          malloc=0x8103B734, free=0x8103B75C, top=0x8103F830, fits=0x8103F8B4, overlap=0x81039980,
          setenv=0x81040810, putchar=0x810439D4, flush=0x81004D18, report=0x81015E2C, list_init=0x81014DE0)
STATE = dict(filepos=0x8106F8C0, found=0x8106F8C4, entry_value=0x8106F8C8, entry_section=0x8106F8CC,
             exec_seen=0x8106F8D0, exec_high=0x8106F8D8, exec_low=0x8106F8DC, load_table=0x81071860,
             addend=0x8106F8F8, symbols=0x8106F8FC, local=0x8106F904, reloc_address=0x8106F908)
FIELD = 0x8106F8E0
DEBUG, VERBOSE = 0x810720D0, 0x810720D4

PATH, HDR, ENTRY_OUT, DESCRIPTOR, ENTRY_TABLE = 0x81A50000, 0x81A51000, 0x81A51100, 0x81A52000, 0x81A53000
HEAP = 0x81400000
FD = 4
TFTP, OTHER_DRIVER = 0x81029CD8, 0x81020000
PATH_TEXT = b"boot()unix\0"


def u(a):
    return a & 0xFFFFFFFF


def hexs(b):
    return bytes(b).hex()


def render(fmt, arg, first):
    """The text of a format with `%d`, `%x` and `%llx`; arg(slot) is a word of the o32 argument slots."""
    out, slot, i = b"", first, 0
    while fmt[i]:
        if fmt[i] != 0x25:
            out += bytes([fmt[i]])
            i += 1
            continue
        i += 1
        long = fmt[i] == ord("l")
        while fmt[i] == ord("l"):
            i += 1
        c = chr(fmt[i])
        if c == "d":
            v = arg(slot)
            out += str(v - (1 << 32) if v & 0x80000000 else v).encode()
            slot += 1
        elif c == "x" and not long:
            out += ("%x" % arg(slot)).encode()
            slot += 1
        elif c == "x":
            slot += slot & 1
            out += ("%x" % (arg(slot) << 32 | arg(slot + 1))).encode()
            slot += 2
        else:
            raise SystemExit("format %r" % fmt)
        i += 1
    return out


class Run:
    """One scenario: the firmware image with the stand-ins in place, and the state they script."""

    def __init__(self, cfg):
        self.fw = Fw(0x81000000, IMG)
        self.mu = self.fw.mu
        self.cfg = cfg
        self.log = []
        self.heap = HEAP
        self.allocs = 0
        self.fail_after = None
        self.reads = self.seeks = 0
        self.fds = []
        self.next_fd = FD + 1
        self.file = b""
        for name, addr in FN.items():
            self.fw.w32(addr, 0x03E00008)          # jr ra
            self.fw.w32(addr + 4, 0)               # nop
            self.mu.hook_add(UC_HOOK_CODE, getattr(self, "h_" + name), begin=se(addr), end=se(addr))
        self.fw.w32(DEBUG, cfg.get("debug", 0))
        self.fw.w32(VERBOSE, cfg.get("verbose", 0))

    # memory and registers
    def rd(self, a, n):
        return bytes(self.mu.mem_read(a & 0x1FFFFFFF, n))

    def rw(self, a):
        return struct.unpack(">I", self.rd(a, 4))[0]

    def cstr(self, a):
        out = b""
        while self.rd(a + len(out), 1) != b"\0":
            out += self.rd(a + len(out), 1)
        return out

    def reg(self, n):
        return u(self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)))

    def ret(self, v):
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(u(v)))

    def arg(self, slot):
        return self.reg(4 + slot) if slot < 4 else self.rw(self.reg(29) + 4 * slot)

    def say(self, s):
        self.log.append(s)

    # stand-ins
    def h_printf(self, uc, addr, size, user):
        self.say("printf " + hexs(render(self.cstr(self.reg(4)) + b"\0", self.arg, 1)))

    def h_report(self, uc, addr, size, user):
        self.say("report %s %s" % (hexs(self.cstr(self.reg(4))), hexs(render(self.cstr(self.reg(5)) + b"\0", self.arg, 2))))

    def h_putchar(self, uc, addr, size, user):
        self.say("putchar 0x%x" % self.reg(4))

    def h_flush(self, uc, addr, size, user):
        self.say("flush")

    def h_list_init(self, uc, addr, size, user):
        rc = self.cfg.get("list_rc", 0)
        self.say("list 0x%x 0x%x -> %d" % (self.reg(4), self.reg(5), rc))
        self.ret(rc)

    def h_setenv(self, uc, addr, size, user):
        assert self.cstr(self.reg(4)) == b"kernname"
        self.say("kernname " + hexs(self.cstr(self.reg(5))))

    def h_malloc(self, uc, addr, size, user):
        n = self.reg(4)
        self.allocs += 1
        a = self.heap
        if self.fail_after is not None and self.allocs > self.fail_after:
            a = 0
        else:
            self.heap += (n + 7) & ~7
        self.say("malloc 0x%x -> 0x%x" % (n, a))
        self.ret(a)

    def h_free(self, uc, addr, size, user):
        self.say("free_dma 0x%x" % self.reg(4))

    def h_entry(self, uc, addr, size, user):
        fd = self.reg(4)
        if self.cfg.get("bad_fd") or fd not in [f for f, _ in self.fds]:
            self.ret(0)
            return
        e = ENTRY_TABLE + 0x80 * fd
        self.fw.w32(e + 0x58, TFTP if self.cfg.get("tftp") else OTHER_DRIVER)
        self.ret(e)

    def h_open(self, uc, addr, size, user):
        path, mode, out = self.reg(4), self.reg(5), self.reg(6)
        if self.cfg.get("open_rc"):
            rc, fd = self.cfg["open_rc"], 0xFFFFFFFF
        else:
            rc, fd = 0, self.next_fd
            self.next_fd += 1
            self.fds.append([fd, 0])
        self.fw.w32(out, fd)
        self.say("open %s %d -> %d 0x%x" % (hexs(self.cstr(path)), mode, rc, fd))
        self.ret(rc)

    def h_close(self, uc, addr, size, user):
        fd = self.reg(4)
        self.fds = [f for f in self.fds if f[0] != fd]
        self.say("close 0x%x" % fd)

    def h_seek(self, uc, addr, size, user):
        fd, p = self.reg(4), self.reg(5)
        hi, lo = self.rw(p), self.rw(p + 4)
        self.seeks += 1
        rc = dict(self.cfg.get("seek_fail", [])).get(self.seeks)
        f = next((f for f in self.fds if f[0] == fd), None)
        if rc is None:
            if f is None:
                rc = 4
            else:
                f[1], rc = lo, 0
        self.say("seek 0x%x 0x%x 0x%x -> %d" % (fd, hi, lo, rc))
        self.ret(rc)

    def h_read(self, uc, addr, size, user):
        fd, buf, count, out = self.reg(4), self.reg(5), self.reg(6), self.reg(7)
        self.reads += 1
        f = next((f for f in self.fds if f[0] == fd), None)
        fail = dict(self.cfg.get("read_fail", [])).get(self.reads)
        data = None
        if f is None:
            rc = 4
        elif fail is not None:
            rc, data = fail, b""
        else:
            rc = 0
            data = self.file[f[1]:f[1] + count]
            short = dict(self.cfg.get("short", [])).get(self.reads)
            if short is not None:
                data = data[:short]
            f[1] += len(data)
        if data is not None:
            self.fw.wb(buf, data)
            self.fw.w32(out, len(data))
        self.say("read 0x%x 0x%x -> %d%s" % (fd, count, rc, " 0x%x" % len(data) if rc == 0 else ""))
        self.ret(rc)

    def h_top(self, uc, addr, size, user):
        top = self.cfg.get("top", (0x300, 0x100))
        a = 0
        if top:
            self.fw.w32(DESCRIPTOR, 3)
            self.fw.w32(DESCRIPTOR + 4, top[0])
            self.fw.w32(DESCRIPTOR + 8, top[1])
            a = DESCRIPTOR
        self.say("top -> 0x%x" % a)
        self.ret(a)

    def h_fits(self, uc, addr, size, user):
        a, n = self.reg(4), self.reg(5)
        lo, hi = self.cfg.get("fits", (0, 0xFFFFFFFF))
        ok = int(a >= lo and a + n <= hi)
        self.say("fits 0x%x 0x%x -> %d" % (a, n, ok))
        self.ret(ok)

    def h_overlap(self, uc, addr, size, user):
        a, n = self.reg(4), self.reg(5)
        hit = int(any(a < hi and a + n > lo for lo, hi in self.cfg.get("reserved", [])))
        self.say("overlap 0x%x 0x%x -> %d" % (a, n, hit))
        self.ret(hit)

    # one call of the loader
    def call(self, file, pre=(), mem=()):
        self.reads = self.seeks = 0
        self.fds = [[FD, 5]]
        self.next_fd = FD + 1
        self.file = file
        self.log = []
        self.fw.wb(STACK - 0x4000, bytes(0x4000))
        self.fw.wb(HDR, bytes(0x50))
        self.fw.wb(HDR, file[:5])
        self.fw.w32(ENTRY_OUT, 0xDEADBEEF)
        self.fw.wb(PATH, PATH_TEXT)
        for addr, n, b in pre:
            self.fw.wb(addr, bytes([b]) * n)
        for i, a in enumerate([PATH, FD, ENTRY_OUT, HDR]):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(a))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(LOAD_ELF32), se(SENTINEL), count=5000000)
        rc = self.reg(2)
        out = ["RET 0x%x" % rc] + ["LOG " + l for l in self.log]
        for a, n in [(HDR, 0x50), (ENTRY_OUT, 4)] + list(mem):
            out.append("MEM 0x%x %s" % (a, hexs(self.rd(a, n))))
        for name, addr in STATE.items():
            out.append("ST %s 0x%x" % (name, self.rw(addr)))
        out.append("ST field " + hexs(self.rd(FIELD, 16)))
        return out


# ELF files

def ehdr(etype=2, entry=0, phoff=0, shoff=0, phnum=0, shnum=0, machine=8, cls=1, data=2, phentsize=32, shentsize=40):
    ident = b"\x7fELF" + bytes([cls, data, 1]) + bytes(9)
    fmt = ">" if data == 2 else "<"
    return ident + struct.pack(fmt + "HHIIIIIHHHHHH", etype, machine, 1, entry, phoff, shoff, 0, 0x34, phentsize, phnum,
                               shentsize, shnum, 0)


def phdr(ptype, offset, vaddr, filesz, memsz, flags=5, align=0x1000):
    return struct.pack(">8I", ptype, offset, vaddr, vaddr, filesz, memsz, flags, align)


def exec_file(segments, entry=0x80300040, **kw):
    """segments: (vaddr, data, memsz, offset or None, type[, file size]); the segment at offset 0 holds the
    file's headers too. The data goes where the offset says, after the program header table when None."""
    n = len(segments)
    table = 0x34 + 32 * n
    body, rows = bytearray(), []
    for seg in segments:
        vaddr, data, memsz, offset, ptype = seg[:5]
        if offset == 0:
            body[0:len(data)] = data
            rows.append((ptype, 0, vaddr, seg[5] if len(seg) > 5 else table + len(data), memsz))
            continue
        off = (table + len(body) + 3) & ~3 if offset is None else offset
        body.extend(bytes(max(0, off - table - len(body))))
        body[off - table:off - table + len(data)] = data
        rows.append((ptype, off, vaddr, len(data), memsz))
    ph = b"".join(phdr(*r) for r in rows)
    return ehdr(entry=entry, phoff=0x34, phnum=n, **kw) + ph + bytes(body)


def rel_file(secs, entry=0, **kw):
    """secs: dicts with name, type, flags, align, data (or size for NOBITS), link, info, entsize."""
    body, offs, pos = b"", [], 0x34
    for s in secs:
        s.setdefault("link", 0), s.setdefault("info", 0), s.setdefault("entsize", 0), s.setdefault("align", 4)
        pad = (-pos) % 4
        body += bytes(pad)
        pos += pad
        offs.append(pos)
        if s["type"] != 8:
            body += s["data"]
            pos += len(s["data"])
    pad = (-pos) % 4
    body += bytes(pad)
    pos += pad
    shoff = pos
    table = b""
    for s, off in zip(secs, offs):
        size = s["size"] if s["type"] == 8 else len(s["data"])
        table += struct.pack(">10I", 0, s["type"], s["flags"], 0, off, size, s["link"], s["info"], s["align"], s["entsize"])
    return ehdr(etype=1, entry=entry, shoff=shoff, shnum=len(secs), **kw) + body + table


def symtab(names, syms):
    """syms: (name, value, info, shndx); returns (symtab bytes, strtab bytes); symbol 0 is the null symbol."""
    strs, offs = b"\0", {}
    for n in names:
        offs[n] = len(strs)
        strs += n.encode() + b"\0"
    data = bytes(16)
    for name, value, info, shndx in syms:
        data += struct.pack(">IIIBBH", offs.get(name, 0), value, 0, info, 0, shndx)
    return data, strs


def rels(entries, rela):
    out = b""
    for e in entries:
        off, sym, ty = e[:3]
        out += struct.pack(">II", off, sym << 8 | ty) + (struct.pack(">i", e[3]) if rela else b"")
    return out


def reloc_file(entries, rela=False, text=None, symbols=None, extra=None, entry=0, order="std", flags_data=3,
               symflags=0, strflags=0, text_flags=6, **kw):
    """A text section of 0x40 bytes and data of 0x20, bss 0x10, symbols, strings and one relocation section."""
    rnd = random.Random(7)
    text = text if text is not None else bytes(rnd.randrange(256) for _ in range(0x40))
    syms = symbols or [("start", 0x10, 0x12, 1), ("dat", 0x14, 0x11, 2)]
    stab, strt = symtab([s[0] for s in syms], syms)
    secs = [
        dict(name=".null", type=0, flags=0, data=b"", align=0),
        dict(name=".text", type=1, flags=text_flags, data=text, align=4),
        dict(name=".data", type=1, flags=flags_data, data=bytes(range(0x20)), align=8),
        dict(name=".bss", type=8, flags=3, size=0x10, align=16),
    ]
    if order == "std":
        secs += [dict(name=".symtab", type=1 if symflags else 2, flags=symflags, data=stab, link=5, entsize=16),
                 dict(name=".strtab", type=1 if strflags else 3, flags=strflags, data=strt),
                 dict(name=".rel.text", type=4 if rela else 9, flags=0, data=rels(entries, rela), link=4, info=1,
                      entsize=12 if rela else 8)]
    for s in extra or []:
        secs.append(s)
    return rel_file(secs, entry=entry, **kw)


TOP = (0x300, 0x100)
FITS = (0x300000, 0x400000)


def scen(name, calls, **cfg):
    return dict(name=name, calls=calls, cfg=cfg)


def main():
    scenarios = []
    seg = lambda v, n, fill=0x11: (v, bytes([fill + i for i in range(n)]), n, None, 1)
    S = scenarios.append
    EX = dict(fits=FITS)
    # executables
    hdr_seg = (0x80300000, bytes(range(0x40)), 0x80, 0, 1)
    S(scen("exec_header_in_segment", [(exec_file([hdr_seg], entry=0x80300040), dict(mem=[(0x80300000, 0xC0)],
           pre=[(0x80300000, 0x100, 0xAA)]))], **EX))
    two = [seg(0x80310000, 0x40), (0x80320000, bytes(range(0x20, 0x40)), 0x60, None, 1)]
    S(scen("exec_two_segments_bss", [(exec_file(two), dict(mem=[(0x80310000, 0x40), (0x80320000, 0x60)],
           pre=[(0x80310000, 0x40, 0xAA), (0x80320000, 0x80, 0xAA)]))], **EX))
    note = [seg(0x80310000, 0x40), (0x80330000, bytes(8), 8, None, 4), seg(0x80320000, 0x10, 0x55)]
    S(scen("exec_skips_other_types", [(exec_file(note), dict(mem=[(0x80310000, 0x40), (0x80320000, 0x10)]))], **EX))
    zero = [(0x80310000, b"", 0, None, 1), seg(0x80320000, 0x20)]
    S(scen("exec_zero_size_segment", [(exec_file(zero), dict(mem=[(0x80320000, 0x20)]))], **EX))
    S(scen("exec_verbose_debug", [(exec_file(two), dict(mem=[(0x80320000, 0x60)], pre=[(0x80320000, 0x80, 0xAA)]))],
           debug=1, verbose=1, **EX))
    S(scen("exec_verbose_header_segment", [(exec_file([hdr_seg, (0x80340000, bytes(16), 0x30, None, 1)]),
           dict(mem=[(0x80300000, 0x80)]))], debug=1, verbose=1, **EX))
    S(scen("exec_no_segments", [(exec_file([]), dict())], **EX))
    S(scen("exec_no_fit", [(exec_file(two), dict())], fits=(0x300000, 0x315000)))
    S(scen("exec_overlaps_loaded", [(exec_file(two), dict())], reserved=[(0x320000, 0x321000)], **EX))
    S(scen("exec_phdr_read_error", [(exec_file(two), dict())], read_fail=[(2, 8)], **EX))
    S(scen("exec_segment_read_error", [(exec_file(two), dict())], read_fail=[(3, 8)], **EX))
    S(scen("exec_segment_short", [(exec_file(two), dict())], short=[(3, 0x10)], **EX))
    S(scen("exec_truncated_file", [(exec_file(two)[:0x90], dict())], **EX))
    S(scen("exec_header_read_error", [(exec_file(two), dict())], read_fail=[(1, 8)], **EX))
    S(scen("exec_header_short", [(exec_file(two)[:0x20], dict())], **EX))
    S(scen("exec_seek_error", [(exec_file([(0x80310000, bytes(0x40), 0x40, 0x200, 1)]), dict())], seek_fail=[(1, 8)], **EX))
    back = [(0x80310000, bytes(range(0x40)), 0x40, 0x180, 1), (0x80320000, bytes(range(0x40, 0x60)), 0x20, 0x100, 1)]
    S(scen("exec_tftp_backward", [(exec_file(back), dict(mem=[(0x80310000, 0x40), (0x80320000, 0x20)]))], tftp=1,
           debug=1, **EX))
    S(scen("exec_tftp_reopen_fails", [(exec_file(back), dict())], tftp=1, open_rc=5, **EX))
    S(scen("exec_file_backward_seeks", [(exec_file(back), dict(mem=[(0x80310000, 0x40), (0x80320000, 0x20)]))], **EX))
    S(scen("exec_bad_descriptor", [(exec_file(two), dict())], bad_fd=1, **EX))
    S(scen("exec_no_memory_for_headers", [(exec_file(two), dict())], malloc_after=0, **EX))
    for etype in (0, 3, 0xFFFF):
        S(scen("exec_type_%d" % etype, [(ehdr(etype=etype, phoff=0x34, phnum=2) + bytes(0x80), dict())], **EX))
    S(scen("exec_little_endian_file", [(exec_file(two, data=1), dict())], **EX))
    S(scen("exec_class_64_header", [(exec_file(two, cls=2), dict(mem=[(0x80310000, 0x40)]))], **EX))
    S(scen("exec_other_machine", [(exec_file(two, machine=3), dict(mem=[(0x80310000, 0x40)]))], **EX))
    S(scen("exec_list_init_fails", [(exec_file(two), dict())], list_rc=16, **EX))
    small = (0x80300000, bytes(range(0x10)), 0x40, 0, 1, 0x10)
    S(scen("exec_header_segment_shorter_than_header", [(exec_file([small]), dict(mem=[(0x80300000, 0x60)],
           pre=[(0x80300000, 0x60, 0xAA)]))], **EX))
    mid = (0x80300000, bytes(range(0x10)), 0x40, 0, 1, 0x34 + 0x10)
    S(scen("exec_header_segment_partial_table", [(exec_file([mid, seg(0x80310000, 0x20)]), dict(mem=[(0x80300000, 0x80)],
           pre=[(0x80300000, 0x80, 0xAA)]))], **EX))
    S(scen("exec_two_loads_in_a_row", [(exec_file(two), dict(mem=[(0x80310000, 0x40)])),
                                      (exec_file([seg(0x80330000, 0x30)]), dict(mem=[(0x80330000, 0x30)]))], **EX))
    S(scen("exec_unaligned_vaddr_masked", [(exec_file([seg(0xA0310000, 0x30)]), dict(mem=[(0x80310000, 0x30)]))], **EX))

    # relocatable files: one relocation at a time
    rnd = random.Random(11)
    base_text = bytes(rnd.randrange(256) for _ in range(0x40))
    win = lambda n=0x90: [(0x400000 - n, n)]
    S(scen("rel_basic_rel", [(reloc_file([(0x00, 2, 2), (0x08, 1, 4), (0x10, 1, 5), (0x14, 1, 6)], text=base_text, entry=0),
                              dict(mem=win(), pre=[(0x3FFF70, 0x90, 0xAA)]))], top=TOP, fits=FITS))
    S(scen("rel_basic_rela", [(reloc_file([(0x00, 2, 2, 0x100), (0x08, 1, 4, 8), (0x10, 1, 5, 0x20), (0x14, 1, 6, 0x24)],
           rela=True, text=base_text), dict(mem=win(), pre=[(0x3FFF70, 0x90, 0xAA)]))], top=TOP, fits=FITS))
    S(scen("rel_verbose_debug", [(reloc_file([(0x00, 2, 2), (0x14, 1, 6)], text=base_text),
           dict(mem=win(), pre=[(0x3FFF70, 0x90, 0xAA)]))], top=TOP, fits=FITS, debug=1, verbose=1))
    S(scen("rel_entry_in_header", [(reloc_file([(0x00, 2, 2)], text=base_text, entry=0x20), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_no_entry_symbol", [(reloc_file([(0x00, 2, 2)], text=base_text, symbols=[("dat", 0x14, 0x11, 2)]), dict(mem=win()))],
           top=TOP, fits=FITS))
    for nm in ("__start", "startsc"):
        S(scen("rel_entry_symbol_" + nm.strip("_"), [(reloc_file([(0x00, 2, 2)], text=base_text,
           symbols=[("dat", 0x14, 0x11, 2), (nm, 0x24, 0x12, 1)]), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_no_alloc_sections", [(rel_file([dict(name=".null", type=0, flags=0, data=b"", align=0),
           dict(name=".c", type=3, flags=0, data=b"abc")], entry=0), dict())], top=TOP, fits=FITS))
    S(scen("rel_program_headers_in_object", [(reloc_file([(0, 2, 2)], phnum=1, phoff=0x34), dict())], top=TOP, fits=FITS))
    S(scen("rel_program_headers_twice_double_free", [(reloc_file([(0, 2, 2)], text=base_text), dict(mem=win())),
           (reloc_file([(0, 2, 2)], phnum=1, phoff=0x34), dict())], top=TOP, fits=FITS))
    S(scen("rel_no_free_descriptor", [(reloc_file([(0, 2, 2)]), dict())], top=None, fits=FITS))
    S(scen("rel_image_does_not_fit", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=(0x300000, 0x3FFF00)))
    S(scen("rel_no_memory_for_tables", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, malloc_after=0))
    S(scen("rel_no_memory_for_section_headers", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, malloc_after=1))
    S(scen("rel_section_headers_read_error", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, read_fail=[(2, 8)]))
    S(scen("rel_section_load_error", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, read_fail=[(3, 8)]))
    S(scen("rel_section_load_short", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, short=[(4, 4)]))
    S(scen("rel_reloc_data_no_memory", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, malloc_after=2))
    S(scen("rel_reloc_data_read_error", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, read_fail=[(5, 8)]))
    S(scen("rel_strtab_no_memory", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, malloc_after=3))
    S(scen("rel_strtab_read_error", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, read_fail=[(6, 8)]))
    S(scen("rel_symtab_no_memory", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, malloc_after=4))
    S(scen("rel_symtab_read_error", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, read_fail=[(7, 8)]))
    S(scen("rel_tftp_reverse_seeks", [(reloc_file([(0, 2, 2)], text=base_text), dict(mem=win()))], top=TOP, fits=FITS,
           tftp=1, debug=1))
    S(scen("rel_file_seeks_back", [(reloc_file([(0, 2, 2)], text=base_text), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_list_init_fails", [(reloc_file([(0, 2, 2)]), dict())], top=TOP, fits=FITS, list_rc=16))
    S(scen("rel_symbols_and_strings_placed", [(reloc_file([(0x00, 2, 2), (0x14, 1, 6)], text=base_text, symflags=2,
           strflags=2), dict(mem=win(0x140)))], top=TOP, fits=FITS))
    S(scen("rel_align_zero", [(rel_file([dict(name=".null", type=0, flags=0, data=b"", align=0),
           dict(name=".text", type=1, flags=6, data=bytes(range(16)), align=0)], entry=0), dict(mem=[(0, 0x20), (0x3FFF00, 0x100)]))],
           top=TOP, fits=(0, 0x400000)))
    # text at address 0 (alignment 0), where 16-bit and absolute relocations of small values fit
    def zero_based(rela, entries):
        ents = [e + (0x24,) if rela else e for e in entries]
        stab, strt = symtab(["a", "b", "c", "d"], [("a", 0x20, 0x12, 1), ("b", 0x1f00, 0x11, 1), ("c", 0x70000000, 0x12, 1), ("d", 0xfff0, 0x11, 1)])
        txt = struct.pack(">16I", *[(i + 1) * 4 for i in range(16)])
        return rel_file([dict(name=".null", type=0, flags=0, data=b"", align=0),
                         dict(name=".text", type=1, flags=7, data=txt, align=0),
                         dict(name=".symtab", type=2, flags=0, data=stab, link=3, entsize=16),
                         dict(name=".strtab", type=3, flags=0, data=strt),
                         dict(name=".rel.text", type=4 if rela else 9, flags=0, data=rels(ents, rela), link=2, info=1,
                              entsize=12 if rela else 8)])
    zero_mem = [(0, 0x40)]
    for rela in (False, True):
        form = "rela" if rela else "rel"
        S(scen("%s_zero_based_types" % form, [(zero_based(rela, [(0x00, 1, 1), (0x04, 2, 1), (0x08, 1, 2), (0x0c, 1, 4),
               (0x10, 1, 5), (0x14, 1, 6), (0x18, 2, 18), (0x20, 1, 24), (0x28, 1, 28), (0x2c, 2, 29), (0x30, 1, 32)]),
               dict(mem=zero_mem))], top=TOP, fits=(0, 0x400000)))
        S(scen("%s_zero_based_jump_far" % form, [(zero_based(rela, [(0x00, 3, 4)]), dict(mem=zero_mem))], top=TOP,
               fits=(0, 0x400000)))
        S(scen("%s_zero_based_overflow" % form, [(zero_based(rela, [(0x00, 2, 1), (0x04, 4, 1)]), dict(mem=zero_mem))],
               top=TOP, fits=(0, 0x400000)))
    S(scen("rel_exec_flag_first_section", [(reloc_file([(0, 2, 2)], text=base_text, text_flags=3, flags_data=7), dict())],
           top=TOP, fits=FITS))

    # relocation types, REL and RELA, one entry each
    for rela in (False, True):
        form = "rela" if rela else "rel"
        for ty in range(0, 0x30):
            for sym, info in ((1, 0x12),):
                ent = [(0x08, sym, ty, 0x1234)] if rela else [(0x08, sym, ty)]
                syms = [("start", 0x10, info, 1), ("dat", 0x14, 0x11, 2)]
                S(scen("%s_type_%d" % (form, ty), [(reloc_file(ent, rela=rela, text=base_text, symbols=syms),
                       dict(mem=win()))], top=TOP, fits=FITS))
    # symbols of each kind and binding for the 32-bit and high-half types
    for rela in (False, True):
        form = "rela" if rela else "rel"
        for ty in (2, 5, 6, 9, 11, 12):
            for info in (0x00, 0x01, 0x02, 0x03, 0x10, 0x11, 0x12):
                ent = [(0x08, 1, ty, 0x40)] if rela else [(0x08, 1, ty)]
                syms = [("sym", 0x1c, info, 1), ("dat", 0x14, 0x11, 2)]
                if rela and ty in (9, 11, 12):
                    continue
                S(scen("%s_type_%d_symbol_%02x" % (form, ty, info), [(reloc_file(ent, rela=rela, text=base_text, symbols=syms),
                       dict(mem=win()))], top=TOP, fits=FITS))
    # a symbol in data, in bss, and an undefined one
    for shndx in (0, 2, 3, 4, 7, 0xFFF1):
        S(scen("rel_type_2_symbol_section_%d" % shndx, [(reloc_file([(0x08, 1, 2)], text=base_text,
               symbols=[("sym", 0x1c, 0x11, shndx)]), dict(mem=win()))], top=TOP, fits=FITS))
    # composite relocations: the next entry patches the same field
    for pair in ((2, 6), (5, 6), (6, 5), (2, 4), (24, 18), (28, 29), (18, 2), (5, 28), (6, 2)):
        for rela in (False, True):
            ent = [(0x08, 1, pair[0], 0x30)] + [(0x08, 2, pair[1], 0x50)] if rela else [(0x08, 1, pair[0]), (0x08, 2, pair[1])]
            S(scen("%s_composite_%d_%d" % ("rela" if rela else "rel", *pair), [(reloc_file(ent, rela=rela, text=base_text),
                   dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_composite_three", [(reloc_file([(0x08, 1, 2), (0x08, 2, 6), (0x08, 1, 5), (0x0c, 1, 2)], text=base_text),
           dict(mem=win()))], top=TOP, fits=FITS))
    # high and low halves
    S(scen("rel_hi_without_lo", [(reloc_file([(0x08, 1, 5)], text=base_text), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_hi_pairs_later_lo", [(reloc_file([(0x08, 1, 5), (0x10, 2, 6), (0x14, 1, 6), (0x18, 1, 5), (0x20, 1, 6)],
           text=base_text, symbols=[("start", 0x10, 0x12, 1), ("dat", 0x14, 0x11, 2)]), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_local_hi_without_lo", [(reloc_file([(0x08, 1, 9)], text=base_text, symbols=[("sec", 0x10, 0x03, 1)]),
           dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_local_hi_pairs", [(reloc_file([(0x08, 1, 9), (0x10, 1, 6)], text=base_text, symbols=[("sec", 0x10, 0x03, 1)]),
           dict(mem=win()))], top=TOP, fits=FITS))
    # overflow and range
    ov = bytes([0x7f, 0xf0]) + bytes(14)
    S(scen("rel_type_1_overflow", [(reloc_file([(0, 1, 1)], text=ov + base_text[16:], symbols=[("s", 0x20, 0x11, 1)]),
           dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_type_1_underflow", [(reloc_file([(0, 1, 1)], text=bytes([0x80, 0x00]) + base_text[2:], symbols=[("s", 0, 0x11, 1)]),
           dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_jump_leaves_region", [(reloc_file([(0, 1, 4)], symbols=[("s", 0x70000000, 0x12, 1)]), dict(mem=win()))],
           top=TOP, fits=FITS))
    S(scen("rel_symbol_index_out_of_range", [(reloc_file([(0, 7, 2)]), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_offset_beyond_section", [(reloc_file([(0x40, 1, 2)]), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_offset_last_word", [(reloc_file([(0x3c, 1, 2)], text=base_text), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_common_symbol", [(reloc_file([(0, 1, 2)], symbols=[("c", 4, 0x11, 0xFFF2)]), dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_small_common_symbol", [(reloc_file([(0, 1, 2)], symbols=[("c", 4, 0x11, 0xFF03)]), dict(mem=win()))], top=TOP,
           fits=FITS))
    S(scen("rel_flagged_symbol_section", [(reloc_file([(0, 1, 2)], symbols=[("c", 4, 0x11, 2)], flags_data=0x20000003),
           dict(mem=win()))], top=TOP, fits=FITS))
    S(scen("rel_type_past_table", [(reloc_file([(0, 1, 0x26)]), dict())], top=TOP, fits=FITS))
    S(scen("rel_entries_after_a_failure_skipped", [(reloc_file([(0, 1, 2), (4, 1, 7), (8, 1, 2)], text=base_text), dict(mem=win()))],
           top=TOP, fits=FITS))
    S(scen("rela_type_past_table", [(reloc_file([(0, 1, 0x30, 0)], rela=True), dict())], top=TOP, fits=FITS))
    # several relocation sections sharing and switching tables
    sym1, str1 = symtab(["start", "d"], [("start", 0x10, 0x12, 1), ("d", 0x14, 0x11, 2)])
    sym2, str2 = symtab(["x", "y"], [("x", 0x8, 0x12, 1), ("y", 0x4, 0x11, 2)])
    secs = lambda placed=False: [
        dict(name=".null", type=0, flags=0, data=b"", align=0),
        dict(name=".text", type=1, flags=6, data=base_text, align=4),
        dict(name=".data", type=1, flags=3, data=bytes(range(0x20)), align=8),
        dict(name=".symtab", type=1 if placed else 2, flags=2 if placed else 0, data=sym1, link=4, entsize=16),
        dict(name=".strtab", type=1 if placed else 3, flags=2 if placed else 0, data=str1),
        dict(name=".rel.text", type=9, flags=0, data=rels([(0, 1, 2), (8, 2, 2)], False), link=3, info=1, entsize=8),
        dict(name=".rel.data", type=9, flags=0, data=rels([(4, 1, 2)], False), link=3, info=2, entsize=8),
        dict(name=".symtab2", type=1 if placed else 2, flags=2 if placed else 0, data=sym2, link=8, entsize=16),
        dict(name=".strtab2", type=1 if placed else 3, flags=2 if placed else 0, data=str2),
        dict(name=".rel.text2", type=9, flags=0, data=rels([(0x20, 1, 2), (0x24, 2, 2)], False), link=7, info=1, entsize=8),
    ]
    S(scen("rel_two_sections_share_symbols_then_switch", [(rel_file(secs()), dict(mem=win(0x140)))], top=TOP, fits=FITS))
    S(scen("rel_switch_tables_verbose_debug", [(rel_file(secs()), dict(mem=win(0x140)))], top=TOP, fits=FITS, debug=1, verbose=1))
    S(scen("rel_two_sections_placed_tables", [(rel_file(secs(True)), dict(mem=win(0x1c0)))], top=TOP, fits=FITS))
    bad = secs(True)
    bad[9]["data"] = rels([(0x20, 1, 2), (0x24, 2, 5)], False)
    S(scen("rel_placed_tables_then_failure", [(rel_file(bad), dict(mem=win(0x1c0)))], top=TOP, fits=FITS))
    S(scen("rel_switch_failure_second_symtab", [(rel_file(secs()), dict())], top=TOP, fits=FITS, read_fail=[(11, 8)]))
    S(scen("rel_relocation_into_nobits", [(reloc_file([(0, 1, 2)], extra=[
           dict(name=".rel.bss", type=9, flags=0, data=rels([(0, 1, 2)], False), link=4, info=3, entsize=8)]), dict(mem=win()))],
           top=TOP, fits=FITS))
    S(scen("rel_relocation_into_unplaced", [(reloc_file([(0, 1, 2)], extra=[
           dict(name=".rel.rel", type=9, flags=0, data=rels([(0, 1, 2)], False), link=4, info=6, entsize=8)]), dict(mem=win()))],
           top=TOP, fits=FITS))

    out = ["# Recorded from the 4.18 firmware's 32-bit ELF loader under Unicorn: tools/re-run python3 rec/loader_elf32.py.",
           "# SCENARIO, CFG and FILE lines set up; CALL runs the loader; RET, LOG, MEM and ST lines are what stock did."]
    for sc in scenarios:
        run = Run(sc["cfg"])
        out.append("SCENARIO " + sc["name"])
        for key, val in sc["cfg"].items():
            if key in ("debug", "verbose"):
                out.append("CFG %s %d" % (key, val))
            elif key in ("fits", "top"):
                out.append("CFG %s %s" % (key, "none" if val is None else " ".join("0x%x" % v for v in val)))
            elif key == "reserved":
                out.extend("CFG reserved 0x%x 0x%x" % r for r in val)
            elif key in ("read_fail", "short", "seek_fail"):
                out.extend("CFG %s %d %d" % (key, n, v) for n, v in val)
            elif key == "malloc_after":
                out.append("CFG malloc_after %d" % val)
                run.fail_after = val
            else:
                out.append("CFG %s %d" % (key, val))
        for file, opts in sc["calls"]:
            out.append("FILE " + hexs(file))
            for addr, n, b in opts.get("pre", []):
                out.append("PRE 0x%x %d %d" % (addr, n, b))
            out.append("CALL")
            out.extend(run.call(file, opts.get("pre", []), opts.get("mem", [])))
    open(OUT, "w").write("\n".join(out) + "\n")
    print(len(scenarios), "scenarios", len(out), "lines")


main()
