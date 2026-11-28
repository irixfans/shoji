"""Run SGI's Adaptec driver routines and the rebuilt ones under Unicorn on the same scripted chip and
compare what each does: the chip register accesses in order, the calls out (console text, cache and
allocation routines), the return value and the memory the driver owns.

    tools/re-run --workspace DIR python3 rec/adaptec_compare.py [--seeds N] [--only NAME]...

DIR holds firmware.bin (the unpacked stock firmware segment, as `promkit unpack` writes it), firmware.elf and
firmware.nm (`mips-linux-gnu-nm -C -n firmware.elf`) of a build with `--features fixture`, so every routine is
a symbol, and this script under rec/. The container sees DIR as /work. Exit status 1 when any scenario differs.

A scenario is one routine called once with a world the seed makes: a controller record, its queue block with
the queue-out array, four command blocks, and a chip whose status registers answer from the seed. The chip's
other registers read back what was written. Both builds see the same seed and the same chip, so they take the
same path exactly when they do the same thing; the instruction budget ends a loop the chip never lets go of
the same way in both. Routines nothing in the stock image reaches are entered directly, so this is where they
are checked.
"""
import random
import struct
import sys

from unicorn import (Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_HOOK_CODE, UC_HOOK_BLOCK,
                     UC_ERR_OK, UcError)
from unicorn.mips_const import UC_CPU_MIPS64_VR5432, UC_MIPS_REG_PC
import unicorn.mips_const as mc

RAM = 0x02000000
SENT = 0x80700000
STACK = 0x80800000
BASE_VA = 0xBA001000          # the chip's window as the driver addresses it (KSEG1 of 0x1a001000)
BASE_PA = 0x1A001000
BUDGET = 400_000

CONFIG, QUEUE, QOUT, SCBARR = 0x81100000, 0x81101000, 0x81102000, 0x81103000
BLOCKS = [0x81110000 + 0x100 * i for i in range(4)]
REQUEST, ADAPTER, SEQBUF = 0x81120000, 0x81121000, 0x81122000
ADAPTERS_STOCK, VERBOSE_STOCK, CURRENT_STOCK, VERBOSE_PH_STOCK = 0x81061D30, 0x81059620, 0x81059624, 0x81059D60
WIPE = (0x81100000, 0x81150000)

# External routines the driver calls: name -> (stock address, symbol of the rebuilt one).
EXTERN = {
    "printf": (0x810442DC, "libc_stdio::console::printf_console"),
    "boot_log": (0x81045D80, "adp_fixture_boot_log"),
    "delay_us": (0x81006240, "scsi_adaptec_ext::delay_us"),
    "cache_wb": (0x8100481C, "scsi_adaptec_ext::cache_wb_inval_range"),
    "cache_range_a": (0x810043FC, "scsi_adaptec_ext::cache_range_op_a"),
    "flush_all": (0x81004D18, "scsi_adaptec_ext::flush_all_caches"),
}

# The cache routines the range operation calls through the table: stand-ins at these addresses record their calls.
SLOT_STUBS = {"dcache_slot": 0x81500000, "scache_slot": 0x81500010, "probe": 0x81500020}
# SGI's cache variables (scache size, kind, d and s line, d and s mask) and the table, then the rebuilt names.
CACHE_STOCK = {"SCACHE_SIZE": 0x81060038, "CACHE_KIND": 0x81060070, "DCACHE_LINE": 0x81060048, "SCACHE_LINE": 0x8106004C,
               "DCACHE_MASK": 0x81060058, "SCACHE_MASK": 0x8106005C, "CACHE_TABLE": 0x81060078}

# Routines the queue's hook words name: stock address, and the symbol of the rebuilt wrapper.
HOOKS = {
    0xC8: (0x8101DEEC, "scsi_adaptec_phases::unlisted_code_01deec_hook"),
    0xD0: (0x8101E028, "scsi_adaptec_phases::scsi_adaptec_fn_01e028_hook"),
    0xD4: (0x8101DCA8, "scsi_adaptec_phases::adp_helper_k_hook"),
    0xD8: (0x8101DCE8, "scsi_adaptec_phases::scsi_adaptec_fn_01dce8_hook"),
    0xDC: (0x8101DB64, "scsi_adaptec_phases::optimarequestsense_hook"),
    0xE0: (0x8101D700, "scsi_adaptec_phases::adp_optima_enque_hook"),
    0xE4: (0x8101D870, "scsi_adaptec_phases::scsi_adaptec_fn_01d870_hook"),
}

# What to call: name -> (stock entry, rebuilt symbol, arguments, whether it returns a value). Arguments name
# the world's pieces: c config, q queue, b base, k a block, t a target, v a small value, s a status.
FUNCS = {
    "fn_01b2a0": (0x8101B2A0, "scsi_adaptec_negotiate::scsi_adaptec_fn_01b2a0", "kb", False),
    "fn_01b424": (0x8101B424, "scsi_adaptec_negotiate::scsi_adaptec_fn_01b424", "kb", False),
    "fn_01b654": (0x8101B654, "scsi_adaptec_negotiate::scsi_adaptec_fn_01b654", "cb", False),
    "fn_01b6e0": (0x8101B6E0, "scsi_adaptec_negotiate::scsi_adaptec_fn_01b6e0", "kb", False),
    "ph_targetabort": (0x8101B860, "scsi_adaptec_negotiate::ph_targetabort", "ckb", True),
    "fn_01ba4c": (0x8101BA4C, "scsi_adaptec_negotiate::scsi_adaptec_fn_01ba4c", "kb", False),
    "ph_negotiate": (0x8101BCD0, "scsi_adaptec_negotiate::ph_negotiate", "kb", False),
    "fn_01bf20": (0x8101BF20, "scsi_adaptec_negotiate::scsi_adaptec_fn_01bf20", "k", True),
    "ph_syncnego": (0x8101BFF4, "scsi_adaptec_negotiate::ph_syncnego", "kb", False),
    "ph_widenego": (0x8101C194, "scsi_adaptec_negotiate::ph_widenego", "kb", False),
    "ph_extmsgi": (0x8101C378, "scsi_adaptec_negotiate::ph_extmsgi", "kb", False),
    "fn_01ca30": (0x8101CA30, "scsi_adaptec_negotiate::scsi_adaptec_fn_01ca30", "kb", True),
    "ph_handlemsgi": (0x8101CC5C, "scsi_adaptec_negotiate::ph_handlemsgi", "kb", False),
    "ph_logfast20map": (0x8101D538, "scsi_adaptec_negotiate::ph_logfast20map", "ck", False),
    "fn_01d870": (0x8101D870, "scsi_adaptec_negotiate::scsi_adaptec_fn_01d870", "tkb", False),
    "fn_01d904": (0x8101D904, "scsi_adaptec_negotiate::scsi_adaptec_fn_01d904", "tkb", False),
    "ph_optimacmdcomplete": (0x8101DA4C, "scsi_adaptec_negotiate::ph_optimacmdcomplete", "ct", False),
    "optimarequestsense": (0x8101DB64, "scsi_adaptec_negotiate::optimarequestsense", "kt", False),
    "fn_01e028": (0x8101E028, "scsi_adaptec_negotiate::scsi_adaptec_fn_01e028", "k", True),
    "fn_024eac": (0x81024EAC, "scsi_adaptec_negotiate::scsi_adaptec_fn_024eac", "k", False),
    # Routines of the first rebuild that no stock boot reaches, or reaches on one path only.
    "unlisted_019868": (0x81019868, "scsi_adaptec_phases::unlisted_code_019868", "n", False),
    "fn_01cea4": (0x8101CEA4, "scsi_adaptec_phases::scsi_adaptec_fn_01cea4", "cv", False),
    "fn_01afe8": (0x8101AFE8, "scsi_adaptec_phases::scsi_adaptec_fn_01afe8", "k", True),
    "fn_01af78": (0x8101AF78, "scsi_adaptec_phases::scsi_adaptec_fn_01af78", "c", False),
    "fn_01afb0": (0x8101AFB0, "scsi_adaptec_phases::scsi_adaptec_fn_01afb0", "c", False),
    "fn_01b030": (0x8101B030, "scsi_adaptec_phases::scsi_adaptec_fn_01b030", "c", False),
    "adp_reset_channel": (0x8101B0D4, "scsi_adaptec_phases::adp_reset_channel", "c", False),
    "adp_reset_bus_helper": (0x8101B550, "scsi_adaptec_phases::adp_reset_bus_helper", "b", False),
    "ph_setneednego": (0x8101BC64, "scsi_adaptec_phases::ph_setneednego", "tb", False),
    "adp_int_selto": (0x8101CD8C, "scsi_adaptec_phases::adp_int_selto", "ck", False),
    "ph_intfree": (0x8101CF3C, "scsi_adaptec_phases::ph_intfree", "ck", False),
    "fn_01d048": (0x8101D048, "scsi_adaptec_phases::scsi_adaptec_fn_01d048", "b", False),
    "fn_01d088": (0x8101D088, "scsi_adaptec_phases::scsi_adaptec_fn_01d088", "b", True),
    "adp_pause_sequencer": (0x8101D1CC, "scsi_adaptec_phases::adp_pause_sequencer", "b", False),
    "adp_clear_error_bit": (0x8101D270, "scsi_adaptec_phases::adp_clear_error_bit", "b", False),
    "fn_01d2b8": (0x8101D2B8, "scsi_adaptec_phases::scsi_adaptec_fn_01d2b8", "bv", False),
    "adp_read_intstat": (0x8101D370, "scsi_adaptec_phases::adp_read_intstat", "b", True),
    "adp_helper_j": (0x8101D3D4, "scsi_adaptec_phases::adp_helper_j", "k", False),
    "fn_01d458": (0x8101D458, "scsi_adaptec_phases::scsi_adaptec_fn_01d458", "ck", False),
    "adp_optima_enque": (0x8101D700, "scsi_adaptec_phases::adp_optima_enque", "tk", False),
    "adp_helper_k": (0x8101DCA8, "scsi_adaptec_phases::adp_helper_k", "ct", False),
    "fn_01dce8": (0x8101DCE8, "scsi_adaptec_phases::scsi_adaptec_fn_01dce8", "ct", False),
    "adp_optima_ptr_arrays": (0x8101DD30, "scsi_adaptec_phases::adp_optima_ptr_arrays", "c", False),
    "adp_mov_ptr_to_scratch": (0x8101DEFC, "scsi_adaptec_phases::adp_mov_ptr_to_scratch", "vvc", False),
    "adp_scb_dispatch": (0x81024570, "scsi_adaptec_phases::adp_scb_dispatch", "k", False),
    "fn_0245d0": (0x810245D0, "scsi_adaptec_phases::scsi_adaptec_fn_0245d0", "c", True),
    "adp_stub_d": (0x81024A70, "scsi_adaptec_phases::adp_stub_d", "qk", False),
    "adp_helper_e": (0x81024AA8, "scsi_adaptec_phases::adp_helper_e", "kt", False),
    "adp_helper_f": (0x81024B00, "scsi_adaptec_phases::adp_helper_f", "c", False),
    "adp_helper_g": (0x81024E60, "scsi_adaptec_phases::adp_helper_g", "k", False),
    "fn_024bd0": (0x81024BD0, "scsi_adaptec_phases::scsi_adaptec_fn_024bd0", "k", False),
    "fn_024bb0": (0x81024BB0, "scsi_adaptec_phases::scsi_adaptec_fn_024bb0", "ck", False),
    "fn_024c08": (0x81024C08, "scsi_adaptec_phases::scsi_adaptec_fn_024c08", "cv", False),
    "unlisted_024dd0": (0x81024DD0, "scsi_adaptec_phases::unlisted_code_024dd0", "cv", False),
    "adp_abnormal_interrupt": (0x81024688, "scsi_adaptec_phases::adp_abnormal_interrupt", "cs", True),
    "adp_scb_completed": (0x81019E74, "scsi_adaptec::adp_scb_completed", "k", False),
    "cache_range_op_a": (0x810043FC, "cpu::cache_range_op_a", "mn", False),
}

RANGE_OP = (0x810043FC, "cpu::cache_range_op_a")
PHASES = [0xA0, 0xE0, 0xB0, 0xC0, 0x90, 0x80, 0x40, 0x00, 0xA0, 0xE0, 0x10, 0x20]
# Chip registers that answer from a pool of plausible values, by byte offset. The rest read back what was written.
POOLS = {
    0x00: PHASES, 0x0F: [0, 0x08, 0x10, 0x18, 0x20, 0x80, 0x01, 0x10, 0x10, 0x88],
    0x11: [1, 3, 7, 0, 0x20, 0x80, 7, 1], 0x3F: [0, 2, 3, 0xA0, 0x20, 0x80, 0x1F, 0x91, 0x12, 4],
    0x38: list(range(5)) + [0xFF, 0xFF], 0x39: list(range(5)) + [0xFF, 3],
    0x92: [0, 1, 2, 4, 8, 3, 5, 0xD, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xA0, 0xB1, 0x21],
    0x9F: [0, 1, 2, 3, 0, 1], 0x98: list(range(6)) + [0x7F, 0xFF], 0x93: list(range(5)) + [0xFF],
    0xA2: [0, 0x20, 0, 0x20, 0xFF], 0x03: [0, 0x40, 0x40, 0x80, 0], 0x1C: [0, 1, 0, 1],
    0x05: [0, 1, 2, 3, 0x8F, 0x7F], 0x01: [0, 0x20, 0x80, 0xA0],
}
NEGOTIATING = {
    0x00: [0xA0, 0xE0, 0xE0, 0xA0, 0xB0, 0xE0, 0xA0], 0x0F: [1, 5, 0x11, 0x21, 1, 0x41, 0x81, 1],
    0x11: [1, 3, 7, 0x0C, 0x19, 0x32, 0x3E, 0x10, 0x08, 0x0F, 0x00, 7, 1, 3, 0x45, 0x46],
    0x3F: [2, 3, 3, 2, 3, 2, 3, 0x80, 0x20],
    0x1C: [0, 1, 0, 1],
}
# A target that answers a request with a reject.
REJECTING = {0x00: [0xE0, 0xE0, 0xA0, 0xE0], 0x11: [7, 7, 1, 7, 7, 3], 0x0F: [1, 5, 1, 0x11], 0x3F: [0xA0, 0x20, 0x80, 2, 3]}
EXTRA_POOL = [0, 0x8F, 0x7F, 0x80, 0xFF, 0x12, 0x34, 0x44]
for t in range(16):
    POOLS[(0x20 + t) ^ 3] = [0, 0x8F, 0x80, 0x15, 0x34, 0xFF]        # per-target rate bytes
    POOLS[(0x46 + t) ^ 3] = [0, 0x7F, 0x03, 0xFF, 0x80, 0x81, 0x04]  # per-target slot bytes


def se(a):
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


def ph(a):
    return a & 0x1FFFFFFF


class Chip:
    """A scripted AIC-7880: registers hold what was written, the status ones answer from the seed."""

    def __init__(self, seed):
        self.rng = random.Random(seed * 7919 + 13)
        self.reg = {}
        self.log = []
        # Two thirds of the scenarios use a bus that is mostly in the phases a negotiation passes through.
        self.pools = dict(POOLS)
        if seed % 3:
            self.pools.update(NEGOTIATING)
        if seed % 5 == 4:
            self.pools.update(REJECTING)

    def read(self, off):
        pool = self.pools.get(off)
        if off == 0x84:                                    # the sequencer is paused whenever asked
            v = self.reg.get(off, 0) | 4
        elif pool is not None:
            v = self.rng.choice(pool)
        elif off in (0x60, 0x61, 0x62, 0x63):
            v = self.reg.get(off, 0)
        else:
            v = self.reg.get(off, 0) if self.rng.random() < 0.7 else self.rng.choice(EXTRA_POOL)
        self.log.append(("r", off, v))
        return v

    def write(self, off, v):
        self.reg[off] = v
        self.log.append(("w", off, v))


class World:
    def __init__(self, image, addrs, statics, track=False):
        self.mu = mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        mu.ctl_set_cpu_model(UC_CPU_MIPS64_VR5432)
        mu.mem_map(0, RAM)
        mu.mem_write(ph(0x81000000), image)
        self.image = image
        self.statics = statics                       # name -> address
        self.hooks = {a: n for n, a in addrs.items()}
        mu.mmio_map(BASE_PA, 0x1000, self.mmio_r, None, self.mmio_w, None)
        for a in self.hooks:
            mu.hook_add(UC_HOOK_CODE, self.stop_at_hook, None, se(a), se(a))
        self.chip = None
        self.calls = []
        self.hit = None
        self.faulted = False
        self.probe_rets = []
        self.skip = None
        self.blocks = set()
        if track:
            mu.hook_add(UC_HOOK_BLOCK, self.note_block)

    def note_block(self, uc, address, size, ud):
        self.blocks.update(range(address & 0xFFFFFFFF, (address & 0xFFFFFFFF) + size, 4))

    def mmio_r(self, uc, off, size, ud):
        return self.chip.read(off)

    def mmio_w(self, uc, off, size, val, ud):
        self.chip.write(off, val & 0xFF)

    def stop_at_hook(self, uc, addr, size, ud):
        if addr & 0xFFFFFFFF == self.skip:  # the routine under test is itself one the driver calls out to
            self.skip = None
            return
        self.hit = addr & 0xFFFFFFFF
        uc.emu_stop()

    def r32(self, a):
        return struct.unpack(">I", bytes(self.mu.mem_read(ph(a), 4)))[0]

    def w32(self, a, v):
        self.mu.mem_write(ph(a), struct.pack(">I", v & 0xFFFFFFFF))

    def w16(self, a, v):
        self.mu.mem_write(ph(a), struct.pack(">H", v & 0xFFFF))

    def w8(self, a, v):
        self.mu.mem_write(ph(a), bytes([v & 0xFF]))

    def rd(self, a, n):
        return bytes(self.mu.mem_read(ph(a), n))

    def cstr(self, a):
        out = b""
        while len(out) < 200:
            c = self.rd(a + len(out), 1)
            if c == b"\0":
                break
            out += c
        return out.decode("latin-1")

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def setreg(self, n, v):
        self.mu.reg_write(getattr(mc, "UC_MIPS_REG_%d" % n), se(v & 0xFFFFFFFF))

    def handle(self, name, a):
        if name == "printf":
            fmt = self.cstr(a[0])
            n = fmt.count("%") - 2 * fmt.count("%%")
            self.calls.append(("printf", fmt) + tuple(a[1:1 + min(n, 3)]))
        elif name == "boot_log":
            fmt = self.cstr(a[1])
            # SGI passes a byte of stale stack as the argument of the synchronous-negotiation phase message.
            self.calls.append(("boot_log", a[0], fmt) + (() if fmt.startswith("Ph_SyncNego") else (a[2],)))
        elif name == "probe":
            self.calls.append((name,) + tuple(a))
            return self.probe_rets.pop(0) if self.probe_rets else 0
        elif name in ("dcache_slot", "scache_slot"):
            self.calls.append((name, a[0]))
        else:
            self.calls.append((name,) + tuple(a[:2] if name in ("cache_wb", "cache_range_a") else a[:1] if name == "delay_us" else ()))
        return 0

    def run(self, entry, args, budget=BUDGET):
        self.calls = []
        for i, a in enumerate(args):
            self.setreg(4 + i, a)
        self.setreg(29, STACK - 0x200)
        self.setreg(31, SENT)
        self.mu.mem_write(ph(SENT), bytes(8))
        pc = entry
        self.skip = entry
        used = calls = 0
        while True:
            self.hit = None
            try:
                self.mu.emu_start(se(pc), se(SENT + 4), count=budget)      # past the return, so a delay slot runs
            except UcError as e:
                return ("fault", str(e), self.mu.reg_read(UC_MIPS_REG_PC) & 0xFFFFFFFF)
            if self.hit is None:
                break
            name = self.hooks[self.hit]
            ret = self.handle(name, [self.reg(4), self.reg(5), self.reg(6), self.reg(7)])
            calls += 1
            pc = self.reg(31)
            self.setreg(2, ret or 0)
            if calls >= 2000:
                return ("budget",)
        pcnow = self.mu.reg_read(UC_MIPS_REG_PC) & 0xFFFFFFFF
        return ("done", self.reg(2)) if pcnow == SENT + 4 else ("budget",)


def load_stock(path):
    d = open(path, "rb").read()
    flat = bytearray(0x60000)
    flat[0:0x48E70] = d[0:0x48E70]
    flat[0x48E70:0x48E70 + 0xB290] = d[0x48E70 + 8:0x48E70 + 8 + 0xB290]
    flat[0x54100:0x54100 + 0xBEE0] = d[0x54100 + 0x10:0x54100 + 0x10 + 0xBEE0]
    return bytes(flat)


def load_ours(path):
    d = open(path, "rb").read()
    phoff, = struct.unpack(">I", d[28:32])
    phentsize, phnum = struct.unpack(">HH", d[42:46])
    buf = bytearray(0x80000)
    for i in range(phnum):
        t, off, va, pa, fsz, msz, fl, al = struct.unpack(">8I", d[phoff + i * phentsize:phoff + (i + 1) * phentsize])
        if t == 1 and va < 0x81060000 and fsz:
            buf[va - 0x81000000:va - 0x81000000 + fsz] = d[off:off + fsz]
    return bytes(buf)


def symbols(path):
    out = {}
    for line in open(path):
        p = line.rstrip("\n").split(" ", 2)
        if len(p) == 3:
            out[p[2]] = int(p[0], 16)
    return out


def find(sym, suffix):
    hits = [a for n, a in sym.items() if n.endswith("::" + suffix) or n == suffix]
    return hits[0] if hits else None


def pick(rng, pool):
    return rng.choice(pool)


def build(world, rng, kind, stock):
    """Lay out the controller, queue and blocks for one scenario. `kind` is the build, for the code addresses."""
    w = world
    w.mu.mem_write(ph(WIPE[0]), bytes(WIPE[1] - WIPE[0]))
    w.chip = Chip(rng.getrandbits(32))
    # Configuration record.
    w.w32(CONFIG + 0x04, BASE_VA)
    w.w32(CONFIG + 0x10, pick(rng, [0, 0x4000, 0x80000, 0x4000, 0x00010000, 0x00001000, 0x4000]))
    w.w8(CONFIG + 0x11, pick(rng, [0, 0x80, 0x80, 0x40]))
    w.w8(CONFIG + 0x12, pick(rng, [0, 0x40, 0x80, 0xC0, 0x40]))
    w.w32(CONFIG + 0x38, QUEUE)
    count = pick(rng, [2, 4, 4, 8, 0x10])
    w.w16(CONFIG + 0x46, count)
    w.w16(CONFIG + 0x42, pick(rng, [0, 1, 2]))
    w.w16(CONFIG + 0x44, pick(rng, [0, 1, 2]))
    w.w16(CONFIG + 0x34, rng.getrandbits(16))
    w.w16(CONFIG + 0x36, rng.getrandbits(16))
    for t in range(16):
        w.w8(CONFIG + 0x24 + t, pick(rng, [0, 1, 0x80, 0x81, 0x41, 0x71, 0x31, 0x01, 0x81, 0xC1, 0x00]))
    # Queue block: the arrays and the hook words.
    w.w32(QUEUE + 0x00, SCBARR)
    w.w32(QUEUE + 0x04, QOUT)
    w.w8(QUEUE + 0x17, pick(rng, [0, 4, 8, 0x10, 0x20, 0xFC]))
    w.w8(QUEUE + 0x1A, pick(rng, [0, 0, 1, 2]))
    for i in range(0x100):
        w.w8(QOUT + i, 0xFF)
    for i in range(0, 0x100, 4):
        # The queue-out entries are read at the swapped offset (the byte after the multiple of four).
        if rng.random() < 0.5:
            w.w8(QOUT + i + 3, pick(rng, [1, 2, 3, 1, 2, 0xFF, 0]))
        if rng.random() < 0.1:
            w.w8(QOUT + i, pick(rng, [1, 2, 3, 0]))
    for i in range(16):
        w.w32(SCBARR + 4 * i, 0xFFFFFFFF)
        slot = pick(rng, [0, BLOCKS[0], BLOCKS[1], BLOCKS[2], BLOCKS[3], BLOCKS[1], 0xFFFFFFFF]) if i < 5 else 0
        w.w32(QUEUE + 0x1C + 4 * i, slot)
    for off, (sa, sym) in HOOKS.items():
        w.w32(QUEUE + off, sa if stock else w.hook_addr[off])
    # Command blocks.
    for n, b in enumerate(BLOCKS):
        w.w32(b + 0x04, CONFIG)
        w.w8(b + 0x08, pick(rng, [0, 2, 4, 2, 0x80, 1]))
        w.w8(b + 0x09, pick(rng, [0, 1, 2, 4, 0x80, 0x10]))
        w.w8(b + 0x0A, pick(rng, [0, 0x40, 0x41, 0x01, 0x40, 0x40, 0x00]))
        w.w8(b + 0x0B, pick(rng, [0, 2, 8, 0x10, 0x20, 0x40, 0x41, 0x44, 0x44, 0x10, 0x20, 0x80]))
        w.w8(b + 0x0C, rng.getrandbits(8))
        w.w8(b + 0x0D, rng.getrandbits(8))
        w.w8(b + 0x0E, rng.getrandbits(8))
        w.w8(b + 0x0F, (rng.randrange(16) << 4) | rng.randrange(8))
        w.w32(b + 0x10, rng.getrandbits(32))
        w.w8(b + 0x1A, rng.getrandbits(8))
        w.w8(b + 0x1B, pick(rng, [0, 2, 8, 0x10, 0x14, 4]))
        w.w32(b + 0x1C, rng.getrandbits(32))
        w.w8(b + 0x28, pick(rng, [0, 5, 0x11, 0x12, 0x13, 0x1B, 0x20, 0x80]))
        w.w32(b + 0x2C, rng.getrandbits(32) & 0x0FFFFFFF)
        w.w32(b + 0x30, pick(rng, [0x12, 0x80000012, 0x20, 0xFF]))
        w.w32(b + 0x34, rng.getrandbits(32) & 0x0FFFFFFF)
        w.w32(b + 0x38, 0x81130000 - 0x200 * (n + 1))
        w.w8(b + 0x3C, pick(rng, [0x28, 0x2A, 8, 0xA, 0x12, 0, 0x28]))
        w.w32(b + 0x54, REQUEST)
        w.w8(b + 0x48, pick(rng, [0, 1, 0xFF, 1, 0xFF]))
        w.w8(b + 0x49, pick(rng, [2, 3, 3, 2, 5, 0, 1]))
        w.w8(b + 0x4A, pick(rng, [1, 3, 1, 3, 2]))
        w.w8(b + 0x4B, pick(rng, [0, 0xC, 0x10, 0x11, 0x14, 0x15, 0x19, 0x1A, 0x1F, 0x20, 0x25, 0x26, 0x2B, 0x2C, 0x32, 0x33, 0x38, 0x39, 0x3E, 0x3F, 0x45, 0x46]))
        w.w8(b + 0x4C, pick(rng, [0, 1, 8, 0xF, 0x10]))
    # The request, adapter and statics for the completion path.
    w.w8(REQUEST + 0x1D, 0)
    w.w8(REQUEST + 0x1E, rng.randrange(4))
    w.w32(ADAPTER + 0x0C, SEQBUF)
    w.w32(ADAPTER + 0x14, CONFIG)
    w.w32(SEQBUF + 4, pick(rng, [0, 0x80000100, 0x80000300]))
    w.w32(w.statics["adapters"], ADAPTER)
    w.w32(w.statics["verbose"], pick(rng, [0, 1]))
    w.w32(w.statics["verbose_ph"], pick(rng, [0, 1]))
    cur = pick(rng, [0, 1, 2, 3, 0xFF])
    if stock:
        w.w8(w.statics["current"], cur)       # a byte in SGI's, a word in the rebuild
    else:
        w.w32(w.statics["current"], cur)


def setup_cache(w, rng, stock, sym):
    """The cache geometry, the table slots the range operation calls, and what the probe answers."""
    where = (lambda n: CACHE_STOCK[n]) if stock else (lambda n: find(sym, n))
    dline, sline = rng.choice([16, 32]), rng.choice([32, 64, 128])
    for n, v in (("SCACHE_SIZE", rng.choice([0, 0x100000])), ("CACHE_KIND", rng.choice([0, 1, 2])), ("DCACHE_LINE", dline),
                 ("SCACHE_LINE", sline), ("DCACHE_MASK", dline - 1), ("SCACHE_MASK", sline - 1)):
        w.w32(where(n), v)
    table = where("CACHE_TABLE")
    w.w32(table + 4 * 14, SLOT_STUBS["dcache_slot"])
    w.w32(table + 4 * 24, SLOT_STUBS["scache_slot"])
    w.w32(table + 4 * 31, SLOT_STUBS["probe"])
    w.probe_rets = [rng.choice([0, 1, 1]) for _ in range(4)]
    for i in range(0x600):
        w.w8(0x81140000 + i, rng.getrandbits(8))


def args_for(spec, rng):
    out = []
    for c in spec:
        out.append({"m": 0x81140000 + rng.randrange(0x200) + (0x20000000 if rng.random() < 0.3 else 0), "n": rng.randrange(1, 0x300) if spec != "n" else rng.choice([0, 0, 1, 9]),"c": CONFIG, "q": QUEUE, "b": BASE_VA, "k": rng.choice(BLOCKS[:3]), "t": rng.randrange(0, 20) if rng.random() < 0.8 else 0xFF,
                    "v": rng.choice([0x10, 0x14, 0x1F, 0x41, 1, 0, 0x80, 0xFF, 0x3E]),
                    "s": rng.choice([1, 4, 8, 0x10, 0x20, 0x30, 0x40, 0x41, 0x50, 0x60, 0x70, 0x84, 0x91, 0x02, 0x05])}[c])
    return out


def snapshot(w):
    mem = bytearray(w.rd(WIPE[0], WIPE[1] - WIPE[0]))
    # The hook words hold the build's own code addresses.
    for off in HOOKS:
        mem[QUEUE - WIPE[0] + off:QUEUE - WIPE[0] + off + 4] = bytes(4)
    return bytes(mem)


def main():
    seeds = 30
    only = []
    show = False
    args = sys.argv[1:]
    while args:
        if args[0] == "--seeds":
            seeds = int(args[1]); args = args[2:]
        elif args[0] == "--only":
            only.append(args[1]); args = args[2:]
        elif args[0] == "--missed":
            args = args[1:]
        elif args[0] == "--show":
            show = True; args = args[1:]
        else:
            raise SystemExit("usage: adaptec_compare.py [--seeds N] [--only NAME]...")
    stock_img = load_stock("/work/firmware.bin")
    our_img = load_ours("/work/firmware.elf")
    sym = symbols("/work/firmware.nm")

    def statics_for(stock):
        if stock:
            return {"adapters": ADAPTERS_STOCK, "verbose": VERBOSE_STOCK, "verbose_ph": VERBOSE_PH_STOCK, "current": CURRENT_STOCK}
        return {"adapters": find(sym, "scsi_adaptec::ADAPTERS"), "verbose": find(sym, "ADP_VERBOSE"),
                "verbose_ph": find(sym, "ADP_VERBOSE_PH"), "current": find(sym, "scsi_adaptec::CURRENT_TARGET")}

    stock_ext = {n: a for n, (a, _) in EXTERN.items()}
    stock_ext.update(SLOT_STUBS)
    our_ext = {}
    for n, (_, s) in EXTERN.items():
        a = find(sym, s)
        if a is None:
            print("no symbol for", s)
        else:
            our_ext[n] = a
    our_ext.update(SLOT_STUBS)
    def make(stock):
        if stock:
            w = World(stock_img, stock_ext, statics_for(True), track=True)
            w.hook_addr = {off: a for off, (a, _) in HOOKS.items()}
        else:
            w = World(our_img, our_ext, statics_for(False))
            w.hook_addr = {off: find(sym, s) for off, (_, s) in HOOKS.items()}
        return w

    sw, ow = make(True), make(False)
    stock_blocks = set()
    names = [n for n in FUNCS if not only or n in only]
    bad = total = skipped = 0
    entered = {}
    for name in names:
        sentry, osym, spec, has_ret = FUNCS[name]
        oentry = find(sym, osym)
        if oentry is None:
            print("%-26s no symbol in the rebuilt image (%s)" % (name, osym))
            skipped += 1
            continue
        mism = 0
        for seed in range(seeds):
            results = []
            for world, entry, stock in ((sw, sentry, True), (ow, oentry, False)):
                if world.faulted:
                    stock_blocks |= world.blocks if stock else set()
                    world = make(stock)
                    if stock:
                        sw = world
                    else:
                        ow = world
                rng = random.Random(seed * 104729 + hash(name) % 1000 * 0 + sum(map(ord, name)))
                build(world, rng, name, stock)
                if name == "cache_range_op_a":
                    setup_cache(world, rng, stock, sym)
                a = args_for(spec, rng)
                status = world.run(entry, a)
                world.faulted = status[0] == "fault"
                if status[0] == "done" and not has_ret:
                    status = ("done",)
                results.append((status, tuple(world.chip.log), tuple(world.calls), snapshot(world)))
            total += 1
            if results[0][0] == ("budget",) and results[1][0] == ("budget",):
                # A loop the chip never ended: the two stop at different points, so only the prefix compares.
                results = [(r[0], r[1][:min(len(results[0][1]), len(results[1][1]))], r[2][:min(len(results[0][2]), len(results[1][2]))], b"") for r in results]
            if results[0] != results[1]:
                mism += 1
                bad += 1
                if mism <= 2:
                    s, o = results
                    print("%-26s seed %d differs" % (name, seed))
                    for label, i in (("status", 0), ("chip", 1), ("calls", 2)):
                        if s[i] != o[i]:
                            if i == 0:
                                print("   status stock %r ours %r" % (s[0], o[0]))
                            else:
                                k = next((j for j in range(min(len(s[i]), len(o[i]))) if s[i][j] != o[i][j]), min(len(s[i]), len(o[i])))
                                print("   %s first differs at %d of %d/%d: stock %r ours %r" % (
                                    label, k, len(s[i]), len(o[i]), s[i][k:k + 2], o[i][k:k + 2]))
                    if show:
                        for label, i in (("chip", 1), ("calls", 2)):
                            print("   %s stock:" % label, s[i][:40])
                            print("   %s ours: " % label, o[i][:40])
                    if s[3] != o[3]:
                        k = next(j for j in range(len(s[3])) if s[3][j] != o[3][j])
                        print("   memory differs at %#x: stock %02x ours %02x" % (WIPE[0] + k, s[3][k], o[3][k]))
        print("%-26s %d scenarios, %d differ" % (name, seeds, mism))
    stock_blocks |= sw.blocks
    print("scenarios %d, differing %d, routines without a symbol %d" % (total, bad, skipped))
    ends = {}
    try:
        import json
        for m in json.load(open("/work/firmware-modules.json"))["modules"]:
            if m["id"] == "scsi-adaptec":
                ends = {int(f["entry"], 16): int(f["end"], 16) for f in m["functions"]}
    except OSError:
        pass
    print("stock instructions run, per routine (words of the routine reached):")
    for name in names:
        sentry = FUNCS[name][0]
        end = ends.get(sentry)
        if end:
            total = (end - sentry) // 4
            hit = sum(1 for a in range(sentry, end, 4) if a in stock_blocks)
            print("  %-26s %3d of %3d  %3d%%" % (name, hit, total, 100 * hit // total))
            if hit < total and "--missed" in sys.argv:
                miss = [x for x in range(sentry, end, 4) if x not in stock_blocks]
                runs = []
                for x in miss:
                    if runs and runs[-1][1] == x:
                        runs[-1][1] = x + 4
                    else:
                        runs.append([x, x + 4])
                print("      not reached:", " ".join("%x-%x" % (lo, hi) for lo, hi in runs))
        else:
            print("  %-26s stock entered %s" % (name, "yes" if sentry in stock_blocks else "NO"))
    sys.exit(1 if bad else 0)


main()
