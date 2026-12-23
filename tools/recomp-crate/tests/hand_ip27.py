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

    def __init__(self, corrupt=None):
        self.uc = uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | (unicorn.UC_MODE_LITTLE_ENDIAN if LE else unicorn.UC_MODE_BIG_ENDIAN))
        uc.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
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


SYM = symbols()

if __name__ == "__main__":
    unittest.main()
