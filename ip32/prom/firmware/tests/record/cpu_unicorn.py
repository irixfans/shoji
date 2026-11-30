"""Run the firmware's CPU and cache routines under Unicorn and record what they request.

The routines read CP0 registers, which Unicorn does not model, so the per-instruction hook answers `mfc0` from a
small CP0 model (PRId, Config and the tag registers; writes to them stick), logs every `mtc0`, `cache` and `sync`,
and logs the word stores that land on the cache variables and the routine table. A `cache` index-load-tag of the
secondary cache is answered from a model of the cache's index array when a size is given, else from a list.

Run it in sgi-retools' container (it has unicorn):

    tools/re-run --workspace DIR python3 rec/cpu_families_stock.py

DIR/rec holds this file, uc.py, fw418.flat and the scripts; the container sees DIR as /work.
"""
import struct

from unicorn import (UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_MIPS64, Uc)
import unicorn.mips_const as mc

M32 = 0xFFFFFFFF
RAM = 0x02000000
SENTINEL = 0x80700000
STACK = 0x80800000
BSS_END = 0x81080000
SLOTS = 32

# The cache variables by the name the Rust host test uses, at SGI's addresses.
STOCK_WORDS = {
    "ISize": 0x81060030, "DSize": 0x81060034, "SSize": 0x81060038, "SSizeCopy": 0x8106003C, "TSize": 0x81060040,
    "ILine": 0x81060044, "DLine": 0x81060048, "SLine": 0x8106004C, "TLine": 0x81060050,
    "IMask": 0x81060054, "DMask": 0x81060058, "SMask": 0x8106005C,
    "DHalf": 0x81060060, "IHalf": 0x81060064, "SHalf": 0x81060068, "WayStride": 0x8106006C, "Kind": 0x81060070,
    "DmaMask": 0x81072130, "Ready": 0x81055030,
}
STOCK_TABLE = 0x81060078

# SGI's cache routines by address, the names the Rust uses.
STOCK_ROUTINES = {
    0x81005E20: "cache_op_nop", 0x81005E28: "cache_op_index_invalidate_i", 0x81005E50: "cache_op_index_load_tag_i",
    0x81005E78: "cache_op_index_store_tag_i", 0x81005EA0: "cache_op_hit_invalidate_i", 0x81005EC8: "cache_op_fill_i",
    0x81005EF0: "cache_op_fill_i_second", 0x81005F18: "cache_op_index_wb_inval_d",
    0x81005F40: "cache_op_index_load_tag_d", 0x81005F68: "cache_op_index_store_tag_d",
    0x81005F90: "cache_op_create_dirty_exclusive_d", 0x81005FB8: "cache_op_hit_invalidate_d",
    0x81005FE0: "cache_op_hit_wb_inval_d", 0x81006008: "cache_op_hit_wb_inval_d_second",
    0x81006030: "cache_op_index_wb_inval_s", 0x81006058: "cache_op_index_load_tag_s",
    0x81006080: "cache_op_index_store_tag_s", 0x810060A8: "cache_op_create_dirty_exclusive_s",
    0x810060D0: "cache_op_hit_invalidate_s", 0x810060F8: "cache_op_hit_wb_inval_s",
    0x81006120: "cache_op_hit_wb_inval_s_second", 0x81006148: "cache_op_hit_set_virtual_sd",
    0x81006518: "cache_flush_all", 0x81006628: "icache_index_inv", 0x81006640: "icache_fill_tags",
    0x810066F0: "icache_fill", 0x810066F8: "icache_hit_inv_18", 0x81006700: "icache_hit_inv_1c",
    0x81006708: "cache_nothing", 0x81006710: "dcache_index_inv", 0x81006728: "dcache_set_tags",
    0x81006774: "dcache_probe", 0x81006808: "dcache_op_19", 0x81006810: "dcache_op_1d",
    0x81006818: "scache_index_inv", 0x81006830: "scache_set_tags", 0x81006898: "dcache_op_17",
    0x810068D4: "dcache_op_1b", 0x810068DC: "dcache_op_1f", 0x810068E4: "scache_probe",
    0x810058A0: "r5000_flush_all", 0x81005950: "r5000_probe", 0x81005A40: "r4x00_flush_all",
    0x81005D48: "r4x00_probe", 0x81006D78: "rm7000_flush_all", 0x81006E24: "rm7000_probe",
    0x81006A4C: "rm7000_icache_index_inv", 0x81006AAC: "rm7000_dcache_index_inv",
}


def se(a):
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


def reg(n):
    return getattr(mc, "UC_MIPS_REG_%d" % n)


class Machine:
    """One firmware image in emulated RAM. `words` maps a variable name to its address, `table` is the routine
    table's address, `routines` maps a routine's address to its name, `regions` are the address ranges whose
    CP0 and cache requests are tagged as inside an assembly helper."""

    def __init__(self, image, base, words, table, routines, regions=(), stubs=None):
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)       # a MIPS IV core: the rebuild uses movz and movn
        self.mu.mem_map(0, RAM)
        self.mu.mem_write(base & 0x1FFFFFFF, bytes(image))
        self.mu.mem_write((base + len(image)) & 0x1FFFFFFF, bytes(BSS_END - base - len(image)))
        self.words = words
        self.by_addr = {a & M32: n for n, a in words.items()}
        self.table = table
        self.routines = routines
        self.regions = regions
        self.stubs = stubs or {}
        for a in self.stubs:
            self.mu.mem_write(a & 0x1FFFFFFF, struct.pack(">II", 0x03E00008, 0))
        self.mu.hook_add(UC_HOOK_CODE, self._hook)
        self.cp0 = {}
        self.sc_size = 0
        self.sc = {}
        self.taglo = []
        self.pend = None
        self.ev = []
        self.err = None
        self.loads = False                  # log word loads outside the stack too, as ("L", name or address)
        self.stores = False                 # log sb, sh, swl and sw outside the stack too, as ("T", width, address, value)

    def put(self, name, value):
        self.mu.mem_write(self.words[name] & 0x1FFFFFFF, struct.pack(">I", value & M32))

    def get(self, name):
        return struct.unpack(">I", bytes(self.mu.mem_read(self.words[name] & 0x1FFFFFFF, 4)))[0]

    def cstr(self, a):
        out = b""
        while True:
            c = bytes(self.mu.mem_read((a + len(out)) & 0x1FFFFFFF, 1))
            if c == b"\0":
                return out
            out += c

    def slot(self, i):
        return struct.unpack(">I", bytes(self.mu.mem_read((self.table + 4 * i) & 0x1FFFFFFF, 4)))[0]

    def _depth(self, pc):
        p = (pc & 0x1FFFFFFF) | 0x80000000          # the alias of a region counts as the region
        return 1 if any(lo <= p < hi for lo, hi in self.regions) else 0

    def _hook(self, uc, pc, size, _):
        try:
            self._step(uc, pc & M32)
        except Exception as ex:      # a hook's exception would otherwise be swallowed
            self.err = repr(ex)
            uc.emu_stop()

    def _step(self, uc, pc):
        if self.pend:
            uc.reg_write(*self.pend)
            self.pend = None
        if pc in self.stubs:
            name, n, *stop = self.stubs[pc]
            self.ev.append(("CALL", name) + tuple(uc.reg_read(reg(4 + i)) & M32 for i in range(n)))
            if stop and stop[0]:
                uc.emu_stop()
            return
        phys = pc & 0x1FFFFFFF
        w = struct.unpack(">I", bytes(uc.mem_read(phys, 4)))[0]
        op = w >> 26
        rs, rt, rd = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        d = self._depth(pc)
        if op in (0x28, 0x29, 0x2A, 0x2B) and self.stores:        # sb, sh, swl, sw
            a = (uc.reg_read(reg(rs)) + struct.unpack(">h", struct.pack(">H", w & 0xFFFF))[0]) & M32
            if not STACK - 0x2000 <= a < STACK + 0x1000:
                v = uc.reg_read(reg(rt)) & M32
                k = {0x28: 1, 0x29: 2, 0x2A: 4 - (a & 3), 0x2B: 4}[op]
                self.ev.append(("T", k, a, (v >> (32 - 8 * k) if op == 0x2A else v) & ((1 << 8 * k) - 1)))
        if op == 0x2B:                                  # sw
            a = (uc.reg_read(reg(rs)) + struct.unpack(">h", struct.pack(">H", w & 0xFFFF))[0]) & M32
            v = uc.reg_read(reg(rt)) & M32
            if a in self.by_addr:
                self.ev.append(("W", self.by_addr[a], v, 0))
            elif self.table <= a < self.table + 4 * SLOTS:
                self.ev.append(("W", "T%d" % ((a - self.table) // 4), self.routines.get(v, "%#x" % v), 0))
        elif op == 0x23 and self.loads:                          # lw
            a = (uc.reg_read(reg(rs)) + struct.unpack(">h", struct.pack(">H", w & 0xFFFF))[0]) & M32
            if not STACK - 0x2000 <= a < STACK + 0x1000:
                self.ev.append(("L", self.by_addr.get(a, "%#x" % a)))
        elif op == 0x10 and rs == 4 and (w & 0x7FF) == 0:        # mtc0
            v = uc.reg_read(reg(rt)) & M32
            self.cp0[rd] = v
            self.ev.append(("M", rd, v, d))
        elif op == 0x10 and rs == 0 and (w & 0x7FF) == 0:        # mfc0
            v = self.cp0.get(rd, 0)
            self.pend = (reg(rt), se(v))
            self.ev.append(("R", rd, v, d))
        elif op == 0x2F:                                         # cache
            a = (uc.reg_read(reg(rs)) + struct.unpack(">h", struct.pack(">H", w & 0xFFFF))[0]) & M32
            self.ev.append(("C", rt, a, d))
            self._cache_model(rt, a)
        elif op == 0 and (w & 0x3F) == 0x0F:                     # sync
            self.ev.append(("S", d))

    def _cache_model(self, op, a):
        idx = (a - 0x80000000) & (self.sc_size - 1) if self.sc_size else 0
        if op == 0x0B and self.sc_size:                          # secondary index store tag
            self.sc[idx] = self.cp0.get(28, 0)
        elif op in (0x04, 0x05, 0x07):                           # index load tag
            if op == 0x07 and self.sc_size:
                self.cp0[28] = self.sc.get(idx, 0)
            elif self.taglo:
                lo, hi = self.taglo.pop(0)
                self.cp0[28], self.cp0[29] = lo, hi
            else:
                self.cp0[28] = 0

    def call(self, entry, args=(), budget=2_000_000):
        for i, a in enumerate(args):
            self.mu.reg_write(reg(4 + i), se(a & M32))
        self.mu.reg_write(reg(29), se(STACK - 0x100))
        self.mu.reg_write(reg(31), se(SENTINEL))
        self.mu.reg_write(reg(2), 0)
        self.mu.emu_start(se(entry), se(SENTINEL), count=budget)
        assert self.err is None, self.err
        return self.mu.reg_read(reg(2)) & M32


def line(e):
    """One event as a text line; events inside an assembly helper start with `~`."""
    k = e[0]
    if k == "W":
        v = e[2]
        return "%sW %s %s" % ("~" if e[3] else "", e[1], v if isinstance(v, str) else "%#x" % v)
    if k == "M":
        return "%sM %d %#x" % ("~" if e[3] else "", e[1], e[2])
    if k == "R":
        return "%sR %d %#x" % ("~" if e[3] else "", e[1], e[2])
    if k == "C":
        return "%sC %#x %#x" % ("~" if e[3] else "", e[1], e[2])
    if k == "S":
        return "%sS" % ("~" if e[1] else "")
    if k == "L":
        return "L %s" % e[1]
    if k == "T":
        return "T %d %#x %#x" % e[1:]
    return "CALL %s %s" % (e[1], " ".join("%#x" % x for x in e[2:]))


def load_flat(path, base=0x81000000):
    return open(path, "rb").read()


def load_elf(path, base=0x81000000):
    """The run-time layout of a big-endian 32-bit ELF's loadable segments from `base`, and its symbols."""
    d = open(path, "rb").read()
    be = lambda o, n: int.from_bytes(d[o:o + n], "big")
    phoff, shoff = be(0x1C, 4), be(0x20, 4)
    phentsize, phnum, shentsize, shnum = be(0x2A, 2), be(0x2C, 2), be(0x2E, 2), be(0x30, 2)
    image = bytearray(BSS_END - base)
    for i in range(phnum):
        o = phoff + i * phentsize
        if be(o, 4) == 1:
            vaddr, off, filesz = be(o + 8, 4), be(o + 4, 4), be(o + 16, 4)
            if vaddr >= base and filesz and vaddr + filesz <= BSS_END:
                image[vaddr - base:vaddr - base + filesz] = d[off:off + filesz]
    syms = {}
    for i in range(shnum):
        o = shoff + i * shentsize
        if be(o + 4, 4) == 2:                                    # SHT_SYMTAB
            off, size, link, ent = be(o + 16, 4), be(o + 20, 4), be(o + 24, 4), be(o + 36, 4)
            lo = shoff + link * shentsize
            stroff = be(lo + 16, 4)
            for j in range(size // ent):
                so = off + j * ent
                nm = be(so, 4)
                e = d.index(b"\0", stroff + nm)
                name = d[stroff + nm:e].decode()
                if name:
                    syms.setdefault(name, be(so + 4, 4))
    return bytes(image), syms
