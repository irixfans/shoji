"""The machine a routine runs on: guest memory, scripted devices, stubbed callees, and a log of what the run did.

It runs SGI's routine (a big-endian core on the stock bytes) and a lifted build of it (an ELF of either byte order, via a trampoline),
with the memory map and calling convention of tools/spikes/sgi-free's harness. Stores are found by comparing memory before and
after, because a Unicorn memory hook makes a branch whose delay slot stores run its target twice.
"""
import dataclasses
import struct

import unicorn.mips_const as mc
from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS64, Uc, UcError, unicorn_const as uc_const

import mips
from inputs import ARENA, ARENA_SIZE

M32, M64 = 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF
BUF, BUF_SIZE = 0x80200000, 0x10000          # the scratch window (its first ARENA_SIZE bytes are the input's)
LOW, LOW_SIZE = 0x80000000, 0x10000          # the first 64 KiB of RAM, where the ARCS vectors and the restart block live
GSTACK_TOP, GSTACK_SIZE = 0x80F00000, 0x20000  # SGI's stack; a lifted tier-0 routine's guest frame
NSTACK_TOP, NSTACK_SIZE = 0x80E00000, 0x20000  # a lifted build's own native stack
REGS_AT = 0x80D00000                         # the Regs struct handed to a lifted routine
LIFT_BASE = 0x82000000
SENTINEL, THUNK = 0x82F00000, 0x82E00000
MMIO = (0x10000000, 0x18000000)              # two 128 MiB windows over the O2's I/O space (CRIME, GBE, MACE and the rest)
STK_BELOW, STK_ABOVE = 0x2000, 0x100         # the stack window that is compared: frame below sp0, the caller's area above
SP0 = GSTACK_TOP - 0x100
ENTRY_AT = 0x1A0                             # offset from REGS_AT of the word holding the lifted routine's entry
GPR = [mc.UC_MIPS_REG_0 + n for n in range(32)]
SAVED = (16, 17, 18, 19, 20, 21, 22, 23, 28, 29, 30)
ENTRY_DEFINED = 1 | 0xF0 | 1 << 31 | sum(1 << n for n in SAVED)      # registers a routine may rely on at entry: zero, a0-a3, ra and the saved ones
CLOBBERED = sum(1 << n for n in (*range(1, 16), 24, 25)) & ~0xC          # what a call leaves unspecified, apart from its results
ERRS = {v: k for k, v in vars(uc_const).items() if k.startswith("UC_ERR_")}


def sx(v, bits=32):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


def phys(a):
    return a & 0x1FFFFFFF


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
    end: str                     # "return", "fault:<name>", "budget", "escape"
    v0: int
    v1: int
    saved: dict
    events: list
    insns: int = 0
    frame_stores: int = 0
    fault: tuple = None          # (address of the faulting instruction, value of its base register) when a load or store faulted
    v0_set: bool = True          # False when the routine never wrote v0: the register then holds whatever the caller left

    @property
    def clean(self):
        return self.end == "return"

    def outcome(self):
        return {"v0": self.v0 if self.v0_set else None, "saved": self.saved, "events": self.events, "end": self.end}


def fmt_arity(read, a0):
    """Argument count of a printf-style call: the format string's conversions, plus the format itself, at most four registers."""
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
    return min(n, 4)


class Lifted:
    """An ELF built from a lifter's output: its sections, symbols and byte order. `e_<address>` is the entry of each routine."""

    def __init__(self, path, order):
        from elftools.elf.elffile import ELFFile
        self.order, self.path = order, path
        with open(path, "rb") as f:
            elf = ELFFile(f)
            self.sections = [(s["sh_addr"], s.data() if s["sh_type"] != "SHT_NOBITS" else bytes(s["sh_size"]), bool(s["sh_flags"] & 1))
                             for s in elf.iter_sections() if s["sh_flags"] & 2 and s["sh_size"]]
            self.sym = {s.name: s["st_value"] for s in elf.get_section_by_name(".symtab").iter_symbols()}

    def entry(self, fn):
        return self.sym["e_%08x" % fn]


class Machine:
    """One Unicorn core with the O2 firmware image mapped. `lifted` makes it a little- or big-endian core running that build."""

    def __init__(self, image, lifted=None):
        self.image, self.lifted = image, lifted
        self.le = bool(lifted and lifted.order == "le")
        self.fw_base, self.fw_size = image.base, image.size
        self.pristine = bytes(image.ram)
        self.zero_buf = bytes(BUF_SIZE)
        self.zero_low = bytes(LOW_SIZE)
        self.zero_stack = bytes(STK_BELOW + STK_ABOVE)
        # state of the run in progress
        self.dev, self.dev_n, self.events, self.cfg, self.stubs, self.cov = [], 0, [], None, {}, None
        self.insns, self.done, self.escape = 0, False, False
        self.calls_in, self.call_n = {}, {}
        self.fn, self.size, self.budget = 0, 0, 0
        self.pend, self.slot, self.quiet = None, False, False
        self.thunk_written = False
        self.cond, self.branch_target, self.loads, self.cmpops = set(), {}, {}, {}
        self.defined, self.wmask = ENTRY_DEFINED, {}
        self._new_core()

    def _new_core(self):
        """A fresh emulator. A run that stops inside a branch delay slot (a fault, an exhausted budget) leaves the core thinking it is in
        one, so the next run's first instruction would be taken as the slot: every run that does not return gets a new core."""
        lifted = self.lifted
        self.thunk_written = False
        mu = self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if self.le else UC_MODE_BIG_ENDIAN))
        mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
        for lo, size in ((self.fw_base, self.fw_size), (BUF, BUF_SIZE), (GSTACK_TOP - GSTACK_SIZE, GSTACK_SIZE), (NSTACK_TOP - NSTACK_SIZE, NSTACK_SIZE),
                         (REGS_AT, 0x1000), (THUNK, 0x1000), (SENTINEL, 0x1000), (LOW, LOW_SIZE)):
            mu.mem_map(phys(lo), size)
        for base in MMIO:
            mu.mmio_map(base, 0x8000000, self._mmio_read, base, self._mmio_write, base)
        mu.mem_write(phys(self.fw_base), self.pristine)
        if lifted:
            self._map_lifted()
        self.hook = mu.hook_add(UC_HOOK_CODE, self._code)

    def _unstick(self):
        """Clear a delay slot a stopped run left pending: one `nop` takes the slot, the core's stale branch is then resolved and dropped."""
        self.quiet = True
        try:
            self.mu.emu_start(sx(SENTINEL + 0x800) & M64, 0, count=1)     # zeroed memory is a nop
        except UcError:
            pass
        self.quiet = False

    def _map_lifted(self):
        mu, lf = self.mu, self.lifted
        lo = min(phys(a) for a, _, _ in lf.sections) & ~0xFFF
        hi = max(phys(a) + len(d) for a, d, _ in lf.sections)
        mu.mem_map(lo, (hi - lo + 0xFFF) & ~0xFFF)
        for a, d, w in lf.sections:
            mu.mem_write(phys(a), d)
        self.writable = [(a, d) for a, d, w in lf.sections if w]

    # -- the machine around the routine

    def _mmio_read(self, uc, off, size, base):
        a = base + off
        n = self.dev_n
        self.dev_n += 1
        d = self.dev
        v = (d[n] if n < len(d) else d[-1]) if d else (0x9E3779B1 * (n + 1) ^ a)
        b = (v & ((1 << (8 * size)) - 1)).to_bytes(size, "big")
        self.events.append(("R", a, b))
        return int.from_bytes(b, "little" if self.le else "big")

    def _mmio_write(self, uc, off, size, value, base):
        self.events.append(("W", base + off, (value & ((1 << (8 * size)) - 1)).to_bytes(size, "little" if self.le else "big")))

    def _read_byte(self, a):
        try:
            return self.mu.mem_read(phys(a), 1)[0]
        except UcError:
            return None

    def _code(self, uc, address, size, user):
        a = address & M32
        s = self
        if s.quiet:
            return
        s.insns += 1
        if a == SENTINEL:
            s.done = True
            uc.emu_stop()
            return
        stub = s.stubs.get(a)
        if stub is not None and not (a == s.fn and s.insns == 1 and s.lifted is None):
            args = [uc.reg_read(GPR[4 + k]) & M32 for k in range(4)]
            n = s.call_n.get(a, 0)
            s.call_n[a] = n + 1
            lst = s.calls_in.get(a)
            v0, v1 = (lst[min(n, len(lst) - 1)] if lst else (0, 0))
            ar = fmt_arity(s._read_byte, args[0]) if stub.fmt else stub.arity
            # an argument register the routine never set holds a leftover, which a rebuild need not reproduce
            s.events.append(("C", a) + tuple(v if k < ar and (s.lifted is not None or s.defined >> (4 + k) & 1) else None for k, v in enumerate(args)))
            s.defined = (s.defined & ~CLOBBERED) | 0xC
            uc.reg_write(GPR[3], sx(v1) & M64)
            uc.reg_write(GPR[2], sx(v0) & M64)
            uc.reg_write(mc.UC_MIPS_REG_PC, uc.reg_read(GPR[31]))
            return
        if s.lifted is None:
            if not (s.fn <= a < s.fn + s.size) and a not in s.stubs:
                s.escape = True
                uc.emu_stop()
                return
            s.defined |= s.wmask.get(a, 0)
            cov = s.cov
            if cov is not None:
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
                    cov.cmps.add((uc.reg_read(GPR[cm[0]]) & M32, (uc.reg_read(GPR[cm[1]]) & M32) if cm[1] >= 0 else cm[2]))
                ld = s.loads.get(a)
                if ld is not None:
                    ea = (uc.reg_read(GPR[ld[0]]) + ld[1]) & M32
                    cov.eas.add((ea, ld[2]))
                    cov.reads.add(ea & ~7)
                    if ((ea + ld[2] - 1) & ~7) != (ea & ~7):
                        cov.reads.add((ea + ld[2] - 1) & ~7)

    # -- one run

    def _prepare(self, inp, cfg):
        mu = self.mu
        mu.mem_write(phys(LOW), self.zero_low)
        mu.mem_write(phys(BUF), self.zero_buf)
        mu.mem_write(phys(BUF), bytes(inp.arena))
        mu.mem_write(phys(SP0 - STK_BELOW), self.zero_stack)
        for a, b in inp.fw.items():
            mu.mem_write(phys(a), b)
        for k, w in enumerate(inp.stack):
            mu.mem_write(phys(SP0 + 16 + 4 * k), struct.pack(">I", w & M32))
        self.dev, self.dev_n, self.events = list(inp.dev), 0, []
        self.calls_in, self.call_n = inp.calls, {}
        self.insns, self.done, self.escape = 0, False, False
        self.defined = ENTRY_DEFINED

    def _regs(self, inp):
        regs = [0] * 32
        for k, v in enumerate(inp.args[:4]):
            regs[4 + k] = sx(v) & M64
        for n in SAVED:
            regs[n] = sx(0x5A5A0000 + n * 0x111) & M64
        regs[29] = sx(SP0) & M64
        for k, v in inp.regs.items():
            regs[k] = sx(v) & M64
        return regs

    @staticmethod
    def _patched(want, base, patches):
        """`want` (a region's expected bytes) with each patch laid over it where its physical address falls in the region."""
        out = None
        for a, b in patches.items():
            o = phys(a) - phys(base)
            if 0 <= o and o + len(b) <= len(want):
                if out is None:
                    out = bytearray(want)
                out[o:o + len(b)] = b
        return want if out is None else bytes(out)

    def _finish(self, inp, regs_out, end):
        """Gather the stores (changes to the memory the routine can reach, outside its stack frame), then put the image back."""
        mu = self.mu
        ev = []
        fw_now = bytes(mu.mem_read(phys(self.fw_base), self.fw_size))
        want = self._patched(self.pristine, self.fw_base, inp.fw)
        ev += [("M", a, b) for a, b in changed_runs(want, fw_now, self.fw_base)]
        for base, size, zero, extra in ((LOW, LOW_SIZE, self.zero_low, b""), (BUF, BUF_SIZE, self.zero_buf, bytes(inp.arena))):
            now = bytes(mu.mem_read(phys(base), size))
            w = self._patched(extra + zero[len(extra):], base, inp.fw)
            ev += [("M", a, b) for a, b in changed_runs(w, now, base)]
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
                ev.append(("M", a, b))
        if inp.fw or fw_now != want:
            mu.mem_write(phys(self.fw_base), self.pristine)
        return ev, frame

    def run_sgi(self, inp, fn, size, stubs, budget=20000, cfg=None, cov=None):
        """SGI's routine at `fn` (`size` bytes) on a big-endian core. `stubs` maps a callee's address to a StubSpec."""
        assert self.lifted is None
        self.fn, self.size, self.stubs, self.cov, self.cfg, self.budget = fn, size, stubs, cov, cfg, budget
        self.pend, self.slot = None, False
        if cfg is not None:
            self.cond = {a for a in cfg.branches}
            self.branch_target = {a: cfg.insns[a].btarget for a in cfg.branches}
            self.loads = {a: (i.rs, i.imm, mips.LOADS[i.name]) for a, i in cfg.insns.items() if i.name in mips.LOADS}
            self.cmpops = {}
            for a, i in cfg.insns.items():
                if i.name in ("beq", "bne", "beql", "bnel", "slt", "sltu"):
                    self.cmpops[a] = (i.rs, i.rt, 0)
                elif i.name in ("blez", "bgtz", "bltz", "bgez", "blezl", "bgtzl", "bltzl", "bgezl"):
                    self.cmpops[a] = (i.rs, -1, 0)
                elif i.name in ("slti", "sltiu"):
                    self.cmpops[a] = (i.rs, -1, i.imm & M32)
        else:
            self.cond, self.branch_target, self.loads, self.cmpops = set(), {}, {}, {}
        self.wmask = {a: sum(1 << w for w in i.reads_writes()[1]) for a, i in cfg.insns.items()} if cfg is not None else {}
        self._prepare(inp, cfg)
        mu = self.mu
        regs = self._regs(inp)
        for n in range(1, 32):
            mu.reg_write(GPR[n], regs[n])
        mu.reg_write(GPR[31], sx(SENTINEL) & M64)
        end, fault = "return", None
        try:
            mu.emu_start(sx(fn) & M64, sx(SENTINEL) & M64, count=budget)
        except UcError as e:
            end = "fault:" + ERRS.get(e.errno, str(e.errno))
            i = cfg.insns.get(cov.last) if cfg is not None and cov is not None else None
            if i is not None and i.mem_access():
                fault = (i.addr, mu.reg_read(GPR[i.rs]) & M32)
        if end == "return":
            if self.escape:
                end = "escape"
            elif not (self.done or mu.reg_read(mc.UC_MIPS_REG_PC) & M32 == SENTINEL):
                end = "budget"
        r = [mu.reg_read(GPR[n]) for n in range(32)]
        ev, frame = self._finish(inp, r, end)
        if end != "return":
            self.events.append(("X", end))
            self._unstick()
        return Result(end, r[2] & M32, r[3] & M32, {n: r[n] & M32 for n in SAVED}, self.events + ev, self.insns, frame, fault,
                      cfg is None or bool(self.defined >> 2 & 1))

    def run_lifted(self, inp, fn, stubs, budget=20000 * 40):
        """The lifted build's routine for `fn`, entered through the trampoline."""
        assert self.lifted is not None
        lf, mu, e = self.lifted, self.mu, "<" if self.le else ">"
        for a, d in self.writable:
            mu.mem_write(phys(a), d)
        self.fn, self.size, self.stubs, self.cov, self.cfg, self.budget = fn, 0, stubs, None, None, budget
        self._prepare(inp, None)
        regs = self._regs(inp)
        mu.mem_write(phys(REGS_AT), b"".join(struct.pack(e + "Q", v) for v in regs) + bytes(24))
        mu.mem_write(phys(REGS_AT + ENTRY_AT), struct.pack(e + "I", lf.entry(fn)))
        if not self.thunk_written:     # the trampoline is code: written once, since the core keeps what it translated
            lui = lambda rt, v: 0x3C000000 | rt << 16 | (v >> 16) & 0xFFFF
            ori = lambda rt, v: 0x34000000 | rt << 21 | rt << 16 | v & 0xFFFF
            w = [lui(4, REGS_AT), ori(4, REGS_AT), lui(29, NSTACK_TOP - 64), ori(29, NSTACK_TOP - 64), 0x8C990000 | 4 << 21 | ENTRY_AT,
                 0x0320F809, 0, lui(8, SENTINEL), ori(8, SENTINEL), 0x01000008, 0]
            mu.mem_write(phys(THUNK), b"".join(struct.pack(e + "I", x) for x in w))
            self.thunk_written = True
        end = "return"
        try:
            mu.emu_start(sx(THUNK) & M64, sx(SENTINEL) & M64, count=budget)
        except UcError as ex:
            end = "fault:" + ERRS.get(ex.errno, str(ex.errno))
        if end == "return" and not (self.done or mu.reg_read(mc.UC_MIPS_REG_PC) & M32 == SENTINEL):
            end = "budget"
        r = list(struct.unpack(e + "32Q", bytes(mu.mem_read(phys(REGS_AT), 256))))
        ev, frame = self._finish(inp, r, end)
        if end != "return":
            self.events.append(("X", end))
            self._new_core()       # a stopped lifted run can leave the core in a state that crashes the next emu_start
        return Result(end, r[2] & M32, r[3] & M32, {n: r[n] & M32 for n in SAVED}, self.events + ev, self.insns, frame)
