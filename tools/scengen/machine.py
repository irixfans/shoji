"""The machine a routine runs on: guest memory, scripted devices, stubbed callees, and a log of what the run did.

It runs SGI's routine (a big-endian core on the stock bytes) and a lifted build of it (an ELF of either byte order, via a trampoline).
An o32 image runs with 32-bit addresses and a0-a3; an n64 image with 64-bit registers and a0-a7, its text mapped by a TLB entry
because it is linked in xkseg. Stores are found by comparing memory before and after, because a Unicorn memory hook makes a branch
whose delay slot stores run its target twice.
"""
import dataclasses
import re
import struct

import unicorn.mips_const as mc
from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS64, Uc, UcError, unicorn_const as uc_const

import mips
from image import pa_of
from inputs import ARENA, ARENA_SIZE

M32, M64 = 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF
BUF, BUF_SIZE = 0x80200000, 0x10000          # the scratch window (its first ARENA_SIZE bytes are the input's)
LOW, LOW_SIZE = 0x80000000, 0x10000          # the first 64 KiB of RAM, where the ARCS vectors and the restart block live
GSTACK_TOP, GSTACK_SIZE = 0x80F00000, 0x20000  # SGI's stack; a lifted tier-0 routine's guest frame
NSTACK_TOP, NSTACK_SIZE = 0x80E00000, 0x20000  # a lifted build's own native stack
REGS_AT = 0x80D00000                         # the Regs struct handed to a lifted routine
LIFT_BASE = 0x82000000                         # where a lifted build is linked (its xuseg spelling gets a TLB entry on n64)
SENTINEL, THUNK = 0x82F00000, 0x82E00000
STK_BELOW, STK_ABOVE = 0x2000, 0x1100        # the stack window that is compared: frame below sp0, the caller's area above (stack arguments)
RUNS_PER_CORE = 1500                         # a core is replaced after this many runs: one that has run for long crashes Unicorn
PTR_BYTES = 32                               # bytes a call event records behind an argument that points into the arena or the frame
SP0 = GSTACK_TOP - 0x100
ENTRY_AT = 0x1A0                             # offset from REGS_AT of the word holding the lifted routine's entry
GPR = [mc.UC_MIPS_REG_0 + n for n in range(32)]
SAVED = (16, 17, 18, 19, 20, 21, 22, 23, 28, 29, 30)
ENTRY_DEFINED = 1 | 0xF0 | 1 << 31 | sum(1 << n for n in SAVED)      # registers a routine may rely on at entry: zero, a0-a3, ra and the saved ones
ENTRY_DEFINED64 = ENTRY_DEFINED | 0xF00                               # and a4-a7 on n64
CLOBBERED = sum(1 << n for n in (*range(1, 16), 24, 25)) & ~0xC          # what a call leaves unspecified, apart from its results
ERRS = {v: k for k, v in vars(uc_const).items() if k.startswith("UC_ERR_")}


def sx(v, bits=32):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


def phys(a):
    return a & 0x1FFFFFFF


def va64(v):
    """A 32-bit kernel address as an n64 image reports it: sign-extended to 64 bits."""
    return v if v >> 32 or not v & 0x80000000 else v | 0xFFFFFFFF00000000


def win_va(pa):
    """An address a window's changed bytes are reported at: kseg0 below 512 MiB, else xkphys cached."""
    return 0x80000000 + pa if pa < 0x20000000 else 0x9800000000000000 + pa


def changed_runs(old, new, base):
    """[(address, bytes)] of each maximal run of bytes that differ between two equal-length buffers."""
    if old == new:
        return []
    out, step = [], 256
    for i in range(0, len(old), step):
        if old[i:i + step] == new[i:i + step]:
            continue
        for j in range(i, min(i + step, len(old))):
            if old[j] != new[j]:
                if out and out[-1][0] + len(out[-1][1]) == base + j:
                    out[-1][1].append(new[j])
                else:
                    out.append((base + j, bytearray([new[j]])))
    return [(a, bytes(b)) for a, b in out]


@dataclasses.dataclass
class StubSpec:
    """A callee that is not run. `arity` argument registers are compared; `fmt` marks a printf-style callee whose count comes from its format."""
    arity: int = 4
    fmt: bool = False


PRINTF = re.compile(r"printf|scanf")
TRAPS = {"teq", "tne", "tge", "tgeu", "tlt", "tltu", "teqi", "tnei", "tgei", "tgeiu", "tlti", "tltiu", "add", "addi", "sub", "dadd", "daddi", "dsub",
         "break", "syscall"}        # what raises an exception by design: a run that ends there is a recorded outcome
COPROC_STATE = ("mfc0", "dmfc0", "mtc0", "dmtc0", "cache", "tlbr", "tlbwi", "tlbwr", "tlbp", "cop1", "cop2", "lwc1", "ldc1", "swc1", "sdc1")   # read or write core state


def stub_for(image, t, cache):
    """The StubSpec of a callee at `t`: the argument registers its code reads, and whether its name says it formats."""
    if t not in cache:
        sizes = image.sizes()
        size = sizes.get(t)
        if size is None:
            nxt = [e for e in sorted(sizes) if e > t]
            size = min((nxt[0] - t) if nxt else 0x100, 0x400)
        try:
            cache[t] = mips.arity(image.fetch, t, size, image.nargs)[0] if image.base <= t < image.base + image.size else image.nargs
        except Exception:
            cache[t] = 4
    return StubSpec(cache[t], bool(PRINTF.search(image.names().get(t) or "")))


@dataclasses.dataclass
class Cov:
    pcs: set = dataclasses.field(default_factory=set)
    branches: set = dataclasses.field(default_factory=set)     # (branch address, taken)
    reads: set = dataclasses.field(default_factory=set)        # 8-byte granule addresses the routine loaded from
    eas: set = dataclasses.field(default_factory=set)          # (address, bytes) of each load
    last: int = 0                                              # the last instruction address executed
    cmps: set = dataclasses.field(default_factory=set)         # (x, y): the operands of each compare or conditional branch that ran


@dataclasses.dataclass
class Result:
    end: str                     # "return", "trap", "fault:<name>", "budget", "escape", "div0"
    v0: int
    v1: int
    saved: dict
    events: list
    insns: int = 0
    frame_stores: int = 0
    fault: tuple = None          # (address of the faulting instruction, value of its base register) when a load or store faulted
    v0_set: bool = True          # False when the routine never wrote v0: the register then holds whatever the caller left
    v1_set: bool = False         # SGI's run only: the routine, or a call it made, wrote v1
    fp: dict = None              # SGI's run only: {register: (width in bits, value)} of the floating-point registers its code writes
    fpr: list = None             # a lifted run only: the build's whole floating-point register array

    @property
    def clean(self):
        return self.end in ("return", "trap")

    def outcome(self):
        return {"v0": self.v0 if self.v0_set else None, "saved": self.saved, "events": self.events, "end": self.end}


FPREG = [getattr(mc, "UC_MIPS_REG_F%d" % n) for n in range(32)]


def fp_written(cfg):
    """{register: width in bits} of the floating-point registers a routine's code writes: loads, moves to, and the arithmetic and
    conversion forms of cop1 (a compare writes the condition code, not a register)."""
    out = {}
    for i in cfg.insns.values():
        if i.name in ("lwc1", "ldc1"):
            out[i.rt] = 32 if i.name == "lwc1" else 64
        elif i.name == "cop1":
            fmt = i.rs
            if fmt in (4, 5):                      # mtc1, dmtc1
                out[i.rd] = 32 if fmt == 4 else 64
            elif fmt in (16, 17, 20, 21) and (i.w & 0x3F) < 0x30:
                out[(i.w >> 6) & 31] = 32 if fmt in (16, 20) else 64
    return out


def fmt_arity(read, a0, limit=4):
    """Argument count of a printf-style call: the format string's conversions, plus the format itself, at most `limit` registers."""
    n, i, s = 1, 0, b""
    for k in range(200):
        c = read(a0 + k)
        if c is None or c == 0:
            break
        s += bytes([c])
    while i < len(s):
        if s[i] == 0x25:
            if s[i + 1:i + 2] == b"%":
                i += 2
                continue
            n += 1
        i += 1
    return min(n, limit)


def entry_saved(image):
    """What the callee-saved registers hold when a routine starts (the stack pointer is the harness's; gp is the image's own when it sets one)."""
    d = {n: (0x5A5A0000 + n * 0x111) & M32 for n in SAVED}
    if image.gp is not None:
        d[28] = image.gp & image.mask
    return d


class Lifted:
    """An ELF built from recomp's output: its sections, symbols and byte order. `e_<address>` is the entry of each routine."""

    def __init__(self, path, order):
        from elftools.elf.elffile import ELFFile
        self.order, self.path = order, path
        with open(path, "rb") as f:
            elf = ELFFile(f)
            self.sections = [(s["sh_addr"], s.data() if s["sh_type"] != "SHT_NOBITS" else bytes(s["sh_size"]), bool(s["sh_flags"] & 1))
                             for s in elf.iter_sections() if s["sh_flags"] & 2 and s["sh_size"]]
            self.sym = {s.name: s["st_value"] for s in elf.get_section_by_name(".symtab").iter_symbols()}

    def call_site(self):
        """The delay slot of the `jalr` in the build's call-out trampoline: the only place a build may enter the image's address range from."""
        fmt = "<I" if self.order == "le" else ">I"
        at = self.sym.get("guest_call_raw")
        for base, data, _ in self.sections:
            if at is not None and base <= at < base + len(data):
                for o in range(at - base, min(len(data), at - base + 1024) - 3, 4):
                    if struct.unpack(fmt, data[o:o + 4])[0] == 0x0020F809:
                        return (base + o + 4) & M32
        return None

    def fpr_at(self):
        """The address of the build's floating-point register array (a static of its runtime), or None."""
        return next((v for k, v in self.sym.items() if "FPR" in k and v), None)

    def entry(self, fn, wide=False):
        return self.sym["e_%016x" % fn] if wide else self.sym["e_%08x" % fn]

    def has(self, fn, wide=False):
        return ("e_%016x" % fn if wide else "e_%08x" % fn) in self.sym


def li64(rt, v):
    """Words that load the 64-bit constant v into register rt."""
    return [0x3C000000 | rt << 16 | (v >> 48) & 0xFFFF, 0x34000000 | rt << 21 | rt << 16 | (v >> 32) & 0xFFFF, 0x38 | rt << 16 | rt << 11 | 16 << 6,
            0x34000000 | rt << 21 | rt << 16 | (v >> 16) & 0xFFFF, 0x38 | rt << 16 | rt << 11 | 16 << 6, 0x34000000 | rt << 21 | rt << 16 | v & 0xFFFF]


def tlb_program(entries):
    """Code (big-endian words) that writes one 16 MiB-page TLB pair per (virtual address, physical address) of `entries`: how a core with no
    TLB setup of its own reaches an image linked in xkseg. The virtual address is 32 MiB aligned; its two pages map to pa and pa + 16 MiB."""
    mtc0 = lambda rt, rd, dw=False: 0x40000000 | (5 if dw else 4) << 21 | rt << 16 | rd << 11
    w = []
    for k, (va, pa) in enumerate(entries):
        lo = lambda p: (p >> 12) << 6 | 3 << 3 | 7              # cached, dirty, valid, global
        w += li64(8, 0x01FFE000) + [mtc0(8, 5)] + li64(8, va) + [mtc0(8, 10, True)] + li64(8, lo(pa)) + [mtc0(8, 2, True)]
        w += li64(8, lo(pa + 0x1000000)) + [mtc0(8, 3, True)] + li64(8, k) + [mtc0(8, 0), 0x42000002]
    return w + [0, 0, 0, 0]


_PATCHED = []


def require_patched_unicorn():
    """The Origin and Onyx 3000 images reach hub registers above Unicorn's 36-bit physical limit: refuse a stock Unicorn up front, not as a fault in every run."""
    if not _PATCHED:
        mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        seen = []
        mu.mem_map(0x1000, 0x1000)
        mu.mem_write(0x1000, struct.pack(">3I", 0xDC880000, 0x03E00008, 0))      # ld t0, 0(a0); jr ra; nop
        mu.mmio_map(0x0200000001000000, 0x1000, lambda *a: (seen.append(1), 0)[1], None, lambda *a: None, None)
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x200000A0)
        mu.reg_write(mc.UC_MIPS_REG_4, 0x9200000001000000)
        mu.reg_write(mc.UC_MIPS_REG_31, 0xFFFFFFFF8000100C)
        try:
            mu.emu_start(0xFFFFFFFF80001000, 0xFFFFFFFF8000100C, count=4)
        except UcError:
            pass
        if not seen:
            raise SystemExit("this image reaches the hubs' registers, above the 36-bit physical limit of stock Unicorn: build the patched one "
                             "(tools/scengen/unicorn/README.md) and set LIBUNICORN_PATH to its lib directory")
        _PATCHED.append(True)


class Machine:
    """One Unicorn core with an image mapped. `lifted` makes it a little- or big-endian core running that build."""

    def __init__(self, image, lifted=None):
        if any(hi > 1 << 56 for _, hi in image.devices):
            require_patched_unicorn()
        self.image, self.lifted = image, lifted
        self.le = bool(lifted and lifted.order == "le")
        self.wide, self.nargs, self.mask = image.wide, image.nargs, image.mask
        self.amask = M64 if image.base > M32 else M32            # the width of an address of the image (its code, its stubs)
        self.fw_base, self.fw_size = image.base, image.size
        self.img_pa = image.tlb_pa if image.tlb_pa is not None else phys(image.base)
        self.pristine = bytes(image.ram)
        self.zero_buf = bytes(BUF_SIZE)
        self.zero_low = bytes(LOW_SIZE)
        self.zero_stack = bytes(STK_BELOW + STK_ABOVE)
        self.windows = [(pa, size, bytes(size)) for pa, size in image.ram_windows]
        self.sent = self.kva(SENTINEL) & self.amask
        self.entry_defined = ENTRY_DEFINED64 if self.wide else ENTRY_DEFINED
        self.entry_saved = entry_saved(image)
        self.spills = {self.ext(v) & self.mask for v in self.entry_saved.values()} | {self.kva(SENTINEL) & self.mask}     # what a prologue saves
        # state of the run in progress
        self.dev, self.dev_n, self.events, self.cfg, self.stubs, self.cov = [], 0, [], None, {}, None
        self.devat, self.dev_w, self.dev_r = {}, 0, {}
        self.ptr_bytes = PTR_BYTES
        self.indirect, self.arity_cache = frozenset(), {}
        self.stateful = {}
        self.insns, self.done, self.escape, self.div0 = 0, False, False, False
        self.sgi_fetch, self.prev, self.call_ret = None, 0, None
        self.calls_in, self.call_n = {}, {}
        self.fn, self.size, self.budget = 0, 0, 0
        self.pend, self.slot, self.quiet = None, False, False
        self.thunk_written = False
        self.cond, self.branch_target, self.loads, self.cmpops, self.divs = set(), {}, {}, {}, {}
        self.defined, self.wmask = self.entry_defined, {}
        self._new_core()

    def ext(self, v):
        """A value as the 64-bit register holds it: sign-extended from 32 bits on an o32 image."""
        return v & M64 if self.wide else sx(v) & M64

    @staticmethod
    def kva(v):
        """One of the harness's own kernel addresses (stack, sentinel) as a register holds it."""
        return sx(v) & M64

    def pa(self, a):
        """The physical address of a guest address: the image's own mapping, else its compatibility-segment or xkphys spelling."""
        i = self.image
        if i.tlb_pa is not None and i.base <= a < i.base + i.size:
            return i.tlb_pa + (a - i.base)
        return pa_of(a)

    def _stateful(self, fn, cfg=None):
        """Whether the routine touches coprocessor state (TagLo, the TLB, the floating-point registers): the core it ran on is replaced after each run, so
        neither its next run nor the next routine's inherits that state."""
        if fn not in self.stateful:
            if cfg is None:
                cfg = mips.build_cfg(self.image.fetch, fn, self.image.sizes()[fn])
            self.stateful[fn] = any(i.name in COPROC_STATE for i in cfg.insns.values())
        return self.stateful[fn]

    def _new_core(self):
        """A fresh emulator. A run that stops inside a branch delay slot (a fault, an exhausted budget) leaves the core thinking it is in
        one, so the next run's first instruction would be taken as the slot: every run that does not return gets a new core."""
        lifted = self.lifted
        self.thunk_written = False
        self.runs = 0
        mu = self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if self.le else UC_MODE_BIG_ENDIAN))
        mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        # FR: o32 code pairs the floating-point registers, the compiled build and n64 code use one per double. KX, and UX for xuseg
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | ((1 << 26) if self.wide or lifted else 0) | (0xA0 if self.wide else 0x80))
        maps = [(self.img_pa, self.fw_size), (phys(BUF), BUF_SIZE), (phys(GSTACK_TOP - GSTACK_SIZE), GSTACK_SIZE + STK_ABOVE - 0x100),
                (phys(NSTACK_TOP - NSTACK_SIZE), NSTACK_SIZE), (phys(REGS_AT), 0x1000), (phys(THUNK), 0x1000), (phys(SENTINEL), 0x1000),
                (phys(LOW), LOW_SIZE)] + [(pa, size) for pa, size, _ in self.windows]
        for lo, size in maps:
            mu.mem_map(lo, size)
        for lo, hi in self.image.devices:
            mu.mmio_map(lo, hi - lo, self._mmio_read, lo, self._mmio_write, lo)
        mu.mem_write(self.img_pa, self.pristine)
        if self.image.tlb_pa is not None:
            self._install_tlb()
        if lifted:
            self._map_lifted()
        self.hook = mu.hook_add(UC_HOOK_CODE, self._code)

    def _install_tlb(self):
        mu, i = self.mu, self.image
        va = i.base & ~0x1FFFFFF
        entries = [(va, i.tlb_pa - (i.base - va))]
        if self.lifted:        # a build linked below 2 GiB spells its statics zero-extended (xuseg): the same memory as its kseg address
            entries.append((LIFT_BASE, phys(LIFT_BASE)))
        w = tlb_program(entries)
        at = phys(THUNK) + 0x400
        mu.mem_write(at, b"".join(struct.pack("<I" if self.le else ">I", x) for x in w))
        mu.emu_start(sx(THUNK + 0x400) & M64, (sx(THUNK + 0x400) + 4 * len(w)) & M64, count=4 * len(w))

    def _unstick(self):
        """A run that stopped inside a branch delay slot leaves the core thinking it is still in one. Clearing that with a one-instruction
        run crashes Unicorn's translator intermittently, so the core is replaced."""
        self._new_core()

    def _map_lifted(self):
        mu, lf = self.mu, self.lifted
        lo = min(phys(a) for a, _, _ in lf.sections) & ~0xFFF
        hi = max(phys(a) + len(d) for a, d, _ in lf.sections)
        mu.mem_map(lo, (hi - lo + 0xFFF) & ~0xFFF)
        for a, d, w in lf.sections:
            mu.mem_write(phys(a), d)
        self.writable = [(a, d) for a, d, w in lf.sections if w]
        self.call_ret = lf.call_site()

    # -- the machine around the routine

    def _mmio_read(self, uc, off, size, base):
        a = base + off
        n = self.dev_n
        self.dev_n += 1
        v = self._scripted(a, n)
        b = (v & ((1 << (8 * size)) - 1)).to_bytes(size, "big")
        self.events.append(("R", a, b))
        return int.from_bytes(b, "little" if self.le else "big")

    def _scripted(self, a, n):
        """What a device read at `a` returns: the address's own script for the number of device writes so far (the nearest earlier state when
        the script has no entry for this one), else the n-th word of the order-of-reads script, else a fixed pattern."""
        st = self.devat.get(a)
        if st:
            s = max((k for k in st if k <= self.dev_w), default=None)
            if s is not None and st[s]:
                k = self.dev_r.get((a, s), 0)
                self.dev_r[(a, s)] = k + 1
                return st[s][min(k, len(st[s]) - 1)]
        d = self.dev
        return (d[n] if n < len(d) else d[-1]) if d else (0x9E3779B1 * (n + 1) ^ a)

    def _mmio_write(self, uc, off, size, value, base):
        a = base + off
        self.dev_w += 1
        self.events.append(("W", a, (value & ((1 << (8 * size)) - 1)).to_bytes(size, "little" if self.le else "big")))

    def _peek_args(self, callee, seen):
        """What the routine has written behind a pointer it hands a callee (the stub reads nothing): the bytes at an argument that points into
        the arena or the frame, so a value that only reaches memory a callee would read still shows."""
        for k, v in enumerate(seen):
            if v is None:
                continue
            lo = v & M32 if v >> 32 in (0, 0xFFFFFFFF) else None
            for base, size in ((BUF, BUF_SIZE), (SP0 - STK_BELOW, STK_BELOW + STK_ABOVE)):
                if lo is not None and base <= lo < base + size:
                    n = min(self.ptr_bytes, base + size - lo)
                    wb = self.image.wbytes
                    top = min((lo + n + wb - 1) & ~(wb - 1), base + size)
                    b = bytearray(self.mu.mem_read(phys(lo & ~(wb - 1)), top - (lo & ~(wb - 1))))     # whole words, so a spill cut by either end is found
                    for o in range(0, len(b) - wb + 1, wb):
                        if int.from_bytes(b[o:o + wb], "big") in self.spills:
                            b[o:o + wb] = bytes(wb)
                    self.events.append(("P", callee, k, bytes(b[lo % wb:lo % wb + n])))
                    break

    def _read_byte(self, a):
        try:
            return self.mu.mem_read(self.pa(a), 1)[0]
        except UcError:
            return None

    def _code(self, uc, address, size, user):
        a = address & self.amask
        s = self
        if s.quiet:
            return
        prev, s.prev = s.prev, a
        s.insns += 1
        if a == s.sent:
            s.done = True
            uc.emu_stop()
            return
        if s.lifted is not None and s.fw_base <= a < s.image.code_end and prev & M32 != s.call_ret:
            s.sgi_fetch = a      # a lifted build must never run SGI's bytes: it may enter the image only through the call-out trampoline
            uc.emu_stop()
            return
        stub = s.stubs.get(a)
        if stub is not None and s.lifted is None and a == prev + 4 and mips.decode(prev, s.image.fetch(prev)).delayed:
            stub = None        # the delay slot of a jump, which chips put in the next routine: part of this one, not a call
        if stub is None and s._is_call_out(uc, a):
            stub = s.stubs[a] = stub_for(s.image, a, s.arity_cache)
        if stub is not None and not (a == s.fn and s.insns == 1 and s.lifted is None):
            mask, nargs = s.mask, s.nargs
            args = [uc.reg_read(GPR[4 + k]) & mask for k in range(nargs)]
            n = s.call_n.get(a, 0)
            s.call_n[a] = n + 1
            lst = s.calls_in.get(a)
            v0, v1 = (lst[min(n, len(lst) - 1)] if lst else (0, 0))
            ar = fmt_arity(s._read_byte, args[0], nargs) if stub.fmt else stub.arity
            # an argument register the routine never set holds a leftover, which a rebuild need not reproduce
            seen = tuple(v if k < ar and (s.lifted is not None or s.defined >> (4 + k) & 1) else None for k, v in enumerate(args))
            s.events.append(("C", a) + seen)
            if s.ptr_bytes:
                s._peek_args(a, seen)
            s.defined = (s.defined & ~CLOBBERED) | 0xC
            uc.reg_write(GPR[3], s.ext(v1))
            uc.reg_write(GPR[2], s.ext(v0))
            uc.reg_write(mc.UC_MIPS_REG_PC, uc.reg_read(GPR[31]))
            return
        if s.lifted is None:
            if not (s.fw_base <= a < s.image.code_end):
                s.escape = True
                uc.emu_stop()
                return
            w = s.wmask.get(a)
            if w is None:        # code a jump borrowed from a neighbouring routine: the lifted build runs it as part of this one
                w = s.wmask[a] = sum(1 << r for r in mips.decode(a, s.image.fetch(a)).reads_writes()[1])
            s.defined |= w
            dv = s.divs.get(a)
            if dv is not None and uc.reg_read(GPR[dv]) & s.mask == 0:
                s.div0 = True       # HI and LO are unpredictable after a division by zero: a run that returns having done one is not kept
            cov = s.cov
            if cov is not None:
                mask = s.mask
                if s.fn <= a < s.fn + s.size:
                    cov.pcs.add(a)
                cov.last = a
                p = s.pend
                if p is not None:
                    if not s.slot and a == p + 4:
                        s.slot = True
                    else:
                        cov.branches.add((p, a == s.branch_target[p]))
                        s.pend = None
                if a in s.cond:
                    s.pend, s.slot = a, False
                cm = s.cmpops.get(a)
                if cm is not None and len(cov.cmps) < 96:
                    cov.cmps.add((uc.reg_read(GPR[cm[0]]) & mask, (uc.reg_read(GPR[cm[1]]) & mask) if cm[1] >= 0 else cm[2] & mask))
                ld = s.loads.get(a)
                if ld is not None:
                    ea = (uc.reg_read(GPR[ld[0]]) + ld[1]) & mask
                    cov.eas.add((ea, ld[2]))
                    cov.reads.add(ea & ~7)
                    if ((ea + ld[2] - 1) & ~7) != (ea & ~7):
                        cov.reads.add((ea + ld[2] - 1) & ~7)

    def _is_call_out(self, uc, a):
        """An indirect call (jalr) of code the stubs do not name, the target read from a table: it is stubbed like a jal's. On the lifted
        side any hit of the image's code is a call, since the build runs its own copy."""
        if self.lifted is not None:
            return self.fw_base <= a < self.image.code_end
        return not self.fn <= a < self.fn + self.size and (uc.reg_read(GPR[31]) - 8) & self.amask in self.indirect

    # -- one run

    def _prepare(self, inp, cfg):
        mu = self.mu
        mu.mem_write(phys(LOW), self.zero_low)
        mu.mem_write(phys(BUF), self.zero_buf)
        mu.mem_write(phys(BUF), bytes(inp.arena))
        mu.mem_write(phys(SP0 - STK_BELOW), self.zero_stack)
        for pa, size, zero in self.windows:
            mu.mem_write(pa, zero)
        for a, b in inp.fw.items():
            try:
                mu.mem_write(self.pa(a), b)
            except UcError:               # a constant that merely looks like an address, at the edge of mapped memory
                pass
        for k, w in enumerate(inp.stack):
            mu.mem_write(phys(SP0 + 16 + 4 * k), struct.pack(">I", w & M32))
        self.dev, self.dev_n, self.events = list(inp.dev), 0, []
        self.devat, self.dev_w, self.dev_r = inp.devat, 0, {}
        self.calls_in, self.call_n = inp.calls, {}
        self.insns, self.done, self.escape, self.div0 = 0, False, False, False
        self.sgi_fetch, self.prev = None, 0
        self.defined = self.entry_defined

    def _regs(self, inp):
        regs = [0] * 32
        for k, v in enumerate(inp.args[:self.nargs]):
            regs[4 + k] = self.ext(v)
        for n in SAVED:
            regs[n] = self.ext(self.entry_saved[n])
        regs[29] = self.kva(SP0)
        for k, v in inp.regs.items():
            regs[k] = self.ext(v)
        return regs

    def _patched(self, want, pa0, patches):
        """`want` (a region's expected bytes, starting at physical address pa0) with each patch laid over it where its address falls in the region."""
        out = None
        for a, b in patches.items():
            o = self.pa(a) - pa0
            if 0 <= o and o + len(b) <= len(want):
                if out is None:
                    out = bytearray(want)
                out[o:o + len(b)] = b
        return want if out is None else bytes(out)

    def _finish(self, inp, regs_out, end):
        """Gather the stores (changes to the memory the routine can reach, outside its stack frame), then put the image back."""
        mu = self.mu
        ev = []
        fw_now = bytes(mu.mem_read(self.img_pa, self.fw_size))
        want = self._patched(self.pristine, self.img_pa, inp.fw)
        ev += [("M", a, b) for a, b in changed_runs(want, fw_now, self.fw_base)]
        regions = [(LOW, phys(LOW), LOW_SIZE, self.zero_low, b""), (BUF, phys(BUF), BUF_SIZE, self.zero_buf, bytes(inp.arena))]
        regions += [(win_va(pa), pa, size, zero, b"") for pa, size, zero in self.windows]
        for va, pa, size, zero, extra in regions:
            now = bytes(mu.mem_read(pa, size))
            w = self._patched(extra + zero[len(extra):], pa, inp.fw)
            ev += [("M", a, b) for a, b in changed_runs(w, now, va64(va) if self.wide else va)]
        stk_now = bytes(mu.mem_read(phys(SP0 - STK_BELOW), STK_BELOW + STK_ABOVE))
        want_stk = bytearray(self.zero_stack)
        for k, w in enumerate(inp.stack):
            o = STK_BELOW + 16 + 4 * k
            if o + 4 <= len(want_stk):
                want_stk[o:o + 4] = struct.pack(">I", w & M32)
        frame = 0
        for a, b in changed_runs(bytes(want_stk), stk_now, SP0 - STK_BELOW):
            if a < SP0:
                frame += len(b)
            elif a < SP0 + 16:
                pass                         # the o32 argument home area: spilled differently by every compiler
            else:
                ev.append(("M", va64(a) if self.wide else a, b))
        if inp.fw or fw_now != want:
            mu.mem_write(self.img_pa, self.pristine)
        return ev, frame

    def run_sgi(self, inp, fn, size, stubs, budget=20000, cfg=None, cov=None):
        """SGI's routine at `fn` (`size` bytes) on a big-endian core. `stubs` maps a callee's address to a StubSpec."""
        assert self.lifted is None
        self.runs += 1
        if self.runs > RUNS_PER_CORE:
            self._new_core()
        stateful = self._stateful(fn, cfg)
        self.fn, self.size, self.stubs, self.cov, self.cfg, self.budget = fn, size, stubs, cov, cfg, budget
        self.pend, self.slot = None, False
        if cfg is not None:
            m = self.mask
            self.cond = {a for a in cfg.branches}
            self.branch_target = {a: cfg.insns[a].btarget for a in cfg.branches}
            self.loads = {a: (i.rs, i.imm, mips.LOADS[i.name]) for a, i in cfg.insns.items() if i.name in mips.LOADS}
            self.divs = {a: i.rt for a, i in cfg.insns.items() if i.name in ("div", "divu", "ddiv", "ddivu")}
            self.cmpops = {}
            for a, i in cfg.insns.items():
                if i.name in ("beq", "bne", "beql", "bnel", "slt", "sltu"):
                    self.cmpops[a] = (i.rs, i.rt, 0)
                elif i.name in ("blez", "bgtz", "bltz", "bgez", "blezl", "bgtzl", "bltzl", "bgezl"):
                    self.cmpops[a] = (i.rs, -1, 0)
                elif i.name in ("slti", "sltiu"):
                    self.cmpops[a] = (i.rs, -1, i.imm & m)
        else:
            self.cond, self.branch_target, self.loads, self.cmpops, self.divs = set(), {}, {}, {}, {}
        self.indirect = frozenset(cfg.indirect) if cfg is not None else frozenset()
        self.wmask = {a: sum(1 << w for w in i.reads_writes()[1]) for a, i in cfg.insns.items()} if cfg is not None else {}
        self._prepare(inp, cfg)
        mu = self.mu
        mu.reg_write(mc.UC_MIPS_REG_HI, 0)         # hi and lo are the one register state a run can read before it writes
        mu.reg_write(mc.UC_MIPS_REG_LO, 0)
        regs = self._regs(inp)
        for n in range(1, 32):
            mu.reg_write(GPR[n], regs[n])
        mu.reg_write(GPR[31], self.kva(SENTINEL))
        end, fault = "return", None
        try:
            mu.emu_start(self.ext(fn), self.kva(SENTINEL), count=budget)
        except UcError as e:
            end = "fault:" + ERRS.get(e.errno, str(e.errno))
            i = cfg.insns.get(cov.last) if cfg is not None and cov is not None else None
            if e.errno == uc_const.UC_ERR_EXCEPTION and i is not None and i.name in TRAPS:
                end = "trap"
            if i is not None and i.mem_access():
                fault = (i.addr, mu.reg_read(GPR[i.rs]) & self.mask)
        if end == "trap" and self.div0:
            end = "div0"        # the divide-by-zero check comes after the quotient is used: what was stored before it is unpredictable too
        if end == "return":
            if self.escape:
                end = "escape"
            elif self.div0:
                end = "div0"
            elif not (self.done or mu.reg_read(mc.UC_MIPS_REG_PC) & self.amask == self.sent):
                end = "budget"
        r = [mu.reg_read(GPR[n]) for n in range(32)]
        fp = {n: (w, self._fpr(n, w)) for n, w in fp_written(cfg).items()} if cfg is not None else None
        ev, frame = self._finish(inp, r, end)
        if end != "return":
            self.events.append(("X", end))
            self._unstick()
        elif stateful:
            self._new_core()
        m = self.mask
        return Result(end, r[2] & m, r[3] & m, {n: r[n] & m for n in SAVED}, self.events + ev, self.insns, frame, fault,
                      cfg is None or bool(self.defined >> 2 & 1), cfg is not None and bool(self.defined >> 3 & 1), fp)

    def _fpr(self, n, width):
        """A floating-point register's value at `width` bits; o32 code keeps a double in an even and odd pair (FR=0), the low word in the even one."""
        rd = lambda k: self.mu.reg_read(FPREG[k & 31])
        if width == 32:
            return rd(n) & M32
        return rd(n) & ((1 << 64) - 1) if self.wide else rd(n) & M32 | (rd(n + 1) & M32) << 32

    def run_lifted(self, inp, fn, stubs, budget=20000 * 40):
        """The lifted build's routine for `fn`, entered through the trampoline."""
        assert self.lifted is not None
        self.runs += 1
        if self.runs > RUNS_PER_CORE:
            self._new_core()
        stateful = self._stateful(fn)
        lf, mu, e = self.lifted, self.mu, "<" if self.le else ">"
        for a, d in self.writable:
            mu.mem_write(phys(a), d)
        self.fn, self.size, self.stubs, self.cov, self.cfg, self.budget = fn, 0, stubs, None, None, budget
        self._prepare(inp, None)
        regs = self._regs(inp)
        regs[31] = self.kva(SENTINEL)         # what SGI's run enters with: the routine may spill it into a frame a callee is shown
        mu.mem_write(phys(REGS_AT), b"".join(struct.pack(e + "Q", v) for v in regs) + bytes(32 if self.wide else 24))
        mu.mem_write(phys(REGS_AT + ENTRY_AT), struct.pack(e + ("Q" if self.wide else "I"), self.kva(lf.entry(fn, self.wide)) & self.mask))
        if not self.thunk_written:     # the trampoline is code: written once, since the core keeps what it translated
            lui = lambda rt, v: 0x3C000000 | rt << 16 | (v >> 16) & 0xFFFF
            ori = lambda rt, v: 0x34000000 | rt << 21 | rt << 16 | v & 0xFFFF
            load_entry = (0xDC000000 if self.wide else 0x8C000000) | 4 << 21 | 25 << 16 | ENTRY_AT
            w = [lui(4, REGS_AT), ori(4, REGS_AT), lui(29, NSTACK_TOP - 64), ori(29, NSTACK_TOP - 64), load_entry,
                 0x0320F809, 0, lui(8, SENTINEL), ori(8, SENTINEL), 0x01000008, 0]
            mu.mem_write(phys(THUNK), b"".join(struct.pack(e + "I", x) for x in w))
            self.thunk_written = True
        end = "return"
        try:
            mu.emu_start(sx(THUNK) & M64, sx(SENTINEL) & M64, count=budget)
        except UcError as ex:
            end = "trap" if ex.errno == uc_const.UC_ERR_EXCEPTION else "fault:" + ERRS.get(ex.errno, str(ex.errno))
        if self.sgi_fetch is not None:
            end = "sgi-fetch"
        elif end == "return" and not (self.done or mu.reg_read(mc.UC_MIPS_REG_PC) & self.amask == self.sent):
            end = "budget"
        r = list(struct.unpack(e + "32Q", bytes(mu.mem_read(phys(REGS_AT), 256))))
        at = lf.fpr_at()
        fpr = list(struct.unpack(e + "32Q", bytes(mu.mem_read(phys(at), 256)))) if at is not None else None
        ev, frame = self._finish(inp, r, end)
        if end != "return":
            self.events.append(("X", end))
            self._new_core()       # a stopped lifted run can leave the core in a state that crashes the next emu_start
        elif stateful:
            self._new_core()
        m = self.mask
        return Result(end, r[2] & m, r[3] & m, {n: r[n] & m for n in SAVED}, self.events + ev, self.insns, frame, fpr=fpr)
