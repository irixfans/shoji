"""Run a first-stage loader image under Unicorn with a logging bus.

Used to record what SGI's loader does for given inputs (the expected values
in the Rust unit tests) and to run our own image through the same inputs.
Needs unicorn; sgi-retools' toolchain container has it:

    tools/re-run --workspace DIR python3 SCRIPT.py

The flash maps at physical 0x1fc00000 and low RAM at 0. Loads and stores in
the device windows (CRIME at 0x14000000, MACE and the ISA bus at 0x1f000000)
are logged in order as (kind, width, physical address, value). Loads answer
from `reads`, a script of physical address -> values, the last repeating;
otherwise from what was stored there. mtc0, dmtc0, tlbwi, tlbwr, cache and
sync are logged too, with the source register's value.
"""
import struct

from unicorn import (UC_ARCH_MIPS, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_MODE_BIG_ENDIAN,
                     UC_MODE_MIPS64, Uc, UcError)
import unicorn.mips_const as mc

FLASH_PHYS = 0x1FC00000
FLASH_SIZE = 0x80000
RAM_SIZE = 0x100000
DEVICE_WINDOWS = [(0x14000000, 0x1000), (0x1F000000, 0x400000)]

GPR_NAMES = "zero at v0 v1 a0 a1 a2 a3 t0 t1 t2 t3 t4 t5 t6 t7 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra".split()
GPR = {name: getattr(mc, "UC_MIPS_REG_%d" % i) for i, name in enumerate(GPR_NAMES)}


class Run:
    """One execution. `flash` is the whole 512 KiB part."""

    def __init__(self, flash, reads=None, ram=None):
        assert len(flash) == FLASH_SIZE
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.mem_map(FLASH_PHYS, FLASH_SIZE)
        self.mu.mem_write(FLASH_PHYS, bytes(flash))
        self.mu.mem_map(0, RAM_SIZE)
        for addr, size in DEVICE_WINDOWS:
            self.mu.mem_map(addr, size)
            self.mu.hook_add(UC_HOOK_MEM_READ, self._read, begin=addr, end=addr + size - 1)
            self.mu.hook_add(UC_HOOK_MEM_WRITE, self._write, begin=addr, end=addr + size - 1)
        self.mu.hook_add(UC_HOOK_MEM_WRITE, self._ram_write, begin=0, end=RAM_SIZE - 1)
        self.mu.hook_add(UC_HOOK_CODE, self._code)
        self.reads = {k: list(v) for k, v in (reads or {}).items()}
        self.io = []       # device loads and stores
        self.ops = []      # cp0, cache, tlb and sync instructions, in order
        self.ram = []      # stores to the low RAM window
        self.pcs = []      # every executed address
        self.stop_at = set()
        self.ram_in_ops = False   # also log low-RAM stores in `ops`, to see their order against CP0 writes
        self.max_insns = 5_000_000
        self.error = None
        for a, b in (ram or {}).items():
            self.mu.mem_write(a, bytes(b))

    def _read(self, uc, access, addr, size, value, user):
        script = self.reads.get(addr)
        if script:
            v = script.pop(0) if len(script) > 1 else script[0]
            uc.mem_write(addr, int(v).to_bytes(size, "big"))
        self.io.append(("r", size, addr, int.from_bytes(uc.mem_read(addr, size), "big")))

    def _write(self, uc, access, addr, size, value, user):
        self.io.append(("w", size, addr, value & ((1 << (8 * size)) - 1)))

    def _ram_write(self, uc, access, addr, size, value, user):
        value &= (1 << (8 * size)) - 1
        self.ram.append((size, addr, value))
        if self.ram_in_ops:
            self.ops.append(("store", size, addr, value))

    def _code(self, uc, addr, size, user):
        self.pcs.append(addr)
        if addr in self.stop_at or len(self.pcs) > self.max_insns:
            self.stopped = True
            uc.emu_stop()
            return
        insn = struct.unpack(">I", uc.mem_read(addr & 0x1FFFFFFF, 4))[0]
        op = insn >> 26
        if op == 0x10:  # COP0
            rs, rt, rd, sel = (insn >> 21) & 31, (insn >> 16) & 31, (insn >> 11) & 31, insn & 7
            if rs in (4, 5):  # mtc0, dmtc0
                mask = 0xFFFFFFFF if rs == 4 else (1 << 64) - 1
                self.ops.append(("mtc0" if rs == 4 else "dmtc0", rd, sel,
                                 uc.reg_read(GPR[GPR_NAMES[rt]]) & mask))
            elif insn & 0x3F == 2:
                self.ops.append(("tlbwi",))
            elif insn & 0x3F == 6:
                self.ops.append(("tlbwr",))
        elif op == 0x2F:  # cache
            base, opn, off = (insn >> 21) & 31, (insn >> 16) & 31, insn & 0xFFFF
            off = off - 0x10000 if off & 0x8000 else off
            self.ops.append(("cache", opn, (uc.reg_read(GPR[GPR_NAMES[base]]) + off) & 0xFFFFFFFF))
        elif insn & 0xFC00003F == 0xF:
            self.ops.append(("sync",))

    def run(self, entry, args=(), sp=0xFFFFFFFF80001000, ra=0xFFFFFFFFBFC03F00, regs=None, stop_at=()):
        """Call `entry` (a virtual address) with o32 integer arguments; return v0."""
        mu = self.mu
        for i, a in enumerate(args):
            mu.reg_write(GPR[GPR_NAMES[4 + i]], a & 0xFFFFFFFFFFFFFFFF)
        mu.reg_write(GPR["sp"], sp)
        mu.reg_write(GPR["ra"], ra)
        for k, v in (regs or {}).items():
            mu.reg_write(GPR[k], v)
        self.stop_at = set(stop_at) | {ra}
        self.stopped = False
        try:
            mu.emu_start(entry, 0, count=self.max_insns)
        except UcError as e:
            self.error = None if self.stopped else str(e)
        return mu.reg_read(GPR["v0"])

    def reg(self, name):
        return self.mu.reg_read(GPR[name])
