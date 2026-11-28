"""Record SGI's relocatable-object loader (0x81022414) loading synthetic COFF objects under Unicorn, with the
firmware around it scripted, and write loader_reloc_stock.txt for the Rust host test.

    tools/re-run --workspace DIR python3 rec/loader_reloc.py

DIR/rec holds this script, uc.py and fw418.flat; the container sees DIR as /work. The stand-ins log the way
loader_reloc/sim.rs does, so both runs compare line by line. The library routines the loader uses (strcmp,
memset, memmove, byte swap, sign extension, setjmp and longjmp) run as they are in the segment.
"""
import random
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from unicorn import UC_HOOK_CODE
from uc import Fw, SENTINEL, STACK, se

IMG = open("/work/rec/fw418.flat", "rb").read()
OUT = "/work/loader_reloc_stock.txt"

LOAD = 0x81022414
ERROR_TEXT, STORAGE_CLASS, SECTION_TYPE = 0x8102272C, 0x810225C4, 0x81022850
FN = dict(printf=0x810442DC, flush=0x81004D18, seek=0x8100F180, read=0x8100ECC0, malloc=0x8103B734, free=0x8103B75C)
INDEX = 0x810623E0
OPPOSITE, VERBOSE = 0x81060D20, 0x810720D4

HDR, SECT, ERR_OUT, TEXT, DATA = 0x81A51000, 0x81A51100, 0x81A51F00, 0x81A60000, 0x81A70000
HEAP = 0x81400000
FD = 4


def u(a):
    return a & 0xFFFFFFFF


def hexs(b):
    return bytes(b).hex()


class Run:
    """One scenario: the firmware image with the stand-ins in place, and the state they script."""

    def __init__(self, cfg):
        self.fw = Fw(0x81000000, IMG)
        self.mu = self.fw.mu
        self.cfg = cfg
        self.log = []
        self.heap = HEAP
        self.allocs = 0
        self.fail_after = cfg.get("malloc_after")
        self.reads = self.seeks = self.pos = 0
        self.file = b""
        for name, addr in FN.items():
            self.fw.w32(addr, 0x03E00008)          # jr ra
            self.fw.w32(addr + 4, 0)               # nop
            self.mu.hook_add(UC_HOOK_CODE, getattr(self, "h_" + name), begin=se(addr), end=se(addr))
        self.fw.w32(VERBOSE, cfg.get("verbose", 0))
        self.fw.w32(OPPOSITE, cfg.get("opposite", 0))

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

    def say(self, s):
        self.log.append(s)

    # stand-ins
    def h_printf(self, uc, addr, size, user):
        fmt = self.cstr(self.reg(4))
        out, slot, i = "printf " + hexs(fmt), 5, 0
        while i < len(fmt):
            if fmt[i] == 0x25:
                i += 1
                while not chr(fmt[i]).isalpha():
                    i += 1
                arg = self.reg(slot)         # at most one argument, which is in a1
                slot += 1
                out += " s" + hexs(self.cstr(arg)) if fmt[i] == ord("s") else " 0x%x" % arg
            i += 1
        self.say(out)

    def h_flush(self, uc, addr, size, user):
        self.say("flush")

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

    def h_seek(self, uc, addr, size, user):
        fd, p = self.reg(4), self.reg(5)
        hi, lo = self.rw(p), self.rw(p + 4)
        self.seeks += 1
        rc = dict(self.cfg.get("seek_fail", [])).get(self.seeks, 0)
        if rc == 0:
            self.pos = lo
        self.say("seek 0x%x 0x%x 0x%x -> %d" % (fd, hi, lo, rc))
        self.ret(rc)

    def h_read(self, uc, addr, size, user):
        fd, buf, count, out = self.reg(4), self.reg(5), self.reg(6), self.reg(7)
        self.reads += 1
        fail = dict(self.cfg.get("read_fail", [])).get(self.reads)
        if fail is not None:
            rc, data = fail, b""
        else:
            rc = 0
            data = self.file[self.pos:self.pos + count]
            short = dict(self.cfg.get("short", [])).get(self.reads)
            if short is not None:
                data = data[:short]
            self.pos += len(data)
        self.fw.wb(buf, data)
        self.fw.w32(out, len(data))
        self.say("read 0x%x 0x%x -> %d%s" % (fd, count, rc, " 0x%x" % len(data) if rc == 0 else ""))
        self.ret(rc)

    def state(self):
        return ["ST index " + hexs(self.rd(INDEX, 8))]

    def start(self, regs, entry):
        self.log = []
        for i, a in enumerate(regs):
            self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % (4 + i)), se(u(a)))
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK - 0x100))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENTINEL))
        self.mu.emu_start(se(entry), se(SENTINEL), count=5000000)

    # one load
    def call(self, obj, pre=(), mem=()):
        file, header, sections = obj
        self.reads = self.seeks = self.pos = 0
        self.file = file
        self.fw.wb(STACK - 0x4000, bytes(0x4000))
        self.fw.wb(HDR, header)
        self.fw.wb(SECT, sections)
        self.fw.w32(ERR_OUT, 0xDEADBEEF)
        for addr, n, b in pre:
            self.fw.wb(addr, bytes([b]) * n)
        self.fw.w32(STACK - 0x100 + 16, ERR_OUT)       # the fifth argument
        self.start([FD, TEXT, DATA, HDR], LOAD)
        out = ["RET 0x%x" % self.reg(2)] + ["LOG " + l for l in self.log]
        for a, n in [(ERR_OUT, 4), (TEXT, 0x80), (DATA, 0x60)] + list(mem):
            out.append("MEM 0x%x %s" % (a, hexs(self.rd(a, n))))
        return out + self.state()

    # one print routine on its own
    def routine(self, entry, arg):
        self.start([arg], entry)
        return ["LOG " + l for l in self.log]


# Synthetic objects

SYMBOLIC = 0x60
H_TEXT, H_RDATA, H_DATA, H_BSS = 0x20, 0x100, 0x40, 0x80


def section(name, vaddr, flags, data=None, size=None, relocs=(), nreloc=None, scnptr=None):
    """A section; data is None for bss. relocs: (address, symbol index, type, external) tuples."""
    return dict(name=name, vaddr=vaddr, flags=flags, data=data, size=len(data) if data is not None else size,
                relocs=list(relocs), nreloc=nreloc, scnptr=scnptr)


def word(sym, rtype, ext, reserved=0):
    return sym << 8 | reserved << 6 | rtype << 1 | ext


def extern(name_off, value, sclass, st=0, index=0):
    return struct.pack(">IIII", 0x1234, name_off, value, st << 26 | sclass << 21 | index)


def coff(secs, syms=(), strings=b"", entry=0x00400010, text_start=0x00400000, opposite=False, with_symbols=None,
         nsyms_ext=None, symptr=True, nscns=None):
    """The file, the header block and the section headers. syms: the 16-byte external symbol records."""
    rnd = random.Random(len(secs) * 7 + len(syms))
    off, offs = 0x100, []
    body = bytearray(0x100)
    for s in secs:
        if s["data"] is None:
            offs.append(0)
            continue
        off = (off + 15) & ~15
        body.extend(bytes(off - len(body)))
        offs.append(off)
        body.extend(s["data"])
        off = len(body)
    off = (len(body) + 15) & ~15
    body.extend(bytes(off - len(body)))
    reloc_at = off
    for s in secs:
        for addr, sym, rtype, ext, *rest in s["relocs"]:
            body.extend(struct.pack(">II", addr, word(sym, rtype, ext, *rest)))
    sym_at = (len(body) + 15) & ~15
    body.extend(bytes(sym_at - len(body)))
    str_at = sym_at + SYMBOLIC
    ext_at = (str_at + len(strings) + 15) & ~15
    nsyms = len(syms) if nsyms_ext is None else nsyms_ext
    fields = {16: len(strings), 17: str_at, 22: nsyms, 23: ext_at}
    sh = [rnd.randrange(1 << 32) for _ in range(24)]
    for k, v in fields.items():
        sh[k] = struct.unpack("<I", struct.pack(">I", v))[0] if opposite else v
    body.extend(struct.pack(">24I", *sh))
    body.extend(strings)
    body.extend(bytes(ext_at - len(body)))
    for e in syms:
        body.extend(e)
    rows = b""
    pos = reloc_at
    for s, o in zip(secs, offs):
        n = len(s["relocs"]) if s["nreloc"] is None else s["nreloc"]
        rows += struct.pack(">8sIIIIIIHHI", s["name"].encode(), s["vaddr"], s["vaddr"], s["size"],
                            o if s["scnptr"] is None else s["scnptr"], pos, 0, n, 0, s["flags"])
        pos += 8 * len(s["relocs"])
    header = bytearray(0x50)
    use_syms = (symptr if with_symbols is None else with_symbols)
    struct.pack_into(">HH", header, 0, 0x160, len(secs) if nscns is None else nscns)
    struct.pack_into(">II", header, 8, sym_at if use_syms else 0, 5 if use_syms else 0)
    struct.pack_into(">II", header, 0x14 + 0x10, entry, text_start)
    struct.pack_into(">I", header, 0x4C, SECT)
    return bytes(body), bytes(header), rows


def pattern(n, seed):
    rnd = random.Random(seed)
    return bytes(rnd.randrange(256) for _ in range(n))


def patch(data, **at):
    """data with words stored: patch(d, w10=0x0c100010) puts the word at offset 0x10."""
    b = bytearray(data)
    for k, v in at.items():
        o = int(k[1:], 16)
        b[o:o + 4] = struct.pack(">I", v)
    return bytes(b)


T0, R0, D0, B0 = 0x00400000, 0x00410000, 0x00420000, 0x00430000
BASE_TEXT = pattern(0x60, 1)
BASE_RDATA = pattern(0x20, 2)
BASE_DATA = pattern(0x20, 3)


def std(text_relocs=(), data_relocs=(), text=BASE_TEXT, **kw):
    """Text, rdata, data and bss at their usual link addresses; relocations in text and data."""
    return coff([section(".text", T0, H_TEXT, text, relocs=text_relocs),
                 section(".rdata", R0, H_RDATA, BASE_RDATA),
                 section(".data", D0, H_DATA, BASE_DATA, relocs=data_relocs),
                 section(".bss", B0, H_BSS, size=0x10)], **kw)


def ext_syms(classes, strings=b"\0alpha\0beta\0gamma\0"):
    """One external symbol per class, with values that differ, named from the string table."""
    return [extern(1 + 6 * (i % 3), 0x100 + 0x10 * i, c, st=3, index=i) for i, c in enumerate(classes)], strings


def scen(name, calls, **cfg):
    return dict(name=name, calls=calls, cfg=cfg)


def fn(name, entry, args):
    return dict(name=name, entry=entry, args=args)


def main():
    scenarios = []
    S = scenarios.append
    P = [(TEXT, 0x80, 0xAA), (DATA, 0x60, 0xAA)]
    one = lambda obj, **kw: [(obj, dict(pre=P, **kw))]
    R = lambda a, sym, t, ext=0, *r: (a, sym, t, ext, *r)

    # layout and the entry address
    S(scen("text_only", one(coff([section(".text", T0, H_TEXT, BASE_TEXT)], symptr=False))))
    S(scen("all_sections", one(std())))
    S(scen("all_sections_verbose", one(std()), verbose=1))
    S(scen("section_order_data_first", one(coff([
        section(".text", T0, H_TEXT, BASE_TEXT), section(".data", D0, H_DATA, BASE_DATA),
        section(".bss", B0, H_BSS, size=0x18), section(".rdata", R0, H_RDATA, BASE_RDATA)]))))
    S(scen("flag_bit_29_ignored", one(coff([section(".text", T0, H_TEXT | 0x20000000, BASE_TEXT),
                                            section(".data", D0, H_DATA | 0x20000000, BASE_DATA)]))))
    S(scen("entry_elsewhere", one(coff([section(".text", T0, H_TEXT, BASE_TEXT)], entry=0x00400044, text_start=0x00400004))))
    S(scen("sections_at_placed_addresses", one(coff([
        section(".text", TEXT, H_TEXT, BASE_TEXT, relocs=[R(TEXT + 0x10, 1, 2), R(TEXT + 0x14, 3, 2), R(TEXT + 0x18, 6, 2)]),
        section(".data", DATA, H_DATA, BASE_DATA), section(".bss", DATA + 0x20, H_BSS, size=0x10)]))))
    S(scen("no_sections_in_header", one(coff([section(".text", T0, H_TEXT, BASE_TEXT)], nscns=0))))
    S(scen("negative_file_offset", one(coff([section(".text", T0, H_TEXT, BASE_TEXT), section(".data", D0, H_DATA, BASE_DATA,
                                                                                           scnptr=0x80000100)]))))
    S(scen("zero_size_sections", one(coff([section(".text", T0, H_TEXT, BASE_TEXT), section(".rdata", R0, H_RDATA, b""),
                                           section(".bss", B0, H_BSS, size=0)]))))
    # internal relocations
    refs = [R(T0 + 0x10, 1, 2), R(T0 + 0x14, 2, 2), R(T0 + 0x18, 3, 2), R(T0 + 0x1C, 6, 2), R(T0 + 0x20, 0, 2),
            R(T0 + 0x24, 10, 2), R(T0 + 0x28, 0xFFFF, 2), R(T0 + 0x2C, 1, 1), R(T0 + 0x30, 3, 1), R(T0 + 0x34, 2, 5)]
    S(scen("internal_word_half_lo", one(std(refs, [R(D0 + 4, 1, 2), R(D0 + 8, 2, 1)]))))
    S(scen("internal_verbose", one(std(refs), verbose=1)))
    S(scen("internal_reserved_bits", one(std([R(T0 + 0x10, 1, 2, 0, 3), R(T0 + 0x14, 3, 2, 0, 2)]))))
    S(scen("types_without_action", one(std([R(T0 + 0x10 + 4 * i, 1, t) for i, t in enumerate([0, 8, 9, 15, 16, 31])]))))
    jt = patch(BASE_TEXT, w10=0x0C100010, w14=0x08100000, w18=0x0BFFFFFF, w1c=0x0C000000)
    S(scen("internal_jump", one(std([R(T0 + 0x10, 1, 3), R(T0 + 0x14, 1, 3), R(T0 + 0x18, 1, 3), R(T0 + 0x1C, 1, 3)], text=jt))))
    S(scen("internal_jump_overflow", one(std([R(T0 + 0x10, 1, 3)], text=patch(BASE_TEXT, w10=0x0FF00000)))))
    S(scen("internal_jump_into_data", one(std([R(T0 + 0x10, 3, 3)], text=patch(BASE_TEXT, w10=0x0C108000)))))
    S(scen("internal_jump_second_fails", one(std([R(T0 + 0x10, 1, 3), R(T0 + 0x14, 1, 3)],
                                                 text=patch(BASE_TEXT, w10=0x0C100010, w14=0x0FF00000)))))
    # high and low halves
    hl = patch(BASE_TEXT, w10=0x3C040000, w14=0x24840000, w18=0x3C050000, w1c=0x24A5FFFC, w20=0x3C060001, w24=0x24C68000)
    S(scen("hi_lo_pairs", one(std([R(T0 + 0x10, 1, 4), R(T0 + 0x14, 1, 5), R(T0 + 0x18, 1, 4), R(T0 + 0x1C, 1, 5),
                                   R(T0 + 0x20, 1, 4), R(T0 + 0x24, 1, 5)], text=hl))))
    S(scen("hi_lo_carry", one(std([R(T0 + 0x10, 3, 4), R(T0 + 0x14, 3, 5)],
                                  text=patch(BASE_TEXT, w10=0x3C04FFFF, w14=0x2484F000)))))
    S(scen("hi_lo_other_symbol", one(std([R(T0 + 0x10, 1, 4), R(T0 + 0x14, 3, 5)], text=hl))))
    S(scen("hi_lo_other_record_between", one(std([R(T0 + 0x10, 1, 4), R(T0 + 0x20, 1, 2), R(T0 + 0x14, 1, 5)], text=hl))))
    S(scen("lo_alone", one(std([R(T0 + 0x14, 1, 5), R(T0 + 0x18, 2, 5)], text=hl))))
    S(scen("hi_without_lo", one(std([R(T0 + 0x10, 1, 4), R(T0 + 0x14, 1, 2)], text=hl))))
    S(scen("hi_last_in_section", one(std([R(T0 + 0x10, 1, 2), R(T0 + 0x14, 1, 4)], text=hl))))
    S(scen("hi_last_in_all", one(coff([section(".text", T0, H_TEXT, hl, relocs=[R(T0 + 0x10, 1, 4)])]))))
    S(scen("hi_before_next_section_records", one(std([R(T0 + 0x10, 1, 4)], [R(D0 + 4, 1, 5)]))))
    S(scen("hi_adjust_zero", one(std([R(T0 + 0x10, 0, 4)], text=hl))))
    # unsupported references
    S(scen("gprel_internal", one(std([R(T0 + 0x10, 1, 6)]))))
    S(scen("literal_internal", one(std([R(T0 + 0x10, 1, 7)]))))
    S(scen("gprel_zero_adjust_is_ignored", one(std([R(T0 + 0x10, 0, 6)]))))
    S(scen("init_section_record", one(std([R(T0 + 0x10, 7, 2)]))))
    for i in (4, 5, 8, 9):
        S(scen("gp_section_record_%d" % i, one(std([R(T0 + 0x10, i, 2)]))))
    # external symbols
    for cl in range(32):
        syms, strs = ext_syms([0, 1, 2, 3, cl])
        S(scen("external_class_%d" % cl, one(std([R(T0 + 0x10, 4, 2, 1), R(T0 + 0x14, 0, 2, 1)], syms=syms, strings=strs))))
    syms, strs = ext_syms([1, 2, 3, 5, 15])
    allext = [R(T0 + 0x10 + 4 * i, i, 2, 1) for i in range(5)]
    S(scen("external_all_resolved", one(std(allext, syms=syms, strings=strs))))
    S(scen("external_verbose", one(std(allext, syms=syms, strings=strs), verbose=1)))
    S(scen("external_half_lo_jump", one(std([R(T0 + 0x10, 0, 1, 1), R(T0 + 0x14, 1, 5, 1), R(T0 + 0x18, 2, 3, 1)],
                                            syms=syms, strings=strs, text=patch(BASE_TEXT, w18=0x0C000010)))))
    jab = patch(BASE_TEXT, w10=0x0C000010)
    S(scen("external_jump_abs_aligned", one(std([R(T0 + 0x10, 0, 3, 1)], syms=[extern(1, 0x81A60000, 5)], strings=strs, text=jab))))
    S(scen("external_jump_abs_misaligned", one(std([R(T0 + 0x10, 0, 3, 1)], syms=[extern(1, 0x81A60002, 5)], strings=strs, text=jab))))
    S(scen("external_jump_abs_other_region", one(std([R(T0 + 0x10, 0, 3, 1)], syms=[extern(1, 0x91A60000, 5)], strings=strs, text=jab))))
    S(scen("external_hi_lo", one(std([R(T0 + 0x10, 0, 4, 1), R(T0 + 0x14, 0, 5, 1)], syms=syms, strings=strs, text=hl))))
    S(scen("external_symbol_index_zero", one(std([R(T0 + 0x10, 0, 2, 1)], syms=syms, strings=strs))))
    S(scen("external_index_past_table", one(std([R(T0 + 0x10, 9, 2, 1)], syms=syms, strings=strs))))
    S(scen("external_stripped_no_pointer", one(std([R(T0 + 0x10, 0, 2, 1)], symptr=False))))
    S(scen("external_stripped_no_symbols", one(std([R(T0 + 0x10, 0, 2, 1)], syms=[], strings=b"\0"))))
    S(scen("external_zero_adjust_still_looks_up", one(std([R(T0 + 0x10, 1, 2, 1)], syms=ext_syms([0, 6])[0], strings=strs))))
    S(scen("symbols_read_without_relocs", one(std([], syms=syms, strings=strs)), verbose=1))
    S(scen("symbols_zero_count", one(std([R(T0 + 0x10, 1, 2)], syms=[], strings=b""), verbose=1)))
    S(scen("symbols_nonzero_count_in_header_only", one(std([R(T0 + 0x10, 1, 2)], with_symbols=True, nsyms_ext=0))))
    swapped = std(allext, syms=syms, strings=strs, opposite=True)
    S(scen("symbols_opposite_endian", one(swapped), opposite=1))
    S(scen("symbols_opposite_endian_verbose", one(swapped), opposite=1, verbose=1))
    # sections the loader refuses
    S(scen("first_section_not_text", one(coff([section(".data", D0, H_DATA, BASE_DATA), section(".text", T0, H_TEXT, BASE_TEXT)]))))
    S(scen("text_name_prefix", one(coff([section(".text2", T0, H_TEXT, BASE_TEXT)]))))
    S(scen("text_empty", one(coff([section(".text", T0, H_TEXT, b"")]))))
    S(scen("text_by_flags_not_name", one(coff([section(".text", T0, H_DATA, BASE_TEXT)]))))
    for flags in (0, 1, 2, 4, 8, 0x10, 0x60, 0x200, 0x400, 0x800, 0x08000000, 0x10000000, 0x40000000, 0x80000000, 0xDFFFFFFF,
                  0x20000100, 0x180):
        S(scen("section_flags_%x" % flags, one(coff([section(".text", T0, H_TEXT, BASE_TEXT),
                                                     section(".x", D0, flags, BASE_DATA)]))))
    # failures of the firmware around it: the nth allocation, read, short read and seek
    full = std([R(T0 + 0x10, 0, 2, 1), R(T0 + 0x14, 1, 2)], [R(D0 + 4, 2, 2)], syms=syms, strings=strs)
    for k in range(7):
        S(scen("malloc_fails_%d" % k, one(full), malloc_after=k, verbose=1))
    for n in range(1, 9):
        S(scen("read_fails_%d" % n, one(full), read_fail=[(n, 8)]))
        S(scen("read_short_%d" % n, one(full), short=[(n, 3)]))
        S(scen("seek_fails_%d" % n, one(full), seek_fail=[(n, 5)]))
    S(scen("read_fails_status_zero_count", one(full), read_fail=[(1, 0)]))
    # state a load leaves for the next: the section indexes stay, a failure's error is replaced
    only_text = coff([section(".text", T0, H_TEXT, BASE_TEXT, relocs=[R(T0 + 0x10, 2, 2), R(T0 + 0x14, 3, 2),
                                                                      R(T0 + 0x18, 6, 2)])])
    S(scen("stale_indexes_second_load", [(std(), dict(pre=P)), (only_text, dict(pre=P))]))
    bad = std([R(T0 + 0x10, 1, 6)])
    S(scen("failure_then_success", [(bad, dict(pre=P)), (std(), dict(pre=P))]))
    S(scen("success_then_failure", [(std(), dict(pre=P)), (bad, dict(pre=P))]))
    S(scen("two_loads_alike", [(std(allext, syms=syms, strings=strs), dict(pre=P))] * 2))

    # the print routines on their own
    S(fn("error_text", ERROR_TEXT, list(range(0, 21)) + [0xFFFFFFFF, 0x80000000]))
    S(fn("storage_class", STORAGE_CLASS, list(range(0, 27)) + [31, 32, 0xFFFFFFFF]))
    flags = list(range(0, 70)) + [1 << i for i in range(7, 32)] + [0x7FFFFFFF, 0x80000001, 0xFFFFFFFF, 0xDFFFFFFF, 0x60, 0x300,
                                                                      0x1000, 0x20000000 | 0x20, 0xC0000000]
    S(fn("section_type", SECTION_TYPE, flags))

    out = ["# Recorded from the 4.18 firmware's relocatable-object loader under Unicorn: tools/re-run python3 rec/loader_reloc.py.",
           "# SCENARIO, CFG, FILE, HEADER and SECTIONS lines set up; CALL runs the loader and FN a print routine on its own;",
           "# RET, LOG, MEM and ST lines are what stock did."]
    names = set()
    for sc in scenarios:
        assert sc["name"] not in names, sc["name"]
        names.add(sc["name"])
        if "entry" in sc:
            run = Run({})
            out.append("SCENARIO fn_" + sc["name"])
            for arg in sc["args"]:
                out.append("FN %s 0x%x" % (sc["name"], arg))
                out.extend(run.routine(sc["entry"], arg))
            continue
        run = Run(sc["cfg"])
        out.append("SCENARIO " + sc["name"])
        for key, val in sc["cfg"].items():
            if key in ("read_fail", "short", "seek_fail"):
                out.extend("CFG %s %d %d" % (key, n, v) for n, v in val)
            else:
                out.append("CFG %s %d" % (key, val))
        for obj, opts in sc["calls"]:
            out.append("FILE " + hexs(obj[0]))
            out.append("HEADER " + hexs(obj[1]))
            out.append("SECTIONS " + hexs(obj[2]))
            for addr, n, b in opts.get("pre", []):
                out.append("PRE 0x%x %d %d" % (addr, n, b))
            out.append("CALL")
            out.extend(run.call(obj, opts.get("pre", []), opts.get("mem", [])))
    open(OUT, "w").write("\n".join(out) + "\n")
    print(len(scenarios), "scenarios", len(out), "lines")


main()
