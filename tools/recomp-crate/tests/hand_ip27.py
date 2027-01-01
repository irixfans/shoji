"""Run by hand_ip27.rs on the linked image (ELF, ORDER): each routine against the IP27 hand-written routines spec."""
import os
import struct
import subprocess
import unittest

import unicorn
from unicorn import mips_const as mc

ELF = os.environ["ELF"]
LE = os.environ["ORDER"] == "mips64el"
E = "<" if LE else ">"

M32, M64 = 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF
BASE = 0xA800000000000000
TABLES, REPORT, STACK = 0xFFFFFFFF80200000, 0xFFFFFFFF80300000, 0xFFFFFFFF80400000
RETURN = 0xFFFFFFFF80500000
CONFIG, ECC, LO, HI = 16, 26, 28, 29
# 4 KB primaries and a 512 KB secondary, the smallest Config can report
ISIZE, DSIZE, SSIZE = 0x1000, 0x1000, 0x80000
LINE = {0: 64, 1: 32, 3: 128}
SIZE = {0: ISIZE, 1: DSIZE, 3: SSIZE}
# our own patterns in SGI's tables: TagHi, TagLo, ECC, unused, data TagHi, data TagLo
ROWS = {
    0x00: [(0x80000005, 0x5A5A0001, 0x11, 0, 0xC0DE0001, 0xC0DE0002), (0x3, 0x12340000, 0x22, 0, 0x7, 0x8)],
    0x30: [(0xF, 0x91110002, 0x1, 0, 0x21, 0x92220003), (0xA, 0x33330004, 0x0, 0, 0x23, 0x44440005),
           (0x5, 0x55550006, 0x1, 0, 0x25, 0x66660007), (0x0, 0x77770008, 0x2, 0, 0x27, 0x8888000A)],
    0x90: [(0xF, 0xA111000B, 0x3, 0, 0x31, 0xA222000C), (0xA, 0xB333000D, 0x4, 0, 0x33, 0xB444000E),
           (0x5, 0x1555000F, 0x5, 0, 0x35, 0x16660010), (0x0, 0x17770011, 0x6, 0, 0x37, 0x18880012)],
}


def sext(v):
    return v | 0xFFFFFFFF00000000 if v & 0x80000000 else v & M32


def symbols():
    out = subprocess.run(["mips-linux-gnu-nm", ELF], check=True, capture_output=True, text=True).stdout
    return {f[2]: int(f[0], 16) for f in (l.split() for l in out.splitlines()) if len(f) == 3}


class Machine:
    """A MIPS64 with the CP0 cache registers and two-way caches emulated, recording every cache operation."""

    CPU = mc.UC_CPU_MIPS64_VR5432

    def __init__(self, corrupt=None):
        self.uc = uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | (unicorn.UC_MODE_LITTLE_ENDIAN if LE else unicorn.UC_MODE_BIG_ENDIAN))
        uc.ctl_set_cpu_model(self.CPU)
        uc.mem_map(0, 0x800000)
        for at, rows in ROWS.items():
            uc.mem_write(0x200000 + at, b"".join(struct.pack(E + "6I", *r) for r in rows))
        self.cp0 = {CONFIG: 0, ECC: 0, LO: 0, HI: 0}
        self.tags, self.data, self.trace = {}, {}, []
        self.corrupt = corrupt
        self.memory = []
        uc.hook_add(unicorn.UC_HOOK_CODE, self.step)
        uc.hook_add(unicorn.UC_HOOK_MEM_READ | unicorn.UC_HOOK_MEM_WRITE,
                    lambda uc, kind, at, size, value, _: self.memory.append((kind == unicorn.UC_MEM_WRITE, at & 0x1FFFFFFF, len(self.trace))))

    def reg(self, r):
        return self.uc.reg_read(mc.UC_MIPS_REG_0 + r) & M64

    def put(self, r, v):
        self.uc.reg_write(mc.UC_MIPS_REG_0 + r, v & M64)

    def load(self, elf):
        with open(elf, "rb") as f:
            data = f.read()
        phoff = struct.unpack_from(E + "Q", data, 32)[0]
        phentsize, phnum = struct.unpack_from(E + "HH", data, 54)
        for k in range(phnum):
            kind, _, off, v, _, size = struct.unpack_from(E + "IIQQQQ", data, phoff + k * phentsize)
            if kind == 1:
                self.uc.mem_write(v & 0x1FFFFFFF, data[off:off + size])

    def step(self, uc, pc, _size, _):
        w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
        if w >> 26 == 0x2F:
            offset = (w & 0xFFFF) - ((w & 0x8000) << 1)
            self.cache(w >> 16 & 31, (self.reg(w >> 21 & 31) + offset) & M64)
        elif w >> 26 == 0x10 and w >> 21 & 31 in (0, 1, 4, 5) and w >> 11 & 31 in self.cp0:
            rt, rd = w >> 16 & 31, w >> 11 & 31
            if w >> 21 & 4:
                self.cp0[rd] = self.reg(rt) & M32
            else:
                self.put(rt, sext(self.cp0[rd]))
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)

    def cache(self, op, address):
        which, kind = op & 3, op >> 2
        way = address & 1
        offset = address & (SIZE[which] // 2 - 1) & ~1
        regs = (self.cp0[LO], self.cp0[HI], self.cp0[ECC])
        if kind == 2:
            self.trace.append((op, address, *regs))
            self.tags[which, way, offset // LINE[which]] = regs
            return
        if kind == 7:
            self.trace.append((op, address, *regs))
            self.data[which, way, offset & ~(7 if which == 3 else 3)] = regs
            return
        self.trace.append((op, address))
        if kind == 1:
            got = self.tags.get((which, way, offset // LINE[which]), (0, 0, 0))[:2] + (self.cp0[ECC],)
        elif kind == 6:
            got = self.data.get((which, way, offset & ~(7 if which == 3 else 3)), (0, 0, 0))
        else:
            return
        if self.corrupt:
            got = self.corrupt(op, address, got)
        self.cp0[LO], self.cp0[HI], self.cp0[ECC] = got

    def run(self, name, *args, start=None):
        for n, v in enumerate(args):
            self.put(4 + n, v)
        self.put(29, STACK)
        self.put(31, RETURN)
        self.uc.emu_start(start or SYM[name], RETURN, count=20_000_000)
        assert self.uc.reg_read(mc.UC_MIPS_REG_PC) & M64 == RETURN, name + " did not return"
        return self.reg(2)


def run(name, *args, corrupt=None):
    m = Machine(corrupt)
    m.load(ELF)
    result = m.run(name, *args)
    return m, result


def ways(op, index, *regs):
    return [(op, index, *regs), (op, index + 1, *regs)]


def clear(tag_op, data_op, line, lines, words, hi=0):
    want = []
    for n in range(lines):
        want += ways(tag_op, BASE + n * line, 0, hi, 0)
    for n in range(words):
        want += ways(data_op, BASE + n * 4, 0, hi, 0)
    return want


class Clearing(unittest.TestCase):
    def check(self, name, want, result=None):
        m, got = run(name)
        self.assertEqual(m.trace, want)
        self.assertEqual(m.memory, [])
        if result is not None:
            self.assertEqual(got, result)

    def test_instruction_cache(self):
        self.check("clear_icache", clear(0x08, 0x1C, 64, ISIZE // 128 + 1, ISIZE // 128 * 16))

    def test_data_cache(self):
        self.check("clear_dcache", clear(0x09, 0x1D, 32, DSIZE // 64 + 1, DSIZE // 64 * 8 + 1, hi=0x20000000))

    def test_secondary_cache(self):
        want = []
        lines = SSIZE // 256 + 1
        for n in range(lines):
            at = BASE + n * 128
            want += ways(0x0B, at, 0, 0, 0)
            for quad in range(0, 128, 16):
                want += ways(0x1F, at + quad, 0, 0, 0)
        self.check("clear_scache", want, BASE + lines * 128)

    def test_invalidate_secondary_cache(self):
        lines = SSIZE // 256 + 1
        want = [(0x03, BASE + n * 128 + way) for n in range(lines) for way in (0, 1)]
        self.check("invalidate_scache", want, BASE + lines * 128)


class Primary(unittest.TestCase):
    CASES = {
        # table, cache, line, sets, words a line
        "test_icache_arrays": (0x30, 0, 64, ISIZE // 128, 16),
        "test_dcache_arrays": (0x90, 1, 32, DSIZE // 64, 8),
    }

    def expected(self, name):
        table, which, line, sets, words = self.CASES[name]
        want = []
        for hi, lo, *_ in ROWS[table]:
            for n in range(sets):
                want += ways(0x08 | which, BASE + n * line, lo, hi)
            for n in range(sets):
                want += ways(0x04 | which, BASE + n * line)
        for _, _, ecc, _, hi, lo in ROWS[table]:
            for n in range(sets):
                for w in range(words):
                    at = BASE + n * line + 4 * w
                    if which == 0:
                        want += ways(0x1C, at, lo, hi, ecc) + ways(0x18, at)
                    else:
                        want += ways(0x1D, at, lo, None, ecc) + ways(0x19, at)
        return want

    def test_writes_every_line_and_reads_it_back(self):
        for name in self.CASES:
            m, got = run(name)
            want = self.expected(name)
            # the data test of the data cache leaves TagHi alone, and tag operations leave ECC alone
            trace = [t if len(t) == 2 else (t[0], t[1], t[2], None if t[0] == 0x1D else t[3], *t[4:]) for t in m.trace]
            trace = [t[:4] if t[0] >> 2 == 2 else t for t in trace]
            self.assertEqual(trace, want, name)
            self.assertEqual(got, 0, name)
            self.assertFalse([a for w, a, _ in m.memory if w or not 0x200000 <= a < 0x2000F0], name)

    def code_for(self, name, op, way, field):
        def corrupt(got_op, address, regs):
            if (got_op, address & 1) != (op, way):
                return regs
            return tuple(v ^ 1 if k == field else v for k, v in enumerate(regs))

        return run(name, corrupt=corrupt)[1]

    def test_names_the_first_mismatch(self):
        for name, ops, codes in (("test_icache_arrays", (0x04, 0x18), (11, 12, 9, 10)), ("test_dcache_arrays", (0x05, 0x19), (3, 4, 1, 2))):
            data = name == "test_icache_arrays"
            for way in (0, 1):
                for field in (0, 1):
                    self.assertEqual(self.code_for(name, ops[0], way, field), codes[way], (name, way, field))
                for field in (0, 1, 2) if data else (0, 2):
                    self.assertEqual(self.code_for(name, ops[1], way, field), codes[2 + way], (name, way, field))


class Secondary(unittest.TestCase):
    LINES = SSIZE // 256
    MASK = 0xFFFFCDFF

    def expected(self):
        want, rows = [], ROWS[0]
        indexes = [BASE + 128 * n for n in range(self.LINES)]
        for hi, lo, *_ in rows:
            for at in indexes:
                want += [(0x0B, at, lo ^ self.MASK, hi ^ 15), (0x0B, at + 1, lo, hi)]
            for at in indexes:
                want += ways(0x07, at)
        lo = hi = 0
        for at in indexes:
            lo &= self.MASK
            want += [(0x0B, at, lo, hi), (0x0B, at + 1, lo + 0x4001, hi + 1)]
            lo, hi = lo + 0x8002, hi + 2
        for at in indexes:
            want += ways(0x07, at)
        for _, _, ecc, _, hi, lo in rows:
            for offset in (8, 0):
                for n in range(SSIZE // 64):
                    for quad in (0, 16):
                        want += ways(0x1F, BASE + offset + 32 * n + quad, lo, hi, ecc)
                for n in range(SSIZE // 64):
                    for quad in (0, 16):
                        want += ways(0x1B, BASE + offset + 32 * n + quad)
        for offset in (8, 0):
            at = [BASE + offset + 16 * n for n in range(SSIZE // 32)]
            for a in at:
                want += ways(0x1F, a, a & M32, (a + 4) & M32, 0)
            for a in at:
                want += ways(0x1B, a)
        return want

    def test_runs_the_four_tests_and_returns_zero(self):
        m, got = run("test_scache_arrays", REPORT)
        trace = [t[:4] if t[0] == 0x0B else t for t in m.trace]
        self.assertEqual(len(trace), len(self.expected()))
        for n, (a, b) in enumerate(zip(trace, self.expected())):
            self.assertEqual(a, b, n)
        self.assertEqual(got, 0)
        # its caller has a stack: saved registers may go there, but nothing while the caches are under test
        inside = [(w, a) for w, a, ops in m.memory if 0 < ops < len(m.trace)]
        self.assertFalse([a for w, a in inside if w or not 0x200000 <= a < 0x200030])

    def flipped(self, nth, op, way, field):
        """Flips bit 0 of one field from the `nth` load with `op` in `way` on."""
        seen = [0]

        def corrupt(got_op, address, regs):
            if (got_op, address & 1) != (op, way):
                return regs
            seen[0] += 1
            if seen[0] <= nth:
                return regs
            return tuple(v ^ 1 if k == field else v for k, v in enumerate(regs))

        m, got = run("test_scache_arrays", REPORT, corrupt=corrupt)
        self.assertEqual({a for w, a, _ in m.memory if w and a < 0x400000 - 0x100}, {(REPORT & 0x1FFFFFFF) + 8 * n for n in range(10)})
        return got, list(struct.unpack(E + "10Q", bytes(m.uc.mem_read(REPORT & 0x1FFFFFFF, 80))))

    def test_reports_a_tag_mismatch(self):
        hi, lo = ROWS[0][0][:2]
        mask = sext(self.MASK)
        got, words = self.flipped(0, 0x07, 0, 0)
        want_lo = sext(lo ^ self.MASK)
        self.assertEqual(got, 18)
        self.assertEqual(words, [15, want_lo, sext(hi ^ 15), mask, REPORT, want_lo ^ 1, sext(hi ^ 15), self.LINES, TABLES, BASE])
        got, words = self.flipped(1, 0x07, 1, 1)
        self.assertEqual(got, 19)
        self.assertEqual(words, [15, sext(lo), sext(hi), mask, REPORT, sext(lo), sext(hi) ^ 1, self.LINES - 1, TABLES, BASE + 128])
        # the second tag test, after two rows of the first
        got, words = self.flipped(2 * self.LINES, 0x07, 0, 0)
        self.assertEqual(got, 18)
        self.assertEqual(words, [15, 0, 0, mask, REPORT, 1, 0, self.LINES, TABLES + 0x30, BASE])

    def test_reports_a_data_mismatch(self):
        _, _, ecc, _, hi, lo = ROWS[0][0]
        got, words = self.flipped(0, 0x1B, 0, 2)
        self.assertEqual(got, 5)
        self.assertEqual(words, [ecc ^ 1, sext(hi), sext(lo), BASE + 8, SSIZE // 32, sext(lo), sext(hi), ecc, TABLES, 8])
        got, words = self.flipped(1, 0x1B, 1, 0)
        self.assertEqual(got, 6)
        # the last comparison of a step comes after its count
        self.assertEqual(words, [ecc, sext(hi), sext(lo ^ 1), BASE + 8, SSIZE // 32 - 2, sext(lo), sext(hi), ecc, TABLES, 8])
        # the address test: 2 loads a step in each way, after two rows of two offsets
        got, words = self.flipped(4 * 2 * (SSIZE // 64), 0x1B, 0, 1)
        self.assertEqual(got, 5)
        self.assertEqual(words, [0, 0xD, 8, BASE + 8, SSIZE // 32, 8, 0xC, 0, M32, 8])


class ClaimLines(unittest.TestCase):
    def tag(self, physical):
        t = physical >> 4 & 0xFFFFFFF00
        return t | bin(t).count("1") & 1 | 0x20000000000000C0

    def expected(self, index, physical, count):
        want = []
        first = min(count // 32, DSIZE // 64)
        for n in range(count // 32):
            way = int(n >= first)
            at = index + 32 * n + way
            t = self.tag(physical + 32 * n)
            want.append((0x09, at, t & M32, t >> 32))
            want += [(0x1D, at + 4 * w, 0, t >> 32, 0) for w in range(8)]
        return want

    def test_tags_and_zeroes_each_line_spilling_into_the_second_way(self):
        for physical, count in ((0x100000, 0x400), (0x1234567000, 0x1800), (0x100000, 0)):
            index = BASE + 0x100000
            m, _ = run("claim_dcache_lines", index, physical, count)
            got = [t[:4] if t[0] == 0x09 else t for t in m.trace]
            self.assertEqual(got, self.expected(index, physical, count), hex(count))
            self.assertEqual(m.memory, [])


class Reset(Machine):
    """A node from reset: the Hub's and the flash's words are memory, and CP0 writes and TLB writes are recorded."""

    HUB, FLASH = 0x01000000, 0x10000000
    CALLS = ("init_i2c_controller", "start_node_timer", "run_prom_main", "test_icache_arrays", "claim_dcache_lines")

    def __init__(self, marker):
        super().__init__()
        # the emulated CPU has no xkphys: translate every address to its low 29 bits
        self.uc.ctl_set_tlb_mode(unicorn.UC_TLB_VIRTUAL)
        self.uc.hook_add(unicorn.UC_HOOK_TLB_FILL, self.translate)
        self.uc.mem_map(0x800000, 0x1000000)
        self.uc.mem_map(self.FLASH, 0x10000)
        self.cp0.update({n: 0 for n in (0, 2, 3, 5, 6, 10, 17)} | {21: 9})
        self.log = []
        # the smallest caches Config can name
        self.uc.mem_write(self.FLASH + 0x64, struct.pack(">I", 0))
        self.uc.mem_write(self.HUB + 0x420, struct.pack(">Q", marker))
        self.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, self.write)
        self.load(ELF)

    def translate(self, _uc, address, _kind, entry, _):
        entry.paddr = address & 0x1FFFF000
        entry.perms = unicorn.UC_PROT_ALL
        return True

    def write(self, uc, _kind, at, size, value, _):
        at &= 0x1FFFFFFF
        if self.HUB <= at < 0x1800000:
            value = int.from_bytes((value & (1 << 8 * size) - 1).to_bytes(size, "little" if LE else "big"), "big")
            self.log.append(("hub", at - self.HUB, value))

    def step(self, uc, pc, size, user):
        w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
        for name in self.CALLS:
            if pc & M32 == SYM[name] & M32:
                self.log.append(("call", name, self.reg(29)))
                if name == "run_prom_main":
                    uc.emu_stop()
        if w == 0x42000002:
            self.log.append(("tlbwi", *(self.cp0[n] for n in (0, 5, 10, 2, 3))))
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)
        elif w >> 26 == 0x10 and w >> 21 & 31 in (1, 5) and w >> 11 & 31 in self.cp0:
            rt, rd = w >> 16 & 31, w >> 11 & 31
            if w >> 21 & 4:
                self.cp0[rd] = self.reg(rt)
            else:
                self.put(rt, self.cp0[rd])
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)
        else:
            super().step(uc, pc, size, user)

    def boot(self):
        self.uc.emu_start(SYM["reset_entry"], 0, count=2_000_000)
        return self.log


LED, LAMPS, RESET_PORT, MARKER = 0x108, 0x220050, 0x600008, 0x52737430
NUMBER = 0x20


class Fault(Machine):
    """A node where an exception has just happened: the CP0 registers the entry reads are set, the Hub is memory."""

    HUB = 0x01000000

    def __init__(self, status, cause, epc, bad_vaddr, error_epc=0):
        super().__init__()
        self.uc.ctl_set_tlb_mode(unicorn.UC_TLB_VIRTUAL)
        self.uc.hook_add(unicorn.UC_HOOK_TLB_FILL, self.translate)
        self.uc.mem_map(0x800000, 0x1800000)
        for at in (0x10000000, 0x18000000, 0x30000000):
            self.uc.mem_map(at, 0x10000)
        self.cp0.update({8: bad_vaddr, 12: status, 13: cause, 14: epc, 30: error_epc})
        self.log = []
        self.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, self.write)
        # the processor-number register reads back the slice, whatever was written
        self.uc.hook_add(unicorn.UC_HOOK_MEM_READ, lambda uc, _k, at, *_: at & 0x1FFFFFFF == self.HUB + NUMBER
                         and uc.mem_write(self.HUB + NUMBER, bytes(8)))
        self.load(ELF)

    translate = Reset.translate

    def step(self, uc, pc, size, user):
        w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
        # dmfc0 keeps all 64 bits
        if w >> 26 == 0x10 and w >> 21 & 31 == 1 and w >> 11 & 31 in self.cp0:
            self.put(w >> 16 & 31, self.cp0[w >> 11 & 31])
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)
        else:
            super().step(uc, pc, size, user)

    def write(self, uc, _kind, at, size, value, _):
        at &= 0x1FFFFFFF
        value = int.from_bytes((value & (1 << 8 * size) - 1).to_bytes(size, "little" if LE else "big"), "big")
        if at >= 0x800000:
            self.log.append((at, value))

    def take(self, entry="exception_entry"):
        self.uc.emu_start(SYM[entry] if isinstance(entry, str) else entry, 0, count=2_000_000)
        return self.log

    def reports(self):
        return [v for at, v in self.log if at == self.HUB + NUMBER]


class ExceptionHandler(unittest.TestCase):
    def test_reports_the_fault_on_the_lamps(self):
        # a breakpoint at a kernel address, BEV set
        m = Fault(0x00400082, 9 << 2, 0xC00000001FC12340, 0x1008)
        log = m.take()
        self.assertEqual(m.reports(), [9 << 2, 0xC00000001FC12340, 0x1008])
        self.assertEqual([e for e in log if e[0] in (Fault.HUB + LED, Fault.HUB + LAMPS)],
                         [(Fault.HUB + LED, 0xC9), (Fault.HUB + LAMPS, 0xC9)])

    def test_an_error_level_exception_reports_errorepc(self):
        m = Fault(0x00400086, 0, 0x1111, 0, error_epc=0xC00000001FC00ABC)
        log = m.take()
        self.assertEqual(m.reports()[1], 0xC00000001FC00ABC)
        self.assertIn((Fault.HUB + LAMPS, 0xFF), log)



# Status.CU1 and FR: the buffer lives in $f1
FPU = 0x24000000
OLD = 0xFFFFFFFF80310000
BUFFER = 0xFFFFFFFF80320000
SAVED = [31, 29, 30, *range(16, 24)]


class Armed(unittest.TestCase):
    def machine(self, name, *args):
        m = Machine()
        m.load(ELF)
        m.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, FPU)
        m.uc.reg_write(mc.UC_MIPS_REG_F1, 0x1111)
        for n in range(16, 24):
            m.put(n, 0x5000 + n)
        m.put(30, 0x5030)
        m.run(name, *args)
        return m

    def doublewords(self, m, at, n):
        return list(struct.unpack(E + f"{n}Q", bytes(m.uc.mem_read(at & 0x1FFFFFFF, 8 * n))))

    def test_setjmp_saves_the_callers_registers_and_returns_zero(self):
        m = self.machine("recomp_setjmp", BUFFER)
        self.assertEqual(m.reg(2), 0)
        self.assertEqual(self.doublewords(m, BUFFER, 11), [RETURN, STACK, 0x5030, *range(0x5010, 0x5018)])

    def test_longjmp_returns_from_setjmp_again(self):
        m = Machine()
        m.load(ELF)
        values = [RETURN, STACK - 0x100, 0x5030, *range(0x5010, 0x5018)]
        m.uc.mem_write(BUFFER & 0x1FFFFFFF, struct.pack(E + "11Q", *values))
        for value, returned in ((7, 7), (0, 1)):
            m.put(4, BUFFER)
            m.put(5, value)
            m.uc.emu_start(SYM["recomp_longjmp"], RETURN, count=100)
            self.assertEqual([m.reg(2), *map(m.reg, SAVED)], [returned, *values])

    def test_setfault_arms_the_buffer_and_keeps_the_old_one(self):
        m = self.machine("recomp_arm_fault_return", BUFFER, OLD)
        self.assertEqual((m.reg(2), m.uc.reg_read(mc.UC_MIPS_REG_F1)), (0, BUFFER))
        self.assertEqual(self.doublewords(m, OLD, 1), [0x1111])
        self.assertEqual(self.doublewords(m, BUFFER, 1), [RETURN])

    def test_setfault_of_nothing_only_disarms(self):
        m = self.machine("recomp_arm_fault_return", 0, 0)
        self.assertEqual((m.reg(2), m.uc.reg_read(mc.UC_MIPS_REG_F1)), (0, 0))

    def test_restorefault_puts_a_buffer_back(self):
        m = self.machine("drop_fault_return", OLD)
        self.assertEqual(m.uc.reg_read(mc.UC_MIPS_REG_F1), OLD)

    def fault(self, cause):
        m = Fault(0x00400082, cause, 0xC00000001FC12340, 0x1008)
        m.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, FPU)
        m.uc.reg_write(mc.UC_MIPS_REG_F1, BUFFER)
        values = [RETURN, STACK, 0x5030, *range(0x5010, 0x5018)]
        m.uc.mem_write(BUFFER & 0x1FFFFFFF, struct.pack(E + "11Q", *values))
        return m, values

    def test_a_fault_returns_from_the_armed_buffer(self):
        m, values = self.fault(7 << 2)
        # regs[32], hi, lo, epc, status, cause, bad_vaddr, resume; a data bus error
        frame = [0] * 39
        frame[36] = 7 << 2
        m.uc.mem_write(OLD & 0x1FFFFFFF, struct.pack(E + "39Q", *frame))
        m.run("recomp_exception", OLD)
        frame = self.doublewords(m, OLD, 39)
        self.assertEqual([frame[2], *(frame[r] for r in SAVED), frame[34]], [1, *values, RETURN])
        self.assertEqual(m.reports(), [])

    def test_a_breakpoint_is_still_reported(self):
        m, _ = self.fault(9 << 2)
        m.take()
        self.assertEqual(m.reports()[0], 9 << 2)


class SaveContext(unittest.TestCase):
    def test_stores_each_register_at_its_number_and_changes_none(self):
        m = Machine()
        m.load(ELF)
        values = [0, *(0x1111_2222_0000_0000 + n for n in range(1, 32))]
        values[4], values[31] = BUFFER, RETURN
        for n in range(1, 32):
            m.put(n, values[n])
        m.uc.mem_write(BUFFER & 0x1FFFFFFF, b"\xee" * 264)
        m.uc.emu_start(SYM["recomp_save_gpr_context"], RETURN, count=100)
        self.assertEqual(m.uc.reg_read(mc.UC_MIPS_REG_PC) & M64, RETURN)
        self.assertEqual([m.reg(n) for n in range(32)], values)
        got = struct.unpack(E + "33Q", bytes(m.uc.mem_read(BUFFER & 0x1FFFFFFF, 264)))
        # no slot for register 0 or for the buffer's own address, and nothing past register 31
        untouched = 0xEEEEEEEEEEEEEEEE
        self.assertEqual(list(got), [untouched if n in (0, 4, 32) else values[n] for n in range(33)])


PROM_WINDOW = 0xC00000001FC00000


class Remap(Machine):
    """The TLB instructions on a table of (EntryHi, EntryLo0, EntryLo1), noting where the ones that matter were fetched."""

    def __init__(self, entries=()):
        super().__init__()
        # the emulated CPU has no xkphys: translate every address to its low 29 bits
        self.uc.ctl_set_tlb_mode(unicorn.UC_TLB_VIRTUAL)
        self.uc.hook_add(unicorn.UC_HOOK_TLB_FILL, Reset.translate.__get__(self))
        self.cp0.update({0: 0, 2: 0, 3: 0, 5: 0, 10: 0, 21: 7})
        self.entries, self.written, self.fetched = dict(entries), [], []
        self.load(ELF)

    def step(self, uc, pc, size, user):
        w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
        rt, rd, rs = w >> 16 & 31, w >> 11 & 31, w >> 21 & 31
        if w == 0x42000002:
            self.written.append(tuple(self.cp0[n] for n in (0, 5, 21, 10, 2, 3)))
            self.fetched.append(pc & M64)
        elif w == 0x42000001:
            self.cp0[10], self.cp0[2], self.cp0[3] = self.entries[self.cp0[0]]
            self.fetched.append(pc & M64)
        elif w >> 26 == 0x10 and rs in (0, 1, 4, 5) and rd in self.cp0:
            if rs >= 4:
                self.cp0[rd] = self.reg(rt)
                if rd == 10:
                    self.fetched.append(pc & M64)
            else:
                # mfc0 keeps 32 bits, dmfc0 all
                self.put(rt, self.cp0[rd] if rs else sext(self.cp0[rd]))
        else:
            return super().step(uc, pc, size, user)
        uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)

    def assert_uncached(self, test, count):
        """From the alias, which no entry translates; run() has checked the return to the caller."""
        test.assertEqual(len(self.fetched), count)
        for pc in self.fetched:
            test.assertTrue(0xFFFFFFFFA0000000 <= pc < 0xFFFFFFFFC0000000, hex(pc))


class ByNumber(Machine):
    """CP0 and FP registers that each hold their own number, above bit 32 too."""

    def __init__(self):
        super().__init__()
        self.cp0 = {n: 0xA5 << 32 | n for n in range(32)}
        self.fpr = {n: 0x5A << 32 | n for n in range(32)}
        self.load(ELF)

    def step(self, uc, pc, size, user):
        w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
        # the 64-bit moves only: a 32-bit one would lose the upper half
        op, rt, rd = w >> 21, w >> 16 & 31, w >> 11 & 31
        regs = {0x201: self.cp0, 0x205: self.cp0, 0x221: self.fpr, 0x225: self.fpr}.get(op)
        if regs is None:
            return
        if op & 4:
            regs[rd] = self.reg(rt)
        else:
            self.put(rt, regs[rd])
        uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)


class RegistersByNumber:
    def read(self, name, high):
        for n in range(32):
            self.assertEqual(ByNumber().run(name, n), high << 32 | n, n)

    def write(self, name, file):
        for n in range(33):
            m = ByNumber()
            want = dict(getattr(m, file))
            if n < 32:
                want[n] = 0xC3 << 32 | 7
            m.run(name, n, 0xC3 << 32 | 7)
            self.assertEqual(getattr(m, file), want, n)

    def test_reads_the_register_its_argument_numbers(self):
        self.read(self.COP0[0], 0xA5)
        self.read("read_fpr_by_index", 0x5A)

    def test_writes_only_the_register_its_argument_numbers(self):
        self.write(self.COP0[1], "cp0")
        self.write("set_fp_reg_by_index", "fpr")


class Ip27RegistersByNumber(RegistersByNumber, unittest.TestCase):
    COP0 = "read_cop0_by_number", "write_cop0_by_number"


class LaunchLoop:
    """The loop a processor waits in: node 3's memory is at 0x700000 here, its records at 0x10000 with a stride of 0x100.

    NODE_SHIFT is where the node number goes in an address, NODE_AT the Hub register that holds it, LAMP the slice's."""

    NODE, SLICE = 3, 1
    MAGIC, FN, ARGUMENT, SP, GP = 0xADDBEAD2ADDBEAD3, 0xFFFFFFFF80500000, 0x77, 0xFFFFFFFF80480000, 0x1234
    PENDING = Fault.HUB + 0x98

    @property
    def RECORD(self):
        return 0x710000 + 0x100 * self.SLICE

    class Waiting(Fault):
        """Unlike Fault's, its processor has a slice, and node memory is apart from the image."""

        def translate(self, _uc, address, _kind, entry, _):
            if address >> 56 != 0x96:
                return super().translate(_uc, address, _kind, entry, _)
            entry.paddr = 0x700000 + (address & 0xFF000)
            entry.perms = unicorn.UC_PROT_ALL
            return address >> 20 == (0x96 << 56 | LaunchLoop.NODE << self.node_shift) >> 20

        def step(self, uc, pc, size, user):
            w = struct.unpack(E + "I", bytes(uc.mem_read(pc & 0x1FFFFFFF, 4)))[0]
            if w == 0x42000002:
                self.tlb.append(tuple(self.cp0[n] for n in (0, 5, 10, 2, 3)))
            elif w >> 21 == 0x205:
                # dmtc0 keeps all 64 bits
                self.cp0[w >> 11 & 31] = self.reg(w >> 16 & 31)
            else:
                return super().step(uc, pc, size, user)
            uc.reg_write(mc.UC_MIPS_REG_PC, pc + 4)

    def machine(self):
        m = self.Waiting(0, 0, 0, 0)
        m.cp0.update({n: 9 for n in (0, 2, 3, 4, 5, 6, 10, 11, 18, 19, 20, 21)})
        m.uc.hook_add(unicorn.UC_HOOK_MEM_READ, self.registers)
        m.uc.mem_write(0x702008, struct.pack(E + "Q", 0x10000))
        m.uc.mem_write(0x702028, struct.pack(E + "Q", 0x100))
        m.uc.mem_write(self.RECORD, b"\xee" * 88)
        for n in (29, 28):
            m.put(n, 0xBAD0000000000000)
        m.polls, m.tlb, m.pending, m.node_shift = 0, [], 3, self.NODE_SHIFT
        m.fill = lambda: None
        self.m = m
        return m

    def registers(self, uc, _kind, at, _size, _value, _):
        at &= 0x1FFFFFFF
        if at == Fault.HUB + 0x20:
            uc.mem_write(at, struct.pack(">Q", self.SLICE))
        elif at == self.NODE_AT[0]:
            uc.mem_write(at, struct.pack(">Q", self.NODE_AT[1]))
        elif at == self.PENDING:
            self.m.polls += 1
            if self.m.polls == self.m.pending:
                self.m.fill()
                uc.mem_write(at, struct.pack(">Q", 1 << 10 + self.SLICE))

    def record(self, m, **change):
        words = dict(magic=self.MAGIC, launched=1, fn=self.FN, check=self.FN ^ 0xFFFFFFFFFFFFFFFF, argument=self.ARGUMENT,
                     sp=self.SP, gp=self.GP)
        words.update(change)
        m.uc.mem_write(self.RECORD, struct.pack(E + "7Q", *words.values()))

    def words(self, m, n=11):
        return list(struct.unpack(E + f"{n}Q", bytes(m.uc.mem_read(self.RECORD, 8 * n))))

    def go(self, m, name="recomp_slave_loop", count=3_000_000):
        m.uc.emu_start(SYM[name], self.FN, count=count)
        return m.uc.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFFFFFFFFFF == self.FN

    def assert_stackless(self, m):
        # its own record is all it writes in RAM
        self.assertEqual({a for w, a, _ in m.memory if w and a < 0x800000} - set(range(self.RECORD, self.RECORD + 80)), set())

    def lamps(self, m):
        return [v for at, v in m.log if at == self.LAMP]

    def test_offers_a_record_then_calls_what_it_names_on_its_stack(self):
        m = self.machine()
        offered = []
        m.fill = lambda: (offered.append(self.words(m)), self.record(m))
        self.assertTrue(self.go(m))
        self.assertEqual(offered, [[self.MAGIC, *[0] * 9, 0xEEEEEEEEEEEEEEEE]])
        self.assertEqual([m.reg(n) for n in (4, 28, 29)], [self.ARGUMENT, self.GP, self.SP])
        self.assertEqual(self.words(m, 4)[3], 0)
        self.assertEqual(self.lamps(m), [0x45, 0x46, 0x47])
        self.assertEqual([v for at, v in m.log if at == Fault.HUB + 0x90], [10 + self.SLICE])
        self.assert_stackless(m)

    def test_finds_its_record_again_when_the_routine_returns(self):
        m = self.machine()
        m.fill = lambda: self.record(m)
        self.assertTrue(self.go(m))
        m.pending = 0
        m.uc.mem_write(0x702008, struct.pack(E + "Q", 0x12000))
        m.uc.mem_write(self.PENDING, bytes(8))
        m.uc.emu_start(m.reg(31), 0, count=2000)
        self.assertEqual(struct.unpack(E + "2Q", bytes(m.uc.mem_read(self.RECORD + 0x2000, 16))), (self.MAGIC, 0))
        self.assertEqual(self.lamps(m)[3:], [0x45])

    def test_takes_no_record_that_is_not_whole(self):
        for change in ({"magic": 1}, {"launched": 0}, {"check": 5}):
            m = self.machine()

            def fill():
                m.pending = 0
                self.record(m, **change)
                m.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, lambda uc, _k, at, *_: uc.mem_write(self.PENDING, bytes(8))
                              if at & 0x1FFFFFFF == Fault.HUB + 0x90 else None)

            m.fill = fill
            self.assertFalse(self.go(m, count=3000), change)
            self.assertEqual(self.lamps(m), [0x45, 0x46, 0x45], change)
            self.assertEqual(self.words(m, 2), [self.MAGIC, 0], change)

    def test_takes_a_filled_record_whose_interrupt_never_came(self):
        m = self.machine()
        m.pending = 0
        m.uc.hook_add(unicorn.UC_HOOK_MEM_READ, lambda *_: m.polls == 25_000 and self.record(m))
        self.assertTrue(self.go(m))
        self.assertEqual(m.polls, 40_000)
        # the lamps blink while it waits
        self.assertEqual(self.lamps(m), [0x45, 0, 0x46, 0x47])

    def test_the_slot_clears_the_processor_and_maps_the_flash_first(self):
        m = self.machine()
        m.fill = lambda: self.record(m)
        for n in range(8):
            m.uc.reg_write(mc.UC_MIPS_REG_F0 + n, 0x1111)
        self.assertTrue(self.go(m, "slave_entry"))
        self.assertEqual(m.cp0[12], 0x24400080)
        self.assertEqual([m.cp0[n] for n in (4, 6, 11, 13, 18, 19, 20, 21, 26)], [0] * 9)
        self.assertEqual([m.uc.reg_read(mc.UC_MIPS_REG_F0 + n) for n in range(8)], [0] * 8)
        self.assertEqual(sorted(e[0] for e in m.tlb[:-1]), list(range(64)))
        self.assertTrue(all(e[3:] == (0, 0) for e in m.tlb[:-1]))
        self.assertEqual(m.tlb[-1], (62, 0x1FE000, 0xC00000001FC00001, 0x7F0012, 0x7F4012))
        self.assert_stackless(m)


class Launch(LaunchLoop, unittest.TestCase):
    NODE_SHIFT, NODE_AT, LAMP = 32, (Fault.HUB + 0x600000, 0xFFFF_03FF), Fault.HUB + LAMPS + 8


class LaunchFirst(Launch):
    """The node's first processor."""

    SLICE, LAMP = 0, Fault.HUB + LAMPS


class LaunchWide(Launch):
    """On a board with the wide lamps."""

    LAMP = Fault.HUB + 0x2200A0

    def machine(self):
        m = super().machine()
        m.uc.mem_write(0x10000090, struct.pack(E + "I", 1))
        return m


class LaunchFirstWide(LaunchWide):
    SLICE, LAMP = 0, Fault.HUB + 0x220080


class TlbRoutines:
    """The routines that use the TLB from the uncached alias; SHIFT is where a node number goes in a physical address."""

    def check(self, name, want, *args, page_mask=0x1234, frame_mask=7):
        m = Remap()
        m.cp0[5] = 0x1234
        m.run(name, *args)
        index, asid, lo0, lo1 = want
        # the 2 MB pair the code is in, which in a real image is the PROM's window
        window = SYM["write_window_entry"] & ~0x1FFFFF
        self.assertEqual(m.written, [(index, page_mask, frame_mask, window | asid, lo0, lo1)])
        m.assert_uncached(self, 2)

    def test_maps_the_flash(self):
        self.check("map_window_flash", (62, 1, 0x7F0012, 0x7F4012), page_mask=0x1FE000, frame_mask=0)

    def test_maps_the_ram_copy(self):
        self.check("map_window_ram_uncached", (61, 2, 0x68016, 0x6C016))
        self.check("map_window_ram_cached", (60, 3, 0x6802E, 0x6C02E))

    def test_maps_a_nodes_copy(self):
        for node in (0, 5, 0x1FF):
            lo = [((node << self.SHIFT | base) >> 12) << 6 | 0x2E for base in (0x1A00000, 0x1B00000)]
            self.check("map_window_node_ram", (59, 4, *lo), node)

    def read(self, name, *args):
        current = PROM_WINDOW | 1
        m = Remap({9: (PROM_WINDOW | 3, 0x8000682E, 0x6C02E)})
        m.cp0[10] = current
        got = m.run(name, 9, *args)
        self.assertEqual(m.cp0[10], current)
        return m, got

    def test_reads_an_entrys_entry_hi(self):
        m, got = self.read("read_entry_hi")
        self.assertEqual(got, PROM_WINDOW | 3)
        m.assert_uncached(self, 2)

    def test_reads_either_entry_lo(self):
        for which, want in ((0, sext(0x8000682E)), (1, 0x6C02E), (2, 0x6C02E)):
            m, got = self.read("read_entry_lo", which)
            self.assertEqual(got, want, which)
            m.assert_uncached(self, 2)


class Ip27Tlb(TlbRoutines, unittest.TestCase):
    SHIFT = 32


class ResetEntry(unittest.TestCase):
    def test_disarms_the_fault_buffer(self):
        m = Reset(MARKER)
        m.uc.reg_write(mc.UC_MIPS_REG_CP0_STATUS, FPU)
        m.uc.reg_write(mc.UC_MIPS_REG_F1, 0x1111)
        m.boot()
        self.assertEqual(m.uc.reg_read(mc.UC_MIPS_REG_F1), 0)

    def test_first_start_marks_and_resets_the_node(self):
        log = Reset(0).boot()
        writes = [e[1:] for e in log if e[0] == "hub"]
        self.assertIn((0x420, MARKER), writes)
        self.assertEqual(writes[-3:], [(RESET_PORT, 0x81), (LED, 0xA6), (LAMPS, 0xA6)])
        self.assertNotIn("run_prom_main", [e[1] for e in log if e[0] == "call"])

    def test_maps_the_flash_and_reaches_main_on_a_stack_in_the_cache(self):
        m = Reset(MARKER)
        log = m.boot()
        tlb = [e[1:] for e in log if e[0] == "tlbwi"]
        self.assertEqual(len(tlb), 65)
        self.assertEqual(tlb[-1], (62, 0x1FE000, 0xC00000001FC00001, 0x7F0012, 0x7F4012))
        self.assertEqual(m.cp0[21], 0)
        self.assertTrue(all(e[3] == 0 and e[4] == 0 for e in tlb[:-1]))
        calls = [e[1] for e in log if e[0] == "call"]
        self.assertEqual(calls, ["claim_dcache_lines", "init_i2c_controller", "start_node_timer", "test_icache_arrays",
                                 "claim_dcache_lines", "run_prom_main"])
        main = next(e for e in log if e[:2] == ("call", "run_prom_main"))
        self.assertEqual(main[2] >> 16, 0xA800000000100000 >> 16)
        leds = [e[2] for e in log if e[0] == "hub" and e[1] == LED]
        self.assertEqual(leds, [0x5D, 3, 0x35, 0x36, 0x2B])
        # nothing touches memory but the node's registers until the stack is claimed
        claimed = next(n for n, t in enumerate(m.trace) if t[0] == 0x09)
        early = [a for w, a, ops in m.memory if ops <= claimed and a < 0x800000 and w]
        self.assertEqual(early, [])


SYM = symbols()

if __name__ == "__main__":
    unittest.main()
