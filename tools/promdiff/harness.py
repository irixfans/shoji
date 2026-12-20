"""Differential harness for the IP27 PROM rebuild: one function, SGI's bytes and the rebuild's, same inputs.

A function runs under Unicorn in two images: the user's stock payload, and that payload with the rebuilt
ELF's functions laid over it (tools/pack/overlay.py). Every load, store, CP0 move, cache op and sync is
answered from a Python model instead of Unicorn's own memory, so both runs see the same scripted device
reads and the same RAM, and both leave a trace to compare: device accesses and RAM writes in order, calls
into stubbed callees with their arguments, CP0 and cache requests, the return value and the declared output
buffers. Stores below the entry sp are the stack-frame class: implementation detail, not compared but counted
(Trace.folded). A store at or above the entry sp is the caller's frame, a real output, and is compared.

A rebuilt ELF that is little-endian runs on a little-endian CPU against SGI's big-endian code (Session). Memory is
compared by byte address, as tools/compare's `promtrace.py diff --ours-le` does: both CPUs see the same bytes at the same
addresses, and a load or store wider than a byte is logged as the bytes in address order read big-endian, so a little-endian
rebuild that reverses every 16-, 32- and 64-bit value it moves compares equal, and one that skips a reversal does not.
Register values (arguments, results, callee-saved registers, CP0) are compared as values.

Only the user's payload carries SGI's bytes; nothing of SGI's is stored here. Needs unicorn (the toolchain image).
"""
import bisect
import dataclasses
import functools
import os
import re
import struct
import sys
from dataclasses import dataclass, field
from typing import Callable, Optional

import unicorn.mips_const as mc
from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS64, Uc, UcError

M64 = (1 << 64) - 1
FLASH = 0x100000
PROFILE = "ip27"
HOME = 0                              # o32 argument home area above the entry sp (not compared)
SAVED_PATTERN = 0x5A5A000000000000    # what callee-saved registers hold at entry (OR the register number); 32-bit code reloads only the low word
KSEG1 = 0xFFFFFFFFBFC00000
FLASH_PA = 0x1FC00000                 # where the image sits in the physical map the run maps
IMAGE_RAM = False                     # the image is a program loaded to RAM (the base I/O PROM): it is written, not read-only
# Every address spelling of the flash the PROM uses; data loads from any of them read the payload.
FLASH_ALIASES = (KSEG1, 0xFFFFFFFF9FC00000, 0xC00000001FC00000, 0x900000001FC00000, 0x980000001FC00000)
SENTINEL = KSEG1 + FLASH - 0x10
SCRATCH = 0xFFFFFFFF80001000          # a window Unicorn really maps; accesses are redirected into it
SCRATCH_PHYS = 0x1000
CODE_LIMIT = 0x400000                 # a little-endian rebuild's code may run past the flash up to here: a `j` reaches no further from the boot window
TCG_BUFFER = 1 << 20                  # Unicorn's translated-code buffer: a run executes a few thousand instructions; a full buffer is flushed and refilled
STACK_TOP = 0xFFFFFFFF80F00000
STACK_SIZE = 0x100000
FRAME_SPAN = 0x4000                  # stores below the entry sp by less than this are the stack-frame class
ARG_REGS = tuple(range(4, 12))       # n64: a0-a7
GPR_NAMES = {"at": 1, "v0": 2, "v1": 3, "a0": 4, "a1": 5, "a2": 6, "a3": 7, "a4": 8, "a5": 9, "a6": 10, "a7": 11,
             "t0": 12, "t1": 13, "t2": 14, "t3": 15, "t8": 24, "t9": 25, "k0": 26, "k1": 27, "gp": 28, "sp": 29, "fp": 30,
             "ra": 31}
SAVED_REGS = tuple(range(16, 24)) + (28, 29, 30)   # s0-s7, gp, sp, fp

LIKELY = (0x14, 0x15, 0x16, 0x17)    # beql bnel blezl bgtzl; the REGIMM likelies are decoded in the hook

# opcode -> (name, bytes, kind): kind l load, s store, u unaligned load, v unaligned store, c ll, d sc, f fp load, g fp store
ACCESS = {
    0x20: ("lb", 1, "l"), 0x21: ("lh", 2, "l"), 0x23: ("lw", 4, "l"), 0x24: ("lbu", 1, "l"), 0x25: ("lhu", 2, "l"),
    0x27: ("lwu", 4, "l"), 0x37: ("ld", 8, "l"), 0x30: ("ll", 4, "c"), 0x34: ("lld", 8, "c"),
    0x28: ("sb", 1, "s"), 0x29: ("sh", 2, "s"), 0x2B: ("sw", 4, "s"), 0x3F: ("sd", 8, "s"),
    0x38: ("sc", 4, "d"), 0x3C: ("scd", 8, "d"),
    0x22: ("lwl", 4, "u"), 0x26: ("lwr", 4, "u"), 0x1A: ("ldl", 8, "u"), 0x1B: ("ldr", 8, "u"),
    0x2A: ("swl", 4, "v"), 0x2E: ("swr", 4, "v"), 0x2C: ("sdl", 8, "v"), 0x2D: ("sdr", 8, "v"),
    0x31: ("lwc1", 4, "f"), 0x35: ("ldc1", 8, "f"), 0x39: ("swc1", 4, "g"), 0x3D: ("sdc1", 8, "g"),
}


class HarnessError(Exception):
    """The scenario asked for something the harness cannot model: a bad scenario, not a divergence."""


def use_profile(name):
    """Pick the PROM the harness runs: ip27 or ip30 (a 1 MiB flash), ip35 (the 4 MiB boot window, which holds
    the 1.4 MB IP35 payload), ip24 (the Indy's 512 KiB, 32-bit code), ip22 (the same for the Indigo2's Rev E image), ip32 (the O2's 512 KiB, 32-bit code, laid out
    by o2image.py rather than overlay.py) or io6 (the base I/O monitor, a program in RAM). tools/pack/overlay.py takes the
    same name for the others."""
    global PROFILE, FLASH, SENTINEL, KSEG1, FLASH_PA, FLASH_ALIASES, IMAGE_RAM, SAVED_PATTERN, HOME, SCRATCH, SCRATCH_PHYS
    PROFILE = name
    HOME = 16 if name.startswith("ip32") else 0
    SAVED_PATTERN = 0x5A5A0000 if name.startswith("ip32") else 0x5A5A000000000000     # the O2's 32-bit code saves and reloads 32 bits
    FLASH = {"ip27": 0x100000, "ip30": 0x100000, "ip35": 0x400000, "ip24": 0x80000, "ip22": 0x80000, "ip32": 0x80000, "ip32fw": 0x60000, "io6": 0x400000}[name]
    FLASH_PA, KSEG1, IMAGE_RAM = 0x1FC00000, 0xFFFFFFFFBFC00000, False
    FLASH_ALIASES = (KSEG1, 0xFFFFFFFF9FC00000, 0xC00000001FC00000, 0x900000001FC00000, 0x980000001FC00000)
    if name == "io6":
        # The monitor runs at 0xc000000011c00000, physical 0x1c00000. Unicorn cannot fetch from that mapped address, so the
        # code runs at the same physical address through KSEG1, which keeps the low 28 bits a `jal` takes from its own address.
        FLASH_PA, KSEG1, IMAGE_RAM = 0x01C00000, 0xFFFFFFFFA1C00000, True
        FLASH_ALIASES = (KSEG1, 0xFFFFFFFF81C00000, 0xC000000011C00000, 0x9000000001C00000, 0x9800000001C00000)
    if name == "ip32fw":                # the O2's firmware segment, run from RAM where its code is linked
        FLASH_PA, KSEG1, IMAGE_RAM = 0x01000000, 0xFFFFFFFF81000000, True
        FLASH_ALIASES = (KSEG1, 0xFFFFFFFFA1000000)
    # the O2's post1 runs code from the first RAM page and the stack page sits at physical 0: the scratch window moves clear of them
    SCRATCH_PHYS, SCRATCH = (0x100000, 0xFFFFFFFF80100000) if name == "ip32" else (0x1000, 0xFFFFFFFF80001000)
    SENTINEL = KSEG1 + FLASH - 0x10
    flash_offset.cache_clear()


def sext(v, bits):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


REGS = tuple(getattr(mc, "UC_MIPS_REG_%d" % n) for n in range(32))


def reg(n):
    return REGS[n]


@functools.lru_cache(maxsize=1 << 16)
def flash_offset(ea):
    for base in FLASH_ALIASES:
        if 0 <= ea - base < FLASH:
            return ea - base
    return None


@dataclass
class Stub:
    """A callee that is not run: it logs its arguments and returns. `ret` is an int, a list (one entry per call, the
    last repeated) or a function(machine, args) -> int; `args` is how many argument registers are logged."""
    ret: object = 0
    args: int = 4
    name: str = ""
    view: Optional[Callable] = None     # function(machine, args) -> tuple logged in place of the raw arguments
    stop: bool = False                  # a routine that never returns: the run ends at the call
    quiet: bool = False                 # a callee with no effect outside its return value: the call is not logged


@dataclass
class Scenario:
    name: str
    function: int                       # flash offset of the function under test
    args: tuple = ()
    ram: list = field(default_factory=list)      # (lo, hi) address windows backed by the model; the stack is always one
    init: list = field(default_factory=list)     # (address, bytes) written into the model before the run
    dev: dict = field(default_factory=dict)      # address -> int | list of ints | function(machine, address, width) -> int
    dev_default: Optional[Callable] = None       # function(machine, address, width) -> int for device addresses not in `dev`
    patch: list = field(default_factory=list)    # (flash offset, bytes) laid over both images: a flag word the stock image holds at 0
    regs: dict = field(default_factory=dict)     # initial registers: number, name (gp, k0, ra...), "f<n>", "hi" or "lo" -> value
    cp0: dict = field(default_factory=dict)      # (register, select) -> int | list of ints
    stubs: dict = field(default_factory=dict)    # flash offset -> Stub | int | list | function
    real: object = ()                   # flash offsets of callees to run as SGI's code (both sides run the same bytes); "all": every listed routine runs
    out: list = field(default_factory=list)      # (address, length) buffers compared after the run
    ret_bits: int = 64                  # width of the return value compared; 0 for a function that returns nothing
    budget: int = 200000
    note: str = ""                      # the unverified path the scenario exercises
    expect_divergence: str = ""         # a documented divergence: the scenario passes only if it still diverges
    on_dev_write: Optional[Callable] = None      # function(machine, address, width, value)
    reach: tuple = ()                   # event prefixes the stock run must produce: proof the scenario takes its path
    sp_args: tuple = ()                 # stack arguments (past the eighth): doublewords at sp+0 upward
    same_count: bool = False            # the rebuild must retire SGI's instruction count (a model that schedules by it)
    fout: tuple = ()                    # floating-point registers compared after the run, for a routine that keeps its results there
    cp0_keep: tuple = ()                # (register, select) keys whose scripted list a write does not replace: a probe that clears a tag and reads it back
    entry: int = 0                      # flash offset to start at when that is not the function's first word (an entry point inside it)
    fill: int = 0                       # a seed: RAM nobody wrote reads back as seeded words (mostly 0, 1 and small, some random) instead of zeros
    ours_args: Optional[tuple] = None   # the rebuild's arguments when its signature is not SGI's (a length for a terminator); None: `args`
    wordpatch: tuple = ()               # (lo, hi, old, new): each word `old` in the flash range lo..hi becomes `new` in both images (a wait shortened alike)
    # Where the rebuild keeps data SGI keeps elsewhere (the O2's string table, which the compiler tied to one static). Each is a list, or a
    # function(placement) -> list so it can name the rebuild's symbols with placement.sym(); None means the rebuild runs on the stock field.
    ours_init: object = None            # the rebuild's `init`; an address may be a data symbol's name
    ours_out: object = None             # the rebuild's `out`
    ours_ram: object = None             # RAM windows the rebuild's statics sit in, beyond `ram`
    rebase: tuple = ()                  # (symbol, SGI's address, size): the rebuild's block at the symbol is SGI's at that address; compared as the same
    # A whole stage against a scripted board (o2board.py): `board` makes a fresh model for each run; `halt` addresses end a run where it is
    # (a hand-over, a return to the loader), `outcome` names what the run ends with and is compared too.
    board: Optional[Callable] = None
    halt: tuple = ()
    xorpatch: tuple = ()                # (flash offset, mask): the byte there has these bits flipped in both images (a sum that is bad by one bit)
    # Pointers each image keeps at its own addresses (a table of string addresses a routine copies out): `opaque` windows log their stores
    # (RAM or device) without the value, and `out_view(model, buffers)` returns the `out` buffers as a text both images share (each pointer as the string it names).
    opaque: tuple = ()                  # (lo, hi) address windows whose stored values are not compared as events
    gp_reverse: frozenset = frozenset() # doublewords of a little-endian run the CPU loads through $gp: stored in its order, not SGI's (see run_one)
    out_view: Optional[Callable] = None


class Model:
    """What the run sees of the machine outside the code: RAM pages, the scripted devices and the CP0 file."""

    def __init__(self, scn, flash):
        self.scn = scn
        self.flash = flash
        self.pages = {}
        self.windows = [(STACK_TOP - STACK_SIZE, STACK_TOP)] + list(scn.ram)
        self.dev = {a: (list(v) if isinstance(v, (list, tuple)) else v) for a, v in scn.dev.items()}
        self.cp0 = {k: (list(v) if isinstance(v, (list, tuple)) else v) for k, v in scn.cp0.items()}
        self.calls = {}
        for a, b in scn.init:
            self.write(a, b)

    def page(self, n):
        p = self.pages.get(n)
        if p is None:
            p = self.pages[n] = bytearray(self.fill_page(n << 12) if self.scn.fill and self.is_ram(n << 12) else 4096)
        return p

    def fill_page(self, base):
        out = bytearray()
        for a in range(base, base + 4096, 8):
            x = (self.scn.fill * 0x9E3779B97F4A7C15 + a * 0xBF58476D1CE4E5B9) & M64
            x ^= x >> 31
            x = (x * 0x94D049BB133111EB) & M64
            x ^= x >> 29
            k = x & 7
            v = 0 if k < 4 else 1 if k == 4 else (x >> 8) & 0xFF if k == 5 else (x >> 16) & 0xFFFFFFFF if k == 6 else x
            out += v.to_bytes(8, "little" if a in self.scn.gp_reverse else "big")
        return out

    def is_ram(self, ea):
        return any(lo <= ea < hi for lo, hi in self.windows) or IMAGE_RAM and flash_offset(ea) is not None

    def read(self, ea, n):
        last = ea + n - 1
        if n > 0 and ea >> 12 == last >> 12:            # inside one page, which is all RAM or all flash, unless the image reads past its end
            off = flash_offset(ea)
            if off is None:
                return bytes(self.page(ea >> 12)[ea & 0xFFF:(last & 0xFFF) + 1])
            if not (IMAGE_RAM and ea >> 12 in self.pages) and flash_offset(last) == off + n - 1 and off + n <= len(self.flash):
                return bytes(self.flash[off:off + n])
        out = bytearray()
        for i in range(n):
            a = ea + i
            off = flash_offset(a)
            if off is not None and not (IMAGE_RAM and (a >> 12) in self.pages):
                out.append(self.flash[off] if off < len(self.flash) else 0 if IMAGE_RAM else 0xFF)
            else:
                out.append(self.page(a >> 12)[a & 0xFFF])
        return bytes(out)

    def write(self, ea, data):
        for i, b in enumerate(data):
            a = ea + i
            self.page(a >> 12)[a & 0xFFF] = b

    def dev_read(self, mach, ea, width):
        v = self.dev.get(ea)
        if v is None:
            v = self.scn.dev_default or 0
        if callable(v):
            return v(mach, ea, width) & ((1 << (8 * width)) - 1)
        if isinstance(v, list):
            r = v[0] if len(v) == 1 else v.pop(0)
            return r & ((1 << (8 * width)) - 1)
        return v & ((1 << (8 * width)) - 1)

    def cp0_read(self, key):
        v = self.cp0.get(key, 0)
        if isinstance(v, list):
            return v[0] if len(v) == 1 else v.pop(0)
        return v


class Machine:
    def __init__(self, image, scn, stubs, little=False, data=None, nowrite=None, canon=None):
        """`image` is what the CPU fetches. `data` is what loads from the flash read, by byte address; it is
        `image` unless the CPU is little-endian, whose instruction words are stored reversed. `nowrite` (a free link's
        stub addresses) replaces the padding-word rule below, and `canon` maps a stub's address to SGI's offset for it."""
        self.scn = scn
        self.canon = canon or {}
        self.entry_at = None                # a free link's address of the code under test
        self.place = None                   # a free link's Placement
        self.little = little
        self.E = "<" if little else ">"
        self.model = Model(scn, image if data is None else data)
        self.events = []
        self.insns = 0
        self.pcs = set()                    # flash offsets of the instructions run, for the coverage report
        self.gp_slots = set()
        self.pend = []
        self.error = None
        self.done = False
        self.stopped = False
        self.stubs = stubs
        self.state = {}                     # scratch for scenario callbacks, fresh for each run
        self.sp0 = STACK_TOP
        self.folded = 0                     # stack-frame stores left out of the trace
        self.stack_lo = STACK_TOP - FRAME_SPAN
        self.nullify = False
        self.board = scn.board() if scn.board else None
        if self.board:
            self.model.windows += self.board.windows
        self.halted = None                  # the address a `halt` ended the run at
        mu = self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if little else UC_MODE_BIG_ENDIAN))
        if TCG_BUFFER:
            mu.ctl_set_tcg_buffer_size(TCG_BUFFER)      # the default is 1 GiB, whose mapping took 1 to 40 ms of every run
        mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)       # MIPS IV: the PROM uses movz, movn and the R10000's FP moves
        span = max(FLASH, (len(image) + 0xFFF) & ~0xFFF)
        mu.mem_map(FLASH_PA, span)
        mu.mem_map(SCRATCH_PHYS, 0x1000)
        for lo, size in (self.board.code_ram if self.board else ()):     # RAM the code runs from: a copy of the model's bytes, kept by the stores
            mu.mem_map(lo, size)
        # Unicorn's flash is not written again (stores go to the scratch window), so fetches read this copy of it: a Unicorn call per instruction was a quarter of the CPU time
        self.code = bytearray(image) + bytes(span - len(image))
        stub_code, code, under_test = struct.pack(self.E + "II", 0x03E00008, 0), self.code, {scn.function, *(() if scn.real == "all" else scn.real)}     # jr ra; nop
        for off in stubs:
            if off in nowrite if nowrite is not None else off + 4 in under_test:      # a padding word listed as a function: its stub would overwrite the first word of the code under test
                continue
            code[off:off + 8] = stub_code
        mu.mem_write(FLASH_PA, bytes(self.code))
        # KX for the 64-bit address forms, CU1 and FR for the PROM's use of $f0 as scratch.
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
        mu.hook_add(UC_HOOK_CODE, self._hook)

    # -- helpers

    def r(self, n):
        return self.mu.reg_read(reg(n)) if n else 0

    def w(self, n, v):
        if n:
            self.mu.reg_write(reg(n), v & M64)

    def _scratch(self, ea, imm, base_reg, n):
        """Point the instruction at the scratch window holding the aligned doubleword around `ea`."""
        a = ea & ~7
        self.mu.mem_write(SCRATCH_PHYS, self.model.read(a, 16))
        s = SCRATCH + (ea & 7)
        old = self.r(base_reg)
        self.w(base_reg, (s - imm) & M64)
        self.pend.append(lambda: self.w(base_reg, old))

    def log(self, *e):
        self.events.append(e)

    # -- the per-instruction hook

    def _hook(self, uc, pc, size, _):
        try:
            self._step(pc & M64)
        except HarnessError as ex:
            self.error = "harness: %s" % ex
            uc.emu_stop()
        except Exception as ex:      # an exception in a hook would otherwise be swallowed
            self.error = "hook: %r" % (ex,)
            uc.emu_stop()

    def _step(self, pc):
        pend, self.pend = self.pend, []
        for p in pend:
            p()
        off = flash_offset(pc)
        if pc in self.scn.halt:
            self.halted = pc
            self.log("END", pc)
            self.stopped = self.done = True
            self.mu.emu_stop()
            return
        if pc == SENTINEL or off == FLASH - 0x10:    # a return through another alias of the flash still ends the run
            self.done = True
            self.mu.emu_stop()
            return
        if self.nullify:                    # Unicorn runs the hook for a branch-likely's skipped delay slot
            self.nullify = False
            return
        self.insns += 1
        self.pcs.add(off)
        if off in self.stubs:
            self._call_stub(off)
            return
        w = self._word(pc)
        op = w >> 26
        if op == 0 and w & 0x3F == 8:                       # jr whose delay slot moves CP0 register 7: Unicorn raises in a slot, so the move is done here and the jump taken
            w2 = self._word(pc + 4)
            if w2 >> 26 == 0x10 and (w2 >> 21) & 31 in (0, 1, 4, 5) and (w2 >> 11) & 31 == 7:
                self.insns += 1
                self._cop0(w2, pc + 4, self.r((w >> 21) & 31))
                return
        if op in LIKELY or op == 1 and ((w >> 16) & 31) in (2, 3, 0x12, 0x13):
            self.nullify = not self._taken(w)
        if op in ACCESS:
            self._access(w, op)
        elif op == 0x10:
            self._cop0(w, pc)
        elif op == 0x11 and (w >> 21) & 31 in (2, 6) and (w >> 11) & 31 == 30:   # cfc1 and ctc1 of the implementation register 30: Unicorn has none
            rt, cur = (w >> 16) & 31, self.state.get("fcr30", 0)
            if (w >> 21) & 31 == 2:
                self.log("CF", 30, cur)
                self.w(rt, sext(cur, 32))
            else:
                self.state["fcr30"] = self.r(rt) & 0xFFFFFFFF
                self.log("CT", 30, self.state["fcr30"])
            self.mu.reg_write(mc.UC_MIPS_REG_PC, pc + 4)       # the move is done here and stepped over
        elif op == 0x2F:                                   # cache
            ea = (self.r((w >> 21) & 31) + sext(w, 16)) & M64
            if self.board:
                self.board.before_cache(self)
            self.log("C", (w >> 16) & 31, ea)
        elif op == 0 and (w & 0x3F) == 0x0F:               # sync
            self.log("S")
        elif op == 0 and (w & 0x3F) in (8, 9):             # jr, jalr: the mapped alias cannot be fetched from
            rs = (w >> 21) & 31
            tgt = self.r(rs)
            o = flash_offset(tgt)
            if o is not None and tgt != KSEG1 + o:
                self.w(rs, KSEG1 + o)
                self.pend.append(lambda: self.w(rs, tgt))
        elif op == 0 and (w & 0x3F) in (0x0C, 0x0D):
            raise HarnessError("syscall or break at %#x" % pc)

    def _word(self, pc):
        at = (pc & 0x1FFFFFFF) - FLASH_PA
        if 0 <= at <= len(self.code) - 4:
            return struct.unpack_from(self.E + "I", self.code, at)[0]
        return struct.unpack(self.E + "I", bytes(self.mu.mem_read(pc & 0x1FFFFFFF, 4)))[0]

    def _taken(self, w):
        op, rs, rt = w >> 26, self.r((w >> 21) & 31), self.r((w >> 16) & 31)
        if op == 0x14:
            return rs == rt
        if op == 0x15:
            return rs != rt
        s = sext(rs, 64)
        if op == 0x16:
            return s <= 0
        if op == 0x17:
            return s > 0
        return s < 0 if (w >> 16) & 31 in (2, 0x12) else s >= 0

    def _call_stub(self, off):
        st = self.stubs[off]
        args = tuple(self.r(n) for n in ARG_REGS[:st.args])
        if not st.quiet:
            self.log("CALL", st.name, *(st.view(self, args) if st.view else args))
        off = self.canon.get(off, off)              # scenarios count calls by SGI's offset
        n = self.model.calls.get(off, 0)
        self.model.calls[off] = n + 1
        ret = st.ret
        if callable(ret):
            ret = ret(self, args)
        elif isinstance(ret, (list, tuple)):
            ret = ret[min(n, len(ret) - 1)]
        if self.place:
            ret = self.place.ours_value(ret & M64)  # a stub that hands back SGI's address of a function hands back ours
        self.w(2, ret & M64)
        if st.stop:
            self.stopped = True
            self.done = True
            self.mu.emu_stop()

    def _access(self, w, op):
        name, n, kind = ACCESS[op]
        rs, rt = (w >> 21) & 31, (w >> 16) & 31
        imm = sext(w, 16)
        if rs == 0:
            raise HarnessError("access through the zero register")
        ea = (self.r(rs) + imm) & M64
        if kind in ("l", "c", "f") and ea & (n - 1):
            raise HarnessError("misaligned %s at %#x" % (name, ea))
        discard = False
        if self.board:                      # the board's view of the address: a physical page or an alias of one, or a store that goes nowhere
            ea = self.board.xlate(self, ea, n, kind in ("s", "d", "g", "v"))
            discard = ea is None
            if discard:
                ea = self.board.NOWHERE
        ram = self.model.is_ram(ea) or flash_offset(ea) is not None and kind in ("l", "u", "f", "c")
        if kind in ("l", "c", "f", "u"):
            if rs == 28 and n == 8:
                self.gp_slots.add(ea)
            if not ram:
                # a device read: the scripted value goes into the scratch window for the load to find
                if kind == "u":
                    raise HarnessError("unaligned device read at %#x" % ea)
                v = self.model.dev_read(self, ea, n)
                self.log("DR", ea, n, v)
                self.mu.mem_write(SCRATCH_PHYS, v.to_bytes(n, "big") + bytes(16 - n))
                s = SCRATCH
                old = self.r(rs)
                self.w(rs, (s - imm) & M64)
                self.pend.append(lambda: self.w(rs, old))
            else:
                self._scratch(ea, imm, rs, n)
            if rt and rt == rs and kind != "f":
                self.pend.pop()                 # the load overwrites the base register itself
            return
        # stores
        if kind == "d" or kind == "s":
            v = self.r(rt) & ((1 << (8 * n)) - 1)
        elif kind == "g":
            v = self.mu.reg_read(getattr(mc, "UC_MIPS_REG_F%d" % rt)) & ((1 << (8 * n)) - 1)
        else:
            v = None
        if kind == "v":
            if not ram:
                raise HarnessError("unaligned device write at %#x" % ea)
            self._scratch(ea, imm, rs, n)
            before = self.model.read(ea & ~7, 8)
            self.pend.append(lambda: self._after_unaligned(name, ea, before, rs))
            return
        raw = v.to_bytes(n, "little" if self.little else "big")    # the bytes at ea, in address order
        v = int.from_bytes(raw, "big")                              # logged as a big-endian CPU would move them
        if discard:
            pass
        elif ram:
            if self.stack_lo <= ea < self.sp0 + HOME:
                self.folded += 1
            else:
                self.log("W", ea, n, 0 if any(lo <= ea < hi for lo, hi in self.scn.opaque) else v)
            self.model.write(ea, raw)
            if self.board:
                self.board.after_store(self, ea, raw)
        else:
            self.log("DW", ea, n, 0 if any(lo <= ea < hi for lo, hi in self.scn.opaque) else v)
            if self.scn.on_dev_write:
                self.store_reg = self.r(rt) if kind in ("d", "s") else None     # a device that takes its lane from the whole register
                self.scn.on_dev_write(self, ea, n, v)
        # run the store against scratch, harmlessly
        self.mu.mem_write(SCRATCH_PHYS, bytes(16))
        old = self.r(rs)
        self.w(rs, (SCRATCH + (ea & 7) - imm) & M64)
        self.pend.append(lambda: self.w(rs, old))
        if kind == "d":
            self.pend.append(lambda: self.w(rt, 1))      # sc always succeeds: nothing else runs

    def _after_unaligned(self, name, ea, before, rs):
        after = bytes(self.mu.mem_read(SCRATCH_PHYS, 8))
        if after != before:
            if self.stack_lo <= ea < self.sp0 + HOME:
                self.folded += 1
            else:
                self.log("W", ea, name, after.hex())
            self.model.write(ea & ~7, after)

    def _cop0(self, w, pc, to=None):
        rs, rt, rd, sel = (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31, w & 7
        key = (rd, sel)
        skip = (sel or rd == 7) and rs in (0, 1, 4, 5)     # Unicorn raises on a nonzero select and on register 7: the move is done here and stepped over
        if rs in (0, 1):                                   # mfc0, dmfc0
            v = self.model.cp0_read(key)
            v = sext(v, 32) & M64 if rs == 0 else v & M64
            self.log("MF", rd, sel, v)
            if skip:
                self.w(rt, v)
            elif rt:
                self.pend.append(lambda: self.w(rt, v))
        elif rs in (4, 5):                                 # mtc0, dmtc0
            v = self.r(rt) & (0xFFFFFFFF if rs == 4 else M64)
            self.log("MT", rd, sel, v)
            if key not in self.scn.cp0_keep:
                self.model.cp0[key] = v
            if rt and not skip:                            # keep Unicorn's own CP0 where it is: write what it has
                old = self.r(rt)
                keep = self.mu.reg_read(mc.UC_MIPS_REG_CP0_STATUS) if rd == 12 else 0
                self.w(rt, keep)
                self.pend.append(lambda: self.w(rt, old))
        elif rs >= 16 and (w & 0x3F) == 1:                 # tlbr: the EntryHi/Lo reads that follow come from the script
            self.log("TLBR")
            if self.board:
                self.board.tlbr(self)
        elif rs >= 16 and (w & 0x3F) == 2:                 # tlbwi
            self.log("TLBWI")
            if self.board:
                self.board.tlbwi(self)
        elif rs >= 16 and (w & 0x3F) == 6:                  # tlbwr
            self.log("TLBWR")
        elif rs >= 16 and (w & 0x3F) == 0x18:               # eret: the run ends here with every register on record
            self.log("ERET", *(self.r(n) for n in range(32)))
            self.stopped = self.done = True
            self.mu.emu_stop()
        elif rs >= 16:
            raise HarnessError("CP0 operation %#x (tlb) is not modelled" % (w & 0x3F))
        if skip:
            self.mu.reg_write(mc.UC_MIPS_REG_PC, pc + 4 if to is None else to)   # `to`: the jump a delay-slot move was done for

    # -- running

    def run(self, entry_off, args, sp_args=()):
        mu = self.mu
        for i, a in enumerate(args):
            self.w(ARG_REGS[i], a)
        sp = STACK_TOP - 0x1000
        for i, a in enumerate(sp_args):
            self.model.write(sp + 8 * i, struct.pack(self.E + "Q", a & M64))
        self.sp0 = sp
        self.stack_lo = sp - FRAME_SPAN
        self.w(29, sp)
        self.w(31, SENTINEL)
        for n in SAVED_REGS[:-3]:
            self.w(n, SAVED_PATTERN | n)
        self.w(28, 0x1234000000000000)
        self.w(30, 0x7777000000000030)
        for k, v in self.scn.regs.items():
            if isinstance(k, str) and k[0] == "f" and k[1:].isdigit():
                mu.reg_write(getattr(mc, "UC_MIPS_REG_F%s" % k[1:]), v & M64)
            elif k in ("hi", "lo"):
                mu.reg_write(getattr(mc, "UC_MIPS_REG_%s" % k.upper()), v & M64)
            else:
                self.w(k if isinstance(k, int) else GPR_NAMES[k], v)
        if 29 in self.scn.regs or "sp" in self.scn.regs:
            self.sp0 = self.r(29)
            self.stack_lo = self.sp0 - FRAME_SPAN
        if self.board:
            self.stack_lo = 1 << 64         # a whole stage's stores are all compared: the board's rule says which ranges are not
            self.board.start(self)
        self.start_saved = {n: self.r(n) for n in SAVED_REGS}
        try:
            mu.emu_start(KSEG1 + (entry_off if self.entry_at is not None else self.scn.entry or entry_off), SENTINEL, count=self.scn.budget)
        except UcError as e:
            self.error = self.error or "unicorn: %s at pc %#x" % (e, mu.reg_read(mc.UC_MIPS_REG_PC) & M64)
        for p in self.pend:
            p()
        self.done = self.done or (mu.reg_read(mc.UC_MIPS_REG_PC) & M64) == SENTINEL
        if not self.done and not self.error:
            self.error = "did not return within %d instructions" % self.scn.budget


@dataclass
class Trace:
    events: list
    ret: int
    saved: dict
    out: list
    insns: int
    error: Optional[str]
    returned: bool = True       # false when a stub ended the run: the callee-saved registers say nothing then
    pcs: frozenset = frozenset()    # flash offsets of the instructions the run executed
    gp_slots: frozenset = frozenset()   # addresses the run loaded a doubleword from through $gp
    folded: int = 0             # stores into the stack-frame class, left out of `events`
    result: tuple = ()          # what a board's run ended with (the way it ended, the registers the next stage reads), compared as it is
    rule: object = None         # a board's comparison rule (see stream_compare); None compares the events one for one


_STUB_BASE = {}


def stub_table(scn, functions):
    """Every function start but the one under test and the `real` ones is a stub, as is each other address
    the scenario names (a function pointer it passes in)."""
    held = _STUB_BASE.get(id(functions))
    if held is None or held[0] is not functions:      # the stubs no scenario names are the same for every run on these functions
        held = _STUB_BASE[id(functions)] = (functions, {off: Stub(0, 4, functions[off]) for off in sorted(functions)})
    table = dict(held[1])
    for off, s in scn.stubs.items():
        if not isinstance(s, Stub):
            s = Stub(ret=s)
        table[off] = Stub(s.ret, s.args, s.name or functions.get(off, "fn_%05x" % off), s.view, s.stop, s.quiet)
    for off in (scn.function, *(tuple(functions) if scn.real == "all" else scn.real)):
        table.pop(off, None)
    return table if scn.stubs.keys() <= held[1].keys() else dict(sorted(table.items()))


class Placement:
    """Where a free link put our code: `start` maps SGI's function offsets to our section starts and `reserved` is the
    footprint (at least a stub's 8 bytes) of each section, as sorted (lo, hi)."""

    def __init__(self, start, reserved, sizes, lengths=None, strict=False, data=None, ram_extra=(), labels=None):
        """`strict`: the rebuild is laid out as its own (the O2's), so an SGI function it has no counterpart of is not stubbed
        where the rebuild has code at that address. `data` maps the rebuild's data symbols to (address, size), `ram_extra` the
        windows its statics sit in. `labels` maps the offset of each label our code exports (`rb_fn_<function>_at_<offset>`) to SGI's offset
        for it, so a label at a function's end, which no section range holds, still compares as SGI's."""
        self.start, self.reserved, self.fns, self.size, self.strict = start, sorted(reserved), sorted(sizes), sizes, strict
        self.data, self.ram_extra, self.labels = data or {}, tuple(ram_extra), labels or {}
        self.inverse = sorted((o, o + (lengths or {}).get(f, 0), f) for f, o in start.items())

    def ours(self, off):
        """Our address for SGI's `off`: the function's new start plus the distance into it (an address in no rebuilt function stays)."""
        i = bisect.bisect_right(self.fns, off) - 1
        f = self.fns[i] if i >= 0 else None
        return self.start[f] + off - f if f in self.start and off < f + self.size[f] else off

    def sgi_value(self, v):
        """`v` with a flash address of our code taken back to SGI's address for it, so a pointer our code passes or stores
        (a string it keeps in its own section, a callback) compares with SGI's run through the map; anything else is as it was.
        The 32-bit physical form counts too: a lui and daddiu leave it in a scratch register."""
        for base in (*FLASH_ALIASES, FLASH_PA):
            if isinstance(v, int) and 0 <= v - base < FLASH:
                if v - base in self.labels:
                    return base + self.labels[v - base]
                i = bisect.bisect_right(self.inverse, (v - base, FLASH, 0)) - 1
                if i >= 0 and v - base < self.inverse[i][1]:
                    return base + self.inverse[i][2] + (v - base - self.inverse[i][0])
        return v

    def sgi_offset(self, v):
        """`v`, a flash offset in one of our functions, as SGI's offset for it; anything else is as it was."""
        i = bisect.bisect_right(self.inverse, (v, FLASH, 0)) - 1
        return self.inverse[i][2] + v - self.inverse[i][0] if i >= 0 and v < self.inverse[i][1] else v

    def ours_value(self, v, stubs=()):
        """`v` with SGI's address for a function's entry, or for a stub the scenario names (a callback the scenario hands
        over), turned into our address for it, as the free link's relocation does for a pointer in the data; anything else
        is as it was."""
        for base in FLASH_ALIASES:
            if isinstance(v, int) and (v - base in self.start or v - base in stubs):
                return base + self.ours(v - base)
        return v

    def sym(self, name):
        """The rebuild's address of a data symbol, as the 64-bit register form of a KSEG address."""
        if name not in self.data:
            raise HarnessError("the rebuild has no data symbol %s" % name)
        a = self.data[name][0]
        return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a

    def _ours_list(self, v):
        """A scenario's `ours_*` list: called with the placement if it is a function, a symbol name in an address put in its place."""
        v = v(self) if callable(v) else v
        return [(self.sym(a) if isinstance(a, str) else a, *rest) for a, *rest in v]

    def ours_scenario(self, scn):
        """`scn` with each 64-bit argument, register, `init` and `patch` doubleword that is SGI's address of a function's entry
        or of one of its stubs moved to ours (where the stub runs)."""
        mv = lambda v: self.ours_value(v, scn.stubs)
        init = [(a, struct.pack(">Q", mv(struct.unpack(">Q", b)[0]))) if len(b) == 8 else (a, b) for a, b in scn.init]
        patch = [(a, struct.pack(">Q", mv(struct.unpack(">Q", b)[0]))) if len(b) == 8 else (a, b) for a, b in scn.patch]

        def dev(v):     # a scripted device word: an address, or its complement (a check word)
            if isinstance(v, (list, tuple)):
                return [dev(x) for x in v]
            if not isinstance(v, int) or v < 0 or v > M64:
                return v
            c = mv(~v & M64)
            return mv(v) if mv(v) != v else ~c & M64 if c != ~v & M64 else v
        if scn.ours_init is not None:
            init = [(a, b) for a, b in self._ours_list(scn.ours_init)]
        ours_args = scn.args if scn.ours_args is None else scn.ours_args(self) if callable(scn.ours_args) else scn.ours_args
        ram = list(scn.ram) + self._ours_list(scn.ours_ram if scn.ours_ram is not None else []) + list(self.ram_extra)
        out = scn.out if scn.ours_out is None else self._ours_list(scn.ours_out)
        return dataclasses.replace(scn, init=init, patch=patch, args=tuple(mv(a) for a in ours_args), ram=ram, out=out,
                                   regs={k: mv(v) for k, v in scn.regs.items()},
                                   dev={a: dev(v) for a, v in scn.dev.items()})

    def unbase(self, scn):
        """The (lo, size, SGI's lo) of each of `scn`'s `rebase` blocks, in 32-bit addresses."""
        return [(self.sym(name) & 0xFFFFFFFF, size, stock & 0xFFFFFFFF) for name, stock, size in scn.rebase]

    @staticmethod
    def _unbase_value(v, blocks):
        """An int, or a byte string, tuple or event of them, with each address in a rebuilt block put at SGI's place for it."""
        if isinstance(v, bool):
            return v
        if isinstance(v, int) and v >= 0:
            lo32 = v & 0xFFFFFFFF
            for lo, size, to in blocks:
                if lo <= lo32 < lo + size:
                    return (v & ~0xFFFFFFFF) | ((lo32 - lo + to) & 0xFFFFFFFF)
            return v
        if isinstance(v, tuple):
            return tuple(Placement._unbase_value(x, blocks) for x in v)
        if isinstance(v, bytes):
            out = bytearray(v)
            for i in range(0, len(v) - 3, 4):
                w = struct.unpack_from(">I", v, i)[0]
                struct.pack_into(">I", out, i, Placement._unbase_value(w, blocks))
            return bytes(out)
        return v

    def align(self, stock, ours, scn=None):
        """`ours` with each value that differs from SGI's run's in the same place, and is our code's address for it, put back
        to SGI's. A value that agrees stays, so a scenario's own flash-shaped constant is never rewritten. The place may be
        an int or a flash offset (a function pointer kept as a 32-bit word), the complement of an address (a check word), a
        16-digit hex string (a record's field a view read) or inside a tuple."""
        m64 = (1 << 64) - 1

        def back(v):
            if isinstance(v, int) and 0 <= v < FLASH:
                return self.sgi_offset(v)
            if isinstance(v, str) and len(v) == 16:
                try:
                    return "%016x" % self.sgi_value(int(v, 16))
                except ValueError:
                    return v
            return self.sgi_value(v)

        def fix(a, b):
            if isinstance(a, tuple) and isinstance(b, tuple) and len(a) == len(b):
                return tuple(fix(x, y) for x, y in zip(a, b))
            if isinstance(a, bytes) and isinstance(b, bytes) and a != b and len(a) == len(b):
                # a buffer (a record a call gets, a region a scenario reads back): each doubleword, at any offset, that holds
                # our address where SGI's run has SGI's
                out, i = bytearray(b), 0
                while i + 8 <= len(b):
                    w = struct.unpack_from(">Q", b, i)[0]
                    if b[i:i + 8] != a[i:i + 8] and struct.pack(">Q", self.sgi_value(w)) == a[i:i + 8]:
                        out[i:i + 8] = a[i:i + 8]
                        i += 8
                    else:
                        i += 1
                return bytes(out)
            if a == b:
                return b
            if back(b) == a:
                return a
            if isinstance(a, int) and isinstance(b, int) and self.sgi_value(m64 ^ b) == m64 ^ a:
                return a
            return b
        blocks = self.unbase(scn) if scn is not None and scn.rebase else []
        if blocks:      # the rebuild's own copy of a block SGI keeps elsewhere: its addresses and the pointers inside it, as SGI's
            ub = lambda v: self._unbase_value(v, blocks)
            ours = dataclasses.replace(ours, events=[ub(e) for e in ours.events], ret=ub(ours.ret), saved={k: ub(v) for k, v in ours.saved.items()},
                                       out=[ub(o) for o in ours.out])
        ev = [tuple(fix(x, y) for x, y in zip(e, f)) + f[len(e):] if len(e) <= len(f) else f for e, f in zip(stock.events, ours.events)]
        ev += ours.events[len(ev):]
        saved = {k: fix(stock.saved.get(k), v) for k, v in ours.saved.items()}
        return dataclasses.replace(ours, events=ev, ret=fix(stock.ret, ours.ret), saved=saved, out=[fix(a, b) for a, b in zip(stock.out, ours.out)] + ours.out[len(stock.out):])

    def covered(self, lo, hi):
        i = bisect.bisect_right(self.reserved, (hi, 0)) - 1
        return any(b > lo and a < hi for a, b in self.reserved[max(0, i - 1):i + 1])


# Ports whose little-endian image keeps the global pointer table in the CPU's order (freelink.PORTS); a scenario that puts a table in RAM
# writes SGI's bytes. The little-endian run needs the doublewords SGI's run loaded through $gp reversed, as freelink.py stores the flash's.
GP_CPU_ORDER = {"ip27": True, "ip35": True}


# A little-endian rebuild reverses every wider access in software (a call and a dozen instructions each), so a scenario's instruction budget,
# a guard against a runaway, is this many times larger for it.
LE_BUDGET = 16


def run_one(image, scn, functions, little=False, data=None, place=None, gp_slots=frozenset()):
    """Run `scn` on `image`. With `little`, the CPU is little-endian and `image` holds its instruction words;
    `data` is then the flash as bytes in address order (what loads read). With `place`, `image` is a free link: every
    stub and the code under test are at our addresses, and each stub is also at SGI's, which a scenario may pass as a pointer."""
    if place:
        scn = place.ours_scenario(scn)
    if little:
        scn = dataclasses.replace(scn, budget=scn.budget * LE_BUDGET)
    if little and GP_CPU_ORDER.get(PROFILE) and gp_slots:
        scn = dataclasses.replace(scn, gp_reverse=frozenset(gp_slots),
                                  init=[(a, b[::-1] if len(b) == 8 and a in gp_slots else b) for a, b in scn.init])
    if scn.wordpatch:
        image = patch_words(image, scn.wordpatch)
        data = None if data is None else patch_words(data, scn.wordpatch)
    if little and GP_CPU_ORDER.get(PROFILE) and gp_slots and scn.patch:
        # a doubleword patched over a slot the code loads through $gp is stored as the CPU reads it
        scn = dataclasses.replace(scn, patch=[(o, b[::-1] if len(b) == 8 and 0xC00000001FC00000 + o in gp_slots else b) for o, b in scn.patch])
    if scn.patch or scn.xorpatch:
        was, hit = image if data is None else data, set()
        data = bytearray(was)       # a patch is data: a flag word, not an instruction
        for off, b in ((place.ours(o), b) for o, b in scn.patch) if place else scn.patch:
            data.extend(b"\xff" * (off + len(b) - len(data)))   # a patch past the image's end lands there, not at its tail
            data[off:off + len(b)] = b
            hit.update(range(off & ~3, off + len(b), 4))
        for off, mask in scn.xorpatch:
            data[off] ^= mask
            hit.add(off & ~3)
        if little:
            # the fetched copy of a patched word, ours as stored or SGI's reversed, is patched too: x01.pad_000b0's checksum byte runs as code
            image = bytearray(image)
            for at in sorted(a for a in hit if a + 4 <= min(len(image), len(was))):
                if image[at:at + 4] in (was[at:at + 4], was[at:at + 4][::-1]):
                    image[at:at + 4] = data[at:at + 4] if image[at:at + 4] == was[at:at + 4] else data[at:at + 4][::-1]
        if not little:
            image, data = data, None
    stubs, nowrite, canon, entry = stub_table(scn, functions), None, None, scn.function
    if place:
        moved, nowrite, canon = {}, set(), {}
        for off, st in stubs.items():
            to = place.ours(off)
            if place.strict and to == off and off not in place.start and off not in scn.stubs and place.covered(off, off + 8):
                continue                # SGI's function with no counterpart: the rebuild's own code is there
            if to + 4 == place.ours(scn.entry or scn.function) or to + 4 in {place.ours(r) for r in (() if scn.real == "all" else scn.real)}:
                nowrite.add(to)         # a 4-byte function's stub would overwrite the first word of the code that follows it
            moved[to] = st
            canon[to] = off
            if to != off and not place.covered(off, off + 8):
                moved.setdefault(off, st)
        stubs, entry = moved, place.ours(scn.entry or scn.function)
    m = Machine(image, scn, stubs, little, data, nowrite, canon)
    if place:
        m.entry_at = entry
        m.place = place
    m.run(entry, scn.args, scn.sp_args)
    out = [bytes(m.model.read(a, n)) for a, n in scn.out]
    if scn.out_view:
        out = scn.out_view(m.model, out)
    out += [m.mu.reg_read(getattr(mc, "UC_MIPS_REG_F%d" % n)).to_bytes(8, "big") for n in scn.fout]
    saved = {n: m.r(n) for n in SAVED_REGS}
    saved = {n: v for n, v in saved.items() if v != m.start_saved[n] or n == 29}
    mask = (1 << scn.ret_bits) - 1
    saved = {n: v for n, v in saved.items() if n != 29}
    t = Trace(m.events, m.r(2) & mask, saved if not m.stopped else {}, out, m.insns, m.error, pcs=frozenset(m.pcs), gp_slots=frozenset(m.gp_slots), folded=m.folded,
              result=m.board.result(m) if m.board else (), rule=m.board.rule if m.board else None)
    m.mu._Uc__finalizer()        # Unicorn's callbacks keep the emulator in a cycle until the next collection; close it now (16 workers held gigabytes)
    m.model = m.code = None
    return t


def patch_words(image, patches):
    """`image` with each (lo, hi, old, new) of `patches` applied: the big-endian words equal to `old` in lo..hi become `new`."""
    out = bytearray(image)
    for lo, hi, old, new in patches:
        for at in range(lo, min(hi, len(out)) & ~3, 4):
            if struct.unpack_from(">I", out, at)[0] == old:
                struct.pack_into(">I", out, at, new)
    return bytes(out)


def fmt(e):
    k = e[0]
    if k in ("DR", "DW", "W") and len(e) == 4:
        a, n, v = e[1:]
        return "%s %#x w%s %s" % (k, a, n, "%#x" % v if isinstance(v, int) else v)
    if k == "CALL":
        return "CALL %s(%s)" % (e[1], ", ".join("%#x" % x if isinstance(x, int) else repr(x) for x in e[2:]))
    if k in ("MF", "MT"):
        return "%s c%d.%d %#x" % (k, e[1], e[2], e[3])
    if k == "C":
        return "C op %#x at %#x" % (e[1], e[2])
    if k in ("CF", "CT"):
        return "%s fcr%d %#x" % (k, e[1], e[2])
    if k == "ERET":
        return "ERET " + " ".join("%x" % x for x in e[1:])
    if k == "END":
        return "END at %#x" % e[1]
    if k in ("TLBWI", "TLBR", "S"):
        return k
    return " ".join("%#x" % x if isinstance(x, int) and x > 9 else str(x) for x in e)


def fold_stores(stores):
    """Runs of three or more stores of one width at a constant address stride and value step become one record (width, address,
    stride, count, value, step), as tools/compare/promtrace.py does, so a fill is compared as a fill."""
    items = list(stores)
    i = 0
    while i < len(items):
        w, a, v = items[i]
        j = i + 1
        if j + 1 < len(items) and items[j][0] == w and items[j + 1][0] == w:
            stride, step = items[j][1] - a, items[j][2] - v
            if items[j + 1][1] - items[j][1] == stride and items[j + 1][2] - items[j][2] == step:
                j += 2
                while j < len(items) and items[j][0] == w and items[j][1] - items[j - 1][1] == stride and items[j][2] - items[j - 1][2] == step:
                    j += 1
                yield (w, a, stride, j - i, v, step)
                i = j
                continue
        yield (w, a, 0, 1, v, 0)
        i += 1


def fmt_run(run):
    w, a, stride, count, v, step = run
    if count == 1:
        return "%d-byte store %#x <- %#x" % (w, a, v)
    return "%d x %d-byte stores from %#x stride %d, value %#x step %d" % (count, w, a, stride, v, step)


def requests(events, rule):
    """A whole stage's events as its requests: the ones that reach the board or the CPU, with consecutive reads of one register as one
    (and, for a timer, reads with only stores between), a read's value left out, and CP0 and TLB reads, which only move values, dropped."""
    out, last = [], None
    for e in events:
        if e[0] in ("MF", "TLBR"):
            continue
        if e[0] == "DR":
            prev = last if e[1] in rule.time else out[-1] if out else None
            if prev is not None and prev[:3] == e[:3]:
                continue
            e = e[:3]
        out.append(e)
        if e[0] != "W":
            last = e
    return [e for e in out if e[0] != "W"]


def stream_compare(stock, ours):
    """A whole stage's runs by the old post1 harness's rule: the ordered requests, then the stores outside the ranges the rule sets aside
    (a rebuild's call frames and the copies of its own code), then how the run ended."""
    rule = stock.rule
    d = []
    ra, rb = requests(stock.events, rule), requests(ours.events, rule)
    i = next((k for k, (x, y) in enumerate(zip(ra, rb)) if x != y), None)
    if i is None and len(ra) != len(rb):
        i = min(len(ra), len(rb))
    if i is not None:
        d.append("requests: first difference at %d (stock %d, rebuilt %d)" % (i, len(ra), len(rb)))
        d += ["    " + fmt(t) for t in ra[max(0, i - 3):i]]
        d.append("  stock %s" % (fmt(ra[i]) if i < len(ra) else "(ends)"))
        d.append("  rebuilt %s" % (fmt(rb[i]) if i < len(rb) else "(ends)"))

    def stores(t):
        kept = []
        for e in t.events:
            if e[0] != "W":
                continue
            _, ea, n, v = e
            pa = rule.pa(ea)
            if any(lo <= pa and pa + n <= hi for lo, hi in rule.skip):
                continue
            kept.append((n, pa, 0 if any(lo <= pa and pa + n <= hi for lo, hi in rule.novalue) else v))
        return list(fold_stores(kept))
    sa, sb = stores(stock), stores(ours)
    if sa != sb:
        k = next((k for k, (x, y) in enumerate(zip(sa, sb)) if x != y), min(len(sa), len(sb)))
        d.append("ram stores: first difference at record %d (stock %d, rebuilt %d)" % (k + 1, len(sa), len(sb)))
        d += ["  stock %s" % fmt_run(r) for r in sa[max(0, k - 2):k + 3]]
        d += ["  rebuilt %s" % fmt_run(r) for r in sb[max(0, k - 2):k + 3]]
    if stock.result != ours.result:
        d.append("outcome: stock %s, rebuilt %s" % (stock.result, ours.result))
    return d


def compare(stock, ours):
    """The differences between two traces, each a line: empty when the runs are equivalent."""
    d = []
    for side, t in (("stock", stock), ("rebuilt", ours)):
        if t.error:
            d.append("%s run failed: %s" % (side, t.error))
    if d:
        return d
    if stock.rule:
        return stream_compare(stock, ours)
    n = min(len(stock.events), len(ours.events))
    for i in range(n):
        if stock.events[i] != ours.events[i]:
            d.append("event %d: stock %s, rebuilt %s" % (i, fmt(stock.events[i]), fmt(ours.events[i])))
            break
    else:
        if len(stock.events) != len(ours.events):
            longer, who = (stock, "stock") if len(stock.events) > n else (ours, "rebuilt")
            d.append("%s has %d more events, the first %s" % (who, len(longer.events) - n, fmt(longer.events[n])))
    if stock.ret != ours.ret:
        d.append("return: stock %#x, rebuilt %#x" % (stock.ret, ours.ret))
    for i, (a, b) in enumerate(zip(stock.out, ours.out)):
        if a != b:
            j = next(k for k in range(len(a)) if a[k] != b[k])
            d.append("output %d differs at byte %d: stock %02x, rebuilt %02x" % (i, j, a[j], b[j]))
    if stock.saved != ours.saved:
        d.append("callee-saved registers: stock %s, rebuilt %s" %
                 ({k: hex(v) for k, v in stock.saved.items()}, {k: hex(v) for k, v in ours.saved.items()}))
    return d


def load_functions(path):
    fns = {}
    with open(path) as f:
        for line in f:
            if line.startswith("#") or not line.strip():
                continue
            off, size, name = line.split()
            if not name.startswith("data_"):        # inline text is not code: never stubbed or called
                fns[int(off, 16)] = name
    return fns


def hybrid(payload_path, elf_path, functions_path, out_path):
    """Lay the rebuilt ELF's functions over the payload with tools/pack/overlay.py; returns the image bytes."""
    import contextlib
    import io
    import warnings
    ov = _overlay()
    with contextlib.redirect_stdout(io.StringIO()), warnings.catch_warnings():
        warnings.simplefilter("ignore", ResourceWarning)       # overlay.py leaves its files to the garbage collector
        rc = ov.main(["overlay", "--profile", "ip24" if PROFILE == "ip22" else PROFILE, payload_path, elf_path, functions_path, out_path])
    if rc:
        raise HarnessError("overlay refused the ELF")
    with open(out_path, "rb") as f:
        return f.read()


def elf_sections(elf):
    """(name, addr, bytes) of each allocated PROGBITS section with contents of an ELF32 or ELF64 of either byte order,
    and whether it is little-endian."""
    if elf[:4] != b"\x7fELF" or elf[4] not in (1, 2) or elf[5] not in (1, 2):
        raise HarnessError("not an ELF file")
    e, wide = "<" if elf[5] == 1 else ">", elf[4] == 2
    if wide:
        shoff, = struct.unpack_from(e + "Q", elf, 0x28)
        shentsize, shnum, shstrndx = struct.unpack_from(e + "HHH", elf, 0x3A)
        fmt = e + "IIQQQQ"
    else:
        shoff, = struct.unpack_from(e + "I", elf, 0x20)
        shentsize, shnum, shstrndx = struct.unpack_from(e + "HHH", elf, 0x2E)
        fmt = e + "IIIIII"
    hdrs = [struct.unpack_from(fmt, elf, shoff + i * shentsize) for i in range(shnum)]
    stroff = hdrs[shstrndx][4]
    out = []
    for name, typ, flags, addr, off, size in hdrs:
        if flags & 2 and typ == 1 and size:
            end = elf.index(b"\0", stroff + name)
            out.append((elf[stroff + name:end].decode(), addr, elf[off:off + size]))
    return out, e == "<"


def read_known(path):
    """The scenario names in `path`: one per line, blank lines and # comments left out."""
    with open(path) as f:
        return {l.split("#")[0].strip() for l in f if l.split("#")[0].strip()}


def known_outcome(status, name, known):
    """(label to print, whether it fails the run) for a scenario's `status`, given the names that are known to diverge."""
    broken = status in ("diverge", "stale", "unreached")
    if name in known:
        return ("known", False) if broken else ("FIXED", True)    # a fixed one must leave the list
    return (status.upper() if broken else status), broken


def swap_words(b):
    """Each 4-byte word of `b` byte-reversed: the same instructions, stored for the other byte order."""
    b = bytearray(b)
    b.extend(bytes(-len(b) % 4))
    b[0::4], b[1::4], b[2::4], b[3::4] = b[3::4], b[2::4], b[1::4], b[0::4]
    return bytes(b)


def hybrid_le(stock, elf, sizes, cpu_order=None):
    """The little-endian rebuild laid over SGI's payload, as (code, data, overflow): `code` is what the CPU fetches
    (SGI's instruction words reversed, our functions as the ELF has them), `data` the flash in address order (SGI's
    payload with the `cpu_order` window's doublewords reversed, as freelink.py stores them, and the ELF's `.rodata*`;
    a data read of a function sees SGI's bytes, as on the stock side), and
    `overflow` maps a function's offset to the (lo, hi) of its code in the free flash. A function larger than SGI's
    goes to the free flash after the payload with a jump at SGI's address, as a byte-order build must. A
    stub or callee is entered at SGI's address, so only the code moves."""
    if PROFILE in ("io6", "ip24", "ip22"):
        raise HarnessError("little-endian mode serves the Origin PROMs, not %s" % PROFILE)
    secs, little = elf_sections(elf)
    if not little:
        raise HarnessError("hybrid_le wants a little-endian ELF")
    ov = _overlay()
    ov.set_profile(PROFILE)
    data = bytearray(stock)
    if cpu_order:
        _pack("datamap").reverse64(data, *cpu_order)
    code = bytearray(swap_words(stock))
    code.extend(bytes(CODE_LIMIT - len(code)))
    overflow = {}
    jump = lambda to: struct.pack("<II", 2 << 26 | ((KSEG1 + to) & 0x0FFFFFFF) >> 2, 0)
    placed = [(name, ov.flash_offset(addr), blob) for name, addr, blob in secs]
    helper = lambda n: n.startswith(".text.") and ".fn_" not in n       # a compiler-made function: it stays where the link put it
    end = max([len(stock)] + [f + len(b) for n, f, b in placed if ".ovf.fn_" in n or helper(n)])
    free = (end + 15) & ~15
    for name, flash, blob in placed:
        if name.startswith(".rodata"):
            if flash + len(blob) > FLASH:
                raise HarnessError("%s runs past the flash" % name)
            data.extend(b"\xff" * (flash + len(blob) - len(data)))
            data[flash:flash + len(blob)] = blob
        elif helper(name):
            if flash + len(blob) > CODE_LIMIT:
                raise HarnessError("%s runs past the code limit" % name)
            code[flash:flash + len(blob)] = blob
        elif ".ovf.fn_" in name:
            pass
        elif ".fn_" in name:
            off = int(name.rsplit("fn_", 1)[1].split(".")[0], 16)
            if off not in sizes:
                raise HarnessError("%s: no such function in the list" % name)
            size = sizes[off]
            code[off:off + size] = bytes(size)
            if len(blob) <= size:
                code[off:off + len(blob)] = blob
                continue
            if size < 8:
                raise HarnessError("%s: SGI's function has no room for the jump" % name)
            if free < FLASH and free + len(blob) > FLASH - 0x20:        # the run ends at the flash's last words
                free = FLASH
            if free + len(blob) > CODE_LIMIT:
                raise HarnessError("%s: no free code space left for %d bytes" % (name, len(blob)))
            code[free:free + len(blob)] = blob
            code[off:off + 8] = jump(free)
            overflow[off] = (free, free + len(blob))
            free = (free + len(blob) + 15) & ~15
        else:
            raise HarnessError("%s: not a section the little-endian overlay places" % name)
    later = [(n, f, b, int(n.rsplit("fn_", 1)[1].split(".")[0], 16)) for n, f, b in placed if ".ovf.fn_" in n]
    for name, flash, blob, off in later:    # SGI's overflow functions go last: the link put some in the remains of others
        if off not in sizes or flash + len(blob) > CODE_LIMIT:
            raise HarnessError("%s: no such function in the list, or past the code limit" % name)
        if "." not in name.rsplit("fn_", 1)[1]:     # a second piece has no jump of its own
            code[off:off + sizes[off]] = bytes(sizes[off])
    for name, flash, blob, off in later:
        if "." not in name.rsplit("fn_", 1)[1]:
            code[off:off + 8] = jump(flash)
            overflow[off] = (flash, flash + len(blob))
        code[flash:flash + len(blob)] = blob
    top = max(FLASH, end, free)
    return bytes(code[:(top + 0xFFF) & ~0xFFF]), bytes(data), overflow


def _pack(name):
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path.insert(0, os.path.join(here, "..", "pack"))
    return __import__(name)


def _overlay():
    return _pack("overlay")


def rebuilt_offsets(elf_path):
    """Flash offsets of the functions the ELF rebuilds."""
    out = set()
    with open(elf_path, "rb") as f:
        secs, _ = elf_sections(f.read())
    for name, _, _ in secs:
        if ".fn_" in name:
            out.add(int(name.rsplit("fn_", 1)[1].split(".")[0], 16))
    return out


@dataclass
class Outcome:
    scenario: Scenario
    status: str          # pass, identical, diverge, documented, stale, unreached, skip
    detail: list = field(default_factory=list)
    at: int = 0
    stock: Optional[Trace] = None
    ours: Optional[Trace] = None


def reached(scn, trace):
    """The scenario's `reach` entries that no event of the trace satisfies (a prefix of an event, or a function of one)."""
    def hit(r, e):
        return r(e) if callable(r) else e[:len(r)] == tuple(r)
    return [r for r in scn.reach if not any(hit(r, e) for e in trace.events)]


# What a ship build (os-type) adds to a run that SGI's PROM does not make: the events, as fmt prints them, and how many in a row (`(text, count)`),
# or one regular expression per event of the run. The IP27's early check reads the node flash twice before the stock start-up goes on. The IP35's
# looks for the base I/O chip four times (two lookups for each of two table bytes), and on an empty node each lookup is two reads of the board
# records and a call for the local node's number, at addresses that follow the node.
SHIP_INSERTS = {
    "ip27": ("CALL fn_03fec()", 2),
    "ip35": (r"DR 0x[0-9a-f]+2048 w8 0x0", r"DR 0x[0-9a-f]+0014 w4 0x0", r"CALL fn_6b5d0\(\)") * 4,
}


def is_ship(elf):
    """Whether an ELF is a ship build: only that build links the os_type check's module."""
    return b"6ostype" in elf


def without_inserts(ours, stock, insert):
    """`ours` less the declared insertion wherever it first departs from `stock`, repeatedly; the trace unchanged when something
    else departs there. The insertion is its events in a row, never fewer and never in the middle of a run of others."""
    pats = [re.escape(insert[0])] * insert[1] if isinstance(insert[1], int) else list(insert)
    n = len(pats)
    hit = lambda e, k: re.fullmatch(pats[k], fmt(e)) is not None
    ev = list(ours.events)
    while True:
        i = next((k for k in range(min(len(ev), len(stock.events))) if ev[k] != stock.events[k]), None)
        if i is None:
            i = len(stock.events)
        run = ev[i:i + n + 1]
        if len(run) < n or not all(hit(run[k], k) for k in range(n)) or len(run) > n and hit(run[n], 0):
            return dataclasses.replace(ours, events=ev)
        del ev[i:i + n]


def check(scn, stock_img, ours_img, functions, sizes, rebuilt=None, ours_data=None, place=None, stock=None, insert=None, gp_imms=None):
    """Compare SGI's run of `scn` with the rebuild's. With `ours_data`, the rebuild is little-endian: `ours_img`
    is its code and `ours_data` the flash by address; SGI's side stays big-endian. With `place`, `ours_img` is a free link.
    `stock` is SGI's trace of `scn` when it is already known. `insert` is a ship build's declared insertion (SHIP_INSERTS), set aside."""
    little = ours_data is not None
    off, size = scn.function, sizes[scn.function]
    a = stock or run_one(stock_img, scn, functions)
    if rebuilt is not None and off not in rebuilt:      # still prove that the scenario takes its path on SGI's bytes
        miss = reached(scn, a) if not a.error else ["stock run failed: " + a.error]
        if miss:
            return Outcome(scn, "unreached", ["stock run never produced %s" % (miss,)], a)
        return Outcome(scn, "skip", ["fn_%05x is SGI's bytes in this ELF (not rebuilt); the scenario's path runs on them" % off], a)
    gp = scn.regs.get("gp")
    # the slots the function's own code loads through $gp, which SGI's code may not (it builds the address); the free image stores them in the CPU's order
    slots = a.gp_slots | {gp + i for i in (gp_imms or {}).get(scn.function, ())} if gp else a.gp_slots
    b = run_one(ours_img, scn, functions, little, ours_data, place, slots)
    if place:
        b = place.align(a, b, scn)
    miss = reached(scn, a) if not a.error else []
    if miss:
        return Outcome(scn, "unreached", ["stock run never produced %s" % (miss,)], a, b)
    diff = compare(a, b)
    if diff and insert and not b.error:
        extra = without_inserts(b, a, insert)
        if len(extra.events) < len(b.events) and not compare(a, extra):
            diff = []
    expect = scn.expect_divergence
    if diff and expect:
        return Outcome(scn, "documented", diff, a, b)
    if diff:
        return Outcome(scn, "diverge", diff, a, b)
    if expect:
        return Outcome(scn, "stale", ["documented divergence no longer occurs: " + expect], a, b)
    # a little-endian rebuild reverses values SGI's code does not, so it cannot retire SGI's count
    if scn.same_count and not little and a.insns != b.insns:
        return Outcome(scn, "diverge", ["instructions retired: %d stock, %d rebuilt" % (a.insns, b.insns)], a, b)
    at = place.ours(off) if place else off
    same = (swap_words(stock_img[off:off + size]) if little else stock_img[off:off + size]) == ours_img[at:at + size]
    return Outcome(scn, "identical" if same else "pass", [], a, b)


_WORK = None


def default_jobs():
    """IP27PROM_JOBS worker processes, else one per CPU up to 16."""
    given = os.environ.get("IP27PROM_JOBS", "")
    return int(given) if given.isdigit() and int(given) > 0 else min(16, len(os.sched_getaffinity(0)))


def _work(i):
    fn, items = _WORK
    return fn(items[i])


def pmap(fn, items, jobs=None, chunk=None):
    """[fn(x) for x in items], over forked workers that share the session and the scenarios as they are now. The results travel back
    by pickle, so they must be small; a scenario (it holds functions) cannot. Workers take `chunk` items at a time from one queue, so a few
    long items cannot leave the rest of the workers idle behind a fixed share."""
    import multiprocessing
    global _WORK
    jobs = default_jobs() if jobs is None else jobs
    if jobs <= 1 or len(items) < 2:
        return [fn(x) for x in items]
    _WORK = (fn, items)
    try:
        with multiprocessing.get_context("fork").Pool(min(jobs, len(items))) as pool:
            return pool.map(_work, range(len(items)), chunksize=chunk or max(1, len(items) // (jobs * 64)))
    finally:
        _WORK = None


@dataclass
class Counts:
    """What an outcome keeps of a trace when it comes back from a worker."""
    insns: int
    folded: int


def check_all(session, scenarios, jobs=None):
    """session.check of each scenario, in order, over worker processes: the outcomes with each trace cut down to its Counts.
    SGI's traces come from the stock cache when it has them, and what the workers had to run is kept for the next run."""
    session.load_stock(scenarios)

    def one(scn):
        o = session.check(scn)
        uid = session.uid(scn)
        fresh = session.fresh.pop(uid, None)
        if fresh:        # keep_stock has it; a worker holding every trace it ran needs gigabytes
            session.stock_traces.pop(uid, None)
            session.ran.pop(uid, None)
        return (o.status, o.detail, o.at, o.stock and Counts(o.stock.insns, o.stock.folded), o.ours and Counts(o.ours.insns, o.ours.folded), fresh)
    results = pmap(one, scenarios, jobs)
    session.keep_stock(scenarios, [r[5] for r in results])
    return [Outcome(scn, *r[:5]) for scn, r in zip(scenarios, results)]


def load_sizes(path):
    sizes = {}
    with open(path) as f:
        for line in f:
            if line.startswith("#") or not line.strip():
                continue
            off, size, _ = line.split()
            sizes[int(off, 16)] = int(size, 16)
    return sizes


STOCK_CACHE_KIND = "promdiff-stock"
STOCK_CACHE_FORMAT = "1"


def stock_cache_key(profile, payload, functions_path, names, here=None):
    """What SGI's side of a run depends on: the image, the scenarios and the code that runs them, and the emulator. The sources of the
    modules loaded from this directory stand for the scenarios (they import one another's helpers), so any edit to one is a new key."""
    import hashlib
    import unicorn
    here = os.path.realpath(here or os.path.dirname(os.path.abspath(__file__)))
    h = hashlib.sha256()
    for part in (STOCK_CACHE_FORMAT, profile, unicorn.__version__, "%d.%d" % sys.version_info[:2], hashlib.sha256(payload).hexdigest(), "\n".join(names)):
        h.update(part.encode() + b"\0")
    with open(functions_path, "rb") as f:
        h.update(f.read() + b"\0")
    for k in sorted(k for k in os.environ if k.startswith("IP24_")):
        h.update(("%s=%s\0" % (k, os.environ[k])).encode())
    files = {}
    for m in list(sys.modules.values()):
        path = getattr(m, "__file__", None)
        if path and os.path.realpath(path).startswith(here + os.sep) and not os.path.basename(path).startswith("test_") and os.path.basename(path) != "run.py":
            files[os.path.basename(path)] = path
    for name, path in sorted(files.items()):
        with open(path, "rb") as f:
            h.update(name.encode() + b"\0" + f.read() + b"\0")
    return h.hexdigest()


def _buildcache():
    import importlib.machinery
    import importlib.util
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "buildcache", "buildcache")
    loader = importlib.machinery.SourceFileLoader("buildcache", path)
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("buildcache", loader))
    loader.exec_module(mod)
    return mod


class StockCache:
    """SGI's traces, one file per key in the shared build cache (tools/buildcache): SGI's bytes never change, so a run of a scenario
    on them is the same every time. IP27PROM_STOCK_CACHE=off, or a build without a cache, runs them every time."""

    def __init__(self, directory=None):
        self.bc = None
        if os.environ.get("IP27PROM_STOCK_CACHE") != "off":
            try:
                self.bc = _buildcache()
                self.dir = directory if directory is not None else self.bc.cache_dir()
            except Exception:
                self.dir = None
            if not self.dir:
                self.bc = None

    def load(self, key):
        import pickle
        if not self.bc:
            return None
        payload = self.bc.find(self.dir, STOCK_CACHE_KIND, key)
        try:
            with open(payload / "stock.pkl", "rb") as f:
                traces = pickle.load(f)
        except Exception:        # a missing, torn or foreign entry is a miss
            return None
        self.bc.touch(self.dir, STOCK_CACHE_KIND, key)
        return traces

    def save(self, key, traces):
        import pickle
        import shutil
        import tempfile
        if not self.bc:
            return
        kind = os.path.join(self.dir, STOCK_CACHE_KIND)
        stage = None
        try:
            os.makedirs(kind, exist_ok=True)
            stage = tempfile.mkdtemp(prefix=".stage-", dir=kind)
            with open(os.path.join(stage, "stock.pkl"), "wb") as f:
                pickle.dump(traces, f, protocol=pickle.HIGHEST_PROTOCOL)
            self.bc.publish(self.dir, STOCK_CACHE_KIND, key, stage, move=True)
        except Exception:        # the cache is only a speed-up
            pass
        finally:
            if stage:
                shutil.rmtree(stage, ignore_errors=True)


IMM_OPS = {0x09, 0x19, 0x0D, 0x0C, 0x0E, 0x0A, 0x0B, 0x0F}      # addiu daddiu ori andi xori slti sltiu lui


class Session:
    """A payload and a rebuilt ELF, ready to check scenarios."""

    def __init__(self, payload_path, elf_path, functions_path, hybrid_path, free=False):
        """With `free`, the ELF is a free link (build.sh --layout free): the image is tools/pack/freelink.py's, with SGI's
        data, our code where the link put it and every code pointer rewritten, and each scenario runs on it."""
        self.place = None
        self.functions_path = functions_path
        self.stock_traces = {}              # scenario name -> SGI's trace, from the cache or from a run in this process
        self.fresh = {}                     # the ones this process ran, for the cache
        self.ran = {}                       # name -> the scenario that this process ran it for: a trace is only reused for that object
        self.stock_key = None
        self.uid_of = {}                    # id of a scenario -> its name in the cache
        self.gp_imms = None                 # function offset -> the offsets from $gp of the doublewords its code loads (a little-endian free link)
        if PROFILE in ("ip32", "ip32fw"):
            self.o2(payload_path, elf_path, functions_path)
            return
        with open(payload_path, "rb") as f:
            self.stock = f.read()
        with open(elf_path, "rb") as f:
            raw = f.read()
        _, self.little = elf_sections(raw)
        self.insert = SHIP_INSERTS.get(PROFILE) if is_ship(raw) else None
        self.functions = load_functions(functions_path)
        self.sizes = load_sizes(functions_path)
        self.rebuilt = rebuilt_offsets(elf_path)
        self.ovf = {}                       # function offset -> (lo, hi) of its code in the flash tail
        self.ours_data = None               # a little-endian rebuild's flash by address; `ours` is then its code
        if free:
            self.free_link(elf_path, functions_path)
            return
        if self.little:
            freelink = _pack("freelink")
            window = None
            if freelink.PORTS.get(PROFILE, {}).get("gp_cpu_order"):
                window = freelink.World(PROFILE, os.path.dirname(os.path.abspath(functions_path))).cpu_order_window("<")
            with open(elf_path, "rb") as f:
                self.ours, self.ours_data, self.ovf = hybrid_le(self.stock, f.read(), self.sizes, window)
            return
        self.ours = hybrid(payload_path, elf_path, functions_path, hybrid_path)
        with open(hybrid_path + ".ovf") as f:
            for line in f:
                lo, hi, off = (int(x, 16) for x in line.split())
                self.ovf[off] = (lo, hi)

    def o2(self, unpack, build, functions_path):
        """The O2: `unpack` is promkit's unpack of SGI's image and `build` the directory of the rebuilt stages (o2image.py)."""
        import o2image
        self.little = False
        self.insert = None
        self.functions = load_functions(functions_path)
        self.sizes = load_sizes(functions_path)
        if PROFILE == "ip32fw":
            self.stock, self.ours = o2image.fw_images(unpack, build)
            start, reserved, lengths = o2image.fw_placement(build, self.sizes)
            data, ram_extra = o2image.fw_data(build)
        else:
            data, ram_extra = {}, ()
            self.stock, self.ours, stages = o2image.images(unpack, build)
            start, reserved, lengths = o2image.placement(build, stages, self.sizes)
        self.rebuilt = set(start)
        self.ovf = {fn: (to, to + lengths[fn]) for fn, to in start.items()}
        self.ours_data = None
        self.place = Placement(start, reserved, self.sizes, lengths, strict=True, data=data, ram_extra=ram_extra)

    def free_link(self, elf_path, functions_path):
        sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "pack"))
        import freelink
        with open(elf_path, "rb") as f:
            elf = f.read()
        world = freelink.World(PROFILE, os.path.dirname(os.path.abspath(functions_path)))
        image, mt = freelink.build_image(world, self.stock, elf)
        labels = {e.ours + o: e.sgi + int(n.rsplit("_at_", 1)[1], 16) for e in freelink.read_map(mt) for n, o in e.labels.items()}
        secs, _, _ = freelink.elf_sections(elf)
        mains = freelink.main_sections(secs)
        if self.little:
            # the flash by address is the image (SGI's data as SGI stores it, the global pointer table and our code as the CPU does); the CPU
            # fetches our code as it is and SGI's instruction words reversed, as in hybrid_le
            code = bytearray(swap_words(image))
            for s in secs:
                if s.kind or s.name == freelink.HELPERS:
                    code[s.off:s.end] = image[s.off:s.end]
            self.ours, self.ours_data = bytes(code), image
            if GP_CPU_ORDER.get(PROFILE):
                self.gp_imms = {}
                for s in freelink.text_sections(secs):
                    words = struct.unpack("<%dI" % (len(s.data) // 4), s.data[:len(s.data) // 4 * 4])
                    self.gp_imms.setdefault(s.fn, set()).update(sext(w, 16) for w in words if w >> 26 == 0x37 and w >> 21 & 31 == 28)
        else:
            self.ours = image
        self.ovf = {fn: (s.off, s.end) for fn, s in mains.items()}
        self.place = Placement({fn: s.off for fn, s in mains.items()}, [(s.off, max(s.end, s.off + 8)) for s in freelink.text_sections(secs)], self.sizes,
                              {fn: len(s.data) for fn, s in mains.items()}, labels=labels)

    def uids(self, scenarios):
        """A name for each scenario that no other in the list has: a repeated name takes the count of its occurrences."""
        seen, out = {}, []
        for scn in scenarios:
            seen[scn.name] = n = seen.get(scn.name, 0) + 1
            out.append(scn.name if n == 1 else "%s#%d" % (scn.name, n))
        return out

    def uid(self, scn):
        return self.uid_of.get(id(scn), scn.name)

    def load_stock(self, scenarios):
        """Fetch SGI's traces for exactly these scenarios from the stock cache, when it has them."""
        names = self.uids(scenarios)
        self.uid_of = {id(scn): n for scn, n in zip(scenarios, names)}
        self.stock_key = stock_cache_key(PROFILE, self.stock, self.functions_path, names)
        got = StockCache().load(self.stock_key)
        if got and set(got) == set(names):
            self.stock_traces.update(got)

    def keep_stock(self, scenarios, fresh):
        """Merge the traces workers ran and, when the cache lacked some, keep the whole set under the key load_stock made."""
        ran = [t for t in fresh if t is not None]
        for name, trace in ran:
            self.stock_traces[name] = trace
        names = [self.uid(scn) for scn in scenarios]
        if ran and self.stock_key and all(n in self.stock_traces for n in names):
            StockCache().save(self.stock_key, {n: self.stock_traces[n] for n in names})

    def stock_trace(self, scn):
        """SGI's trace of `scn`: known already, or run once here."""
        name = self.uid(scn)
        t = self.stock_traces.get(name)
        if t is None or self.ran.get(name, scn) is not scn:
            t = self.stock_traces[name] = run_one(self.stock, scn, self.functions)
            self.ran[name] = scn
            self.fresh[name] = (name, dataclasses.replace(t, pcs=frozenset()))
        return t

    def check(self, scn):
        if self.little and scn.entry and scn.function in self.ovf and (self.place is None or self.ovf[scn.function][1] - self.ovf[scn.function][0] != self.sizes[scn.function]):
            # the entry offset is SGI's; the little-endian function is longer, so the same instruction is elsewhere
            a = self.stock_trace(scn)
            miss = reached(scn, a) if not a.error else ["stock run failed: " + a.error]
            if miss:
                return Outcome(scn, "unreached", ["stock run never produced %s" % (miss,)], a)
            return Outcome(scn, "skip", ["fn_%05x moved in the little-endian build; entry %#x is SGI's offset" % (scn.function, scn.entry)], a)
        return check(scn, self.stock, self.ours, self.functions, self.sizes, self.rebuilt, self.ours_data, self.place, self.stock_trace(scn), self.insert, self.gp_imms)

    def mutation_sites(self, scn):
        """The flash offsets of the immediates of `scn`'s function that a mutation changes (stack-pointer adjustments are left alone)."""
        off, size = scn.function, self.sizes[scn.function]
        if off not in self.rebuilt:
            return []
        lo, hi = self.ovf.get(off, (off, off + size))
        e = "<" if self.little else ">"
        out = []
        for at in range(lo, hi, 4):
            w = struct.unpack(e + "I", self.ours[at:at + 4])[0]
            op, rs, rt = w >> 26, (w >> 21) & 31, (w >> 16) & 31
            if op in IMM_OPS and not (rs == 29 and rt == 29) and w & 0xFFFF != 0xFFFF:
                out.append(at)
        return out

    def mutation(self, scn, at):
        """Check `scn` against a copy of the rebuilt image with the immediate at `at` changed; a divergence means the scenario sees the change."""
        e = "<" if self.little else ">"
        w = struct.unpack(e + "I", self.ours[at:at + 4])[0]
        m = bytearray(self.ours)
        m[at:at + 4] = struct.pack(e + "I", (w & ~0xFFFF) | ((w + 1) & 0xFFFF))
        o = check(scn, self.stock, bytes(m), self.functions, self.sizes, self.rebuilt, self.ours_data, self.place, self.stock_trace(scn), self.insert, self.gp_imms)
        o.detail = ["imm at %#x" % at] + o.detail
        o.at = at
        return o

    def mutations(self, scn):
        """Check `scn` against copies of the rebuilt image with one immediate of the function changed in turn."""
        return [self.mutation(scn, at) for at in self.mutation_sites(scn)]

    def unreached(self, scenarios):
        """{function offset: [flash offsets of its instructions no scenario's stock run executed]}, over the scenarios given."""
        seen = {}
        for scn in scenarios:
            seen.setdefault(scn.function, set()).update(run_one(self.stock, scn, self.functions).pcs)
        return {f: [a for a in range(f, f + self.sizes[f], 4) if a not in pcs] for f, pcs in seen.items()}

    def mutation_report(self, scenarios, only=None):
        """{function offset: (immediates changed, immediates some scenario noticed)} over the scenarios given,
        limited to the offsets in `only` when it is given. Each immediate of each scenario is a task of its own, so one slow
        scenario's mutations spread over the workers."""
        scenarios = [scn for scn in scenarios if only is None or scn.function in only]
        self.load_stock(scenarios)
        tasks = [(i, at) for i, scn in enumerate(scenarios) for at in self.mutation_sites(scn)]

        def one(task):
            i, at = task
            scn = scenarios[i]
            o = self.mutation(scn, at)
            return o.status in ("diverge", "documented"), self.fresh.pop(self.uid(scn), None)
        done = pmap(one, tasks, chunk=max(1, len(tasks) // (default_jobs() * 256)))
        self.keep_stock(scenarios, [t[1] for t in done])
        seen = {}
        for scn in scenarios:
            seen.setdefault(scn.function, {})
        for (i, at), (hit, _) in zip(tasks, done):
            tried = seen[scenarios[i].function]
            tried[at] = tried.get(at, False) or hit
        return {f: (len(t), sum(t.values())) for f, t in seen.items()}
