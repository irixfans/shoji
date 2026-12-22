"""Differential harness: SGI's routine and a lifted build of it, run under Unicorn on the same synthetic inputs.

A run is the routine's effects: the return value and callee-saved registers, the stores outside its own stack frame, the
device accesses in order, the calls it makes into routines the scenario stubs, and the bytes of the declared output
buffers. SGI's side is the stock bytes on a big-endian core. The lifted side is an ELF built for either byte order and run
on a core of that order, so one scenario checks both builds against the same SGI run. Devices are scripted as bus bytes
(what a big-endian CPU reads), so a little-endian CPU that forgets to reverse a word gets another value and the runs
differ. test_correctness.py holds the positive control: a deliberately wrong build must be reported.
"""
import dataclasses
import struct
from typing import Callable, Optional

import unicorn.mips_const as mc
from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS64, Uc


M32, M64 = 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF
BUF, BUF_SIZE = 0x80200000, 0x10000          # scenario buffers
GSTACK_TOP, GSTACK_SIZE = 0x80F00000, 0x20000  # the guest's stack: SGI's frame, and a tier-0 lift's
NSTACK_TOP, NSTACK_SIZE = 0x80E00000, 0x20000  # the lifted build's own native stack
REGS_AT = 0x80D00000                         # the Regs struct handed to a lifted routine
LIFT_BASE = 0x82000000
SENTINEL, THUNK = 0x82F00000, 0x82E00000
MMIO = (0x14000000, 0x1F000000)              # CRIME and the MACE window (physical), 16 MiB each
GPR = [mc.UC_MIPS_REG_0 + n for n in range(32)]
SAVED = (16, 17, 18, 19, 20, 21, 22, 23, 28, 30)


def sx(v, bits=32):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


def phys(a):
    return a & 0x1FFFFFFF


@dataclasses.dataclass
class Scn:
    name: str
    fn: int                                  # SGI's address of the routine
    args: tuple = ()
    init: list = dataclasses.field(default_factory=list)       # (address, bytes) written before the run
    out: list = dataclasses.field(default_factory=list)        # (address, length) compared after
    dev: Optional[Callable] = None           # (address, size, n) -> int: the bus word a big-endian CPU reads; default a counter pattern
    stubs: dict = dataclasses.field(default_factory=dict)      # address -> int | list | callable(run, args, n) -> int
    regs: dict = dataclasses.field(default_factory=dict)       # initial registers by number
    stack: tuple = ()                        # words at sp+16 upward
    ret64: bool = False
    noret: bool = False
    budget: int = 300000
    note: str = ""


# argument registers a stubbed callee actually reads, per address (from restructure.raw_arity); a call event compares only those
ARITY = {}


def default_dev(addr, size, n):
    return (0x9E3779B1 * (n + 1) ^ addr) & ((1 << (8 * size)) - 1)


class Lifted:
    """An ELF built by build_lifted.py: its loadable segments, symbols and byte order."""

    def __init__(self, path, order):
        from elftools.elf.elffile import ELFFile
        self.order = order
        with open(path, "rb") as f:
            elf = ELFFile(f)
            self.segments = [(s["p_vaddr"], s.data(), s["p_memsz"]) for s in elf.iter_segments() if s["p_type"] == "PT_LOAD"]
            symtab = elf.get_section_by_name(".symtab")
            self.sym = {s.name: s["st_value"] for s in symtab.iter_symbols()}

    def entry(self, fn):
        return self.sym["e_%08x" % fn]


class Run:
    """One execution of a scenario; `lifted` is None for SGI's bytes (a big-endian core) or a Lifted build."""

    def __init__(self, scn, img, lifted=None):
        self.scn, self.img, self.lifted, self.events, self.frame_stores, self.home_stores, self.insns = scn, img, lifted, [], 0, 0, 0
        self.le = bool(lifted and lifted.order == "le")
        self.pcs = set()
        self.sgi_fetch = None
        mu = self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if self.le else UC_MODE_BIG_ENDIAN))
        mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | ((1 << 26) if img.abi == "n64" or lifted else 0) | 0x80)      # FR: o32 SGI code pairs registers, the compiled build uses one per double
        lo0, hi0 = min(c[0] for c in img.chunks) & ~0xFFF, max(c[1] for c in img.chunks)
        self.fw = [(lo0, (hi0 - lo0 + 0xFFF) & ~0xFFF)]
        for lo, size in (*self.fw, (BUF, BUF_SIZE), (GSTACK_TOP - GSTACK_SIZE, GSTACK_SIZE), (NSTACK_TOP - NSTACK_SIZE, NSTACK_SIZE),
                         (REGS_AT, 0x1000), (THUNK, 0x1000), (SENTINEL, 0x1000)):
            mu.mem_map(phys(lo), size)
        for base in MMIO:
            mu.mmio_map(base, 0x1000000, self._mmio_read, base, self._mmio_write, base)
        for lo, hi, _ in img.chunks:      # the image as it sits in RAM, so a routine reads its tables where SGI's code does
            mu.mem_write(phys(lo), img.data[img.offset(lo):img.offset(lo) + hi - lo])
        for a, b in scn.init:
            mu.mem_write(phys(a), b)
        self.sp0 = GSTACK_TOP - 0x100
        for k, w in enumerate(scn.stack):
            mu.mem_write(phys(self.sp0 + 16 + 4 * k), struct.pack(">I", w & M32))
        self.dev_n, self.stub_n = 0, {}
        self.before = self._snapshot()
        mu.hook_add(UC_HOOK_CODE, self._code)
        regs = [0] * 32
        for k, v in enumerate(scn.args[:4]):
            regs[4 + k] = sx(v) & M64
        for n in SAVED:
            regs[n] = sx(0x5A5A0000 + n * 0x111) & M64      # 32-bit patterns in the callee-saved registers
        regs[29] = sx(self.sp0) & M64
        for k, v in scn.regs.items():
            regs[k] = v & M64
        if lifted is None:
            for n in range(1, 32):
                mu.reg_write(GPR[n], regs[n])
            mu.reg_write(GPR[31], sx(SENTINEL) & M64)
            self.pc0 = sx(scn.fn) & M64
        else:
            self._load_lifted(lifted, regs)
            self.pc0 = sx(THUNK) & M64

    def _load_lifted(self, lifted, regs):
        mu, e = self.mu, "<" if self.le else ">"
        lo = min(phys(v) for v, _, _ in lifted.segments) & ~0xFFF
        hi = max(phys(v) + m for v, _, m in lifted.segments)
        mu.mem_map(lo, (hi - lo + 0xFFF) & ~0xFFF)
        for v, data, _ in lifted.segments:
            mu.mem_write(phys(v), data)
        mu.mem_write(phys(REGS_AT), b"".join(struct.pack(e + "Q", v) for v in regs) + bytes(24))
        lui = lambda rt, v: 0x3C000000 | rt << 16 | (v >> 16) & 0xFFFF
        ori = lambda rt, v: 0x34000000 | rt << 21 | rt << 16 | v & 0xFFFF
        entry = lifted.entry(self.scn.fn)
        w = [lui(4, REGS_AT), ori(4, REGS_AT), lui(29, NSTACK_TOP - 64), ori(29, NSTACK_TOP - 64), lui(25, entry), ori(25, entry),
             0x0320F809, 0, lui(8, SENTINEL), ori(8, SENTINEL), 0x01000008, 0]
        mu.mem_write(phys(THUNK), b"".join(struct.pack(e + "I", x) for x in w))

    # -- the machine around the routine

    def _mmio_read(self, uc, off, size, base):
        a = base + off
        v = (self.scn.dev or default_dev)(a, size, self.dev_n)
        self.dev_n += 1
        b = (v & ((1 << (8 * size)) - 1)).to_bytes(size, "big")
        self.events.append(("R", a, b))
        return int.from_bytes(b, "little" if self.le else "big")

    def _mmio_write(self, uc, off, size, value, base):
        self.events.append(("W", base + off, (value & ((1 << (8 * size)) - 1)).to_bytes(size, "little" if self.le else "big")))

    def _code(self, uc, address, size, user):
        a = address & M32
        self.insns += 1
        if self.lifted is None:
            self.pcs.add(a)
        if a == SENTINEL:
            uc.emu_stop()
            return
        st = self.scn.stubs.get(a)
        if st is not None:
            args = tuple(uc.reg_read(GPR[4 + k]) & M32 for k in range(4))
            n = self.stub_n.get(a, 0)
            self.stub_n[a] = n + 1
            ret = st(self, args, n) if callable(st) else (st[min(n, len(st) - 1)] if isinstance(st, (list, tuple)) else st)
            self.events.append(("C", a) + args)
            if isinstance(ret, tuple):
                uc.reg_write(GPR[3], sx(ret[1]) & M64)
                ret = ret[0]
            uc.reg_write(GPR[2], sx(ret) & M64)
            uc.reg_write(mc.UC_MIPS_REG_PC, uc.reg_read(GPR[31]))
            return
        if self.lifted is not None and self.fw[0][0] <= a < self.fw[0][0] + self.fw[0][1]:
            self.sgi_fetch = a      # a lifted build must never run SGI's bytes: a call that no stub answers lands here
            self.events.append(("X", "sgi-fetch", a))
            uc.emu_stop()

    def _snapshot(self):
        """RAM the routine can reach: the firmware image, the buffers and the guest stack. Stores are found by diffing, because a Unicorn memory
        hook makes a branch whose delay slot stores run its target twice (see tools/promdiff/README.md)."""
        return {lo: bytes(self.mu.mem_read(phys(lo), size)) for lo, size in (*self.fw, (BUF, BUF_SIZE), (GSTACK_TOP - GSTACK_SIZE, GSTACK_SIZE))}

    def _stores(self):
        """(address, bytes) of each changed run outside the routine's own frame; the frame and the caller's argument area are counted, not compared."""
        after, ev, frame, home = self._snapshot(), [], 0, 0
        for lo, old in self.before.items():
            new = after[lo]
            if new == old:
                continue
            i = 0
            while i < len(old):
                if old[i] == new[i]:
                    i += 1
                    continue
                j = i
                while j < len(old) and old[j] != new[j]:
                    j += 1
                a = lo + i
                if GSTACK_TOP - GSTACK_SIZE <= a < self.sp0:
                    frame += j - i
                elif self.sp0 <= a < self.sp0 + 16 + 4 * len(self.scn.stack):      # the caller's argument area: the callee may use it as scratch
                    home += j - i
                else:
                    ev.append(("M", a, new[i:j]))
                i = j
        self.frame_stores, self.home_stores = frame, home
        return ev

    def go(self):
        try:
            self.mu.emu_start(self.pc0, sx(SENTINEL) & M64, count=self.scn.budget * (1 if self.lifted is None else 40))
        except Exception as ex:      # a trap or a bad access is part of the result
            self.events.append(("X", type(ex).__name__))
            self.errno = getattr(ex, "errno", None)
        if self.lifted is None and self.insns >= self.scn.budget:
            self.events.append(("X", "budget"))
        self.events = self.events + self._stores()
        return self

    @staticmethod
    def _mask(e):
        if e[0] == "C" and e[1] in ARITY:
            return e[:2] + tuple(v if k < ARITY[e[1]] else None for k, v in enumerate(e[2:]))
        return e

    def result(self):
        mu = self.mu
        if self.lifted is None:
            r = [mu.reg_read(GPR[n]) for n in range(32)]
        else:
            r = list(struct.unpack(("<" if self.le else ">") + "32Q", bytes(mu.mem_read(phys(REGS_AT), 256))))
        s = self.scn
        return {"v0": None if s.noret else (r[2] if s.ret64 else r[2] & M32), "v1": r[3] & M32 if s.ret64 else None,
                "saved": {n: r[n] & M32 for n in SAVED}, "events": [self._mask(e) for e in self.events], "out": [bytes(mu.mem_read(phys(a), n)) for a, n in s.out]}


def run_pair(scn, img, lifted):
    """SGI's run and the lifted build's: (verdict, differences). Frame stores are counted and not compared."""
    stock = Run(scn, img).go()
    ours = Run(scn, img, lifted).go()
    a, b = stock.result(), ours.result()
    diff = [k for k in a if a[k] != b[k]]
    return (not diff), diff, stock, ours, a, b
