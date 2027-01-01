"""Run by hand_ip27.rs on the linked IP35 image (ELF, ORDER): the reset entry and the exception handler against their spec."""
import itertools
import struct
import unittest

import unicorn
from unicorn import mips_const as mc

from hand_ip27 import BASE, E, ELF, Fault, M32, Machine, Reset, TlbRoutines, symbols, ways

HUB, LED, MODE = Fault.HUB, 0x108, 0x18000064
LAMPS = 0x100000C0


class Reset35(Reset):
    CALLS = ("start_node_timer", "claim_dcache_lines")

    def __init__(self, mode=0):
        super().__init__(0)
        self.interrupts = []
        self.uc.mem_map(0x18000000, 0x10000)
        self.uc.mem_write(MODE, struct.pack(">I", mode))
        self.uc.mem_write(0x1800008C, struct.pack(">I", 0x5))
        self.uc.mem_write(0x1800009C, struct.pack(">I", 0x7))
        self.uc.mem_write(HUB + 0x608010, struct.pack(">Q", 0xFFFF_FFFF_FFFF_FFF8))

    def write(self, uc, kind, at, size, value, _):
        if LAMPS & ~0xFFF <= at & 0x1FFFFFFF < (LAMPS & ~0xFFF) + 0x1000:
            value = int.from_bytes((value & (1 << 8 * size) - 1).to_bytes(size, "little" if E == "<" else "big"), "big")
            self.log.append(("lamps", value))
        super().write(uc, kind, at, size, value, _)


    def boot(self):
        """Runs to the main routine, or for as long as the entry stops."""
        # Unicorn can report a reserved instruction at the until address; the PC check below still has to hold
        self.uc.hook_add(unicorn.UC_HOOK_INTR, lambda _uc, number, _: self.interrupts.append(number))
        self.uc.emu_start(SYM["reset_entry"], SYM["run_prom_main"], count=600_000)
        assert not self.interrupts or self.at_main(), self.interrupts
        return self.log

    def at_main(self):
        return self.uc.reg_read(mc.UC_MIPS_REG_PC) == SYM["run_prom_main"]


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


class GetCop0(unittest.TestCase):
    def test_reads_the_register_its_argument_numbers(self):
        for n in range(32):
            self.assertEqual(ByNumber().run("get_cop0", n), 0xA5 << 32 | n, n)


class SetCop0(unittest.TestCase):
    def test_writes_only_the_register_its_argument_numbers(self):
        for n in range(33):
            m = ByNumber()
            want = dict(m.cp0)
            if n < 32:
                want[n] = 0xC3 << 32 | 7
            m.run("set_cop0", n, 0xC3 << 32 | 7)
            self.assertEqual(m.cp0, want, n)


class FpRegisterByNumber(unittest.TestCase):
    def test_reads_the_register_its_argument_numbers(self):
        for n in range(32):
            self.assertEqual(ByNumber().run("read_fpr_by_index", n), 0x5A << 32 | n, n)

    def test_writes_only_the_register_its_argument_numbers(self):
        for n in range(33):
            m = ByNumber()
            want = dict(m.fpr)
            if n < 32:
                want[n] = 0xC3 << 32 | 7
            m.run("set_fp_reg_by_index", n, 0xC3 << 32 | 7)
            self.assertEqual(m.fpr, want, n)


class CopyWindowLoop(unittest.TestCase):
    def test_returns_its_state_word_and_touches_nothing(self):
        m = ByNumber()
        before = dict(m.fpr)
        # SGI's address of the end of the code it would pin
        self.assertEqual(m.run("prom_copy_window_loop", 0xC00000001FC059C4), before[6])
        self.assertEqual((m.fpr, m.memory, m.trace), (before, [], []))


class Ip35Tlb(TlbRoutines, unittest.TestCase):
    SHIFT = 33


class ResetEntry(unittest.TestCase):
    def test_maps_the_flash_and_reaches_main_on_a_stack_in_the_cache(self):
        m = Reset35()
        log = m.boot()
        tlb = [e[1:] for e in log if e[0] == "tlbwi"]
        self.assertEqual(len(tlb), 65)
        self.assertEqual(tlb[-1], (62, 0x1FE000, 0xC00000001FC00001, 0x7F0012, 0x7F4012))
        self.assertEqual(m.cp0[21], 0)
        # the hook runs twice for an instruction whose page Unicorn had to translate first
        calls = [c for c, _ in itertools.groupby(e[1] for e in log if e[0] == "call")]
        self.assertEqual(calls, ["claim_dcache_lines", "start_node_timer", "claim_dcache_lines"])
        self.assertTrue(m.at_main())
        self.assertEqual(m.reg(29) >> 16, 0xA80000000010)
        self.assertEqual([e[1] for e in log if e[0] == "lamps"], [0x5F, 0x5D, 0x03, 0x35, 0x36, 0x2B])
        writes = {e[1]: e[2] for e in log if e[0] == "hub"}
        self.assertEqual(writes[0x608010], 0xFFFF_F000_0FFF_FFFF)
        self.assertEqual(writes[0x7A0008], 0x0000_FFFF_0C02_0705)

    def test_stops_when_config_does_not_take_the_mode_word(self):
        # Config reads 0 after the entry writes the flash's word unless the write is emulated
        m = Reset35(0x1234)
        m.uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, pc, *_: m.cp0.__setitem__(16, 0))
        log = m.boot()
        self.assertFalse(m.at_main())
        self.assertEqual([e[1] for e in log if e[0] == "lamps"][-1], 0xB4)


class Launch(unittest.TestCase):
    """The loop a processor waits in: node 3's memory is at 0x700000 here, its records at 0x10000 with a stride of 0x100."""

    NODE, SLICE, RECORD = 3, 1, 0x710100
    MAGIC, FN, ARGUMENT, SP, GP = 0xADDBEAD2ADDBEAD3, 0xFFFFFFFF80500000, 0x77, 0xFFFFFFFF80480000, 0x1234
    PENDING = HUB + 0x98

    class Waiting(Fault):
        """Unlike Fault's, its processor is slice 1, and node memory is apart from the image."""

        def translate(self, _uc, address, _kind, entry, _):
            if address >> 56 != 0x96:
                return super().translate(_uc, address, _kind, entry, _)
            entry.paddr = 0x700000 + (address & 0xFF000)
            entry.perms = unicorn.UC_PROT_ALL
            return address >> 33 & 0x7F == Launch.NODE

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
        m.polls, m.tlb, m.pending = 0, [], 3
        m.fill = lambda: None
        self.m = m
        return m

    def registers(self, uc, _kind, at, _size, _value, _):
        at &= 0x1FFFFFFF
        if at == HUB + 0x20:
            uc.mem_write(at, struct.pack(">Q", self.SLICE))
        elif at == HUB + 0x160:
            uc.mem_write(at, struct.pack(">Q", 0xFF80 << 32 | self.NODE << 32))
        elif at == self.PENDING:
            self.m.polls += 1
            if self.m.polls == self.m.pending:
                self.m.fill()
                uc.mem_write(at, struct.pack(">Q", 1 << 11))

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
        return [v for at, v in m.log if at == LAMPS + 8 * self.SLICE]

    def test_offers_a_record_then_calls_what_it_names_on_its_stack(self):
        m = self.machine()
        offered = []
        m.fill = lambda: (offered.append(self.words(m)), self.record(m))
        self.assertTrue(self.go(m))
        self.assertEqual(offered, [[self.MAGIC, *[0] * 9, 0xEEEEEEEEEEEEEEEE]])
        self.assertEqual([m.reg(n) for n in (4, 28, 29)], [self.ARGUMENT, self.GP, self.SP])
        self.assertEqual(self.words(m, 4)[3], 0)
        self.assertEqual(self.lamps(m), [0x45, 0x46, 0x47])
        self.assertEqual([v for at, v in m.log if at == HUB + 0x90], [11])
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
                              if at & 0x1FFFFFFF == HUB + 0x90 else None)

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


class MarkDeadbeef(unittest.TestCase):
    CPU_NUMBER, COUNT, TICKS = 0x01000020, 0x01030100, 3_750_000

    def run_it(self):
        m = Fault(0, 0, 0, 0)
        # what the first pass leaves alone
        m.cp0.update({26: 9, 28: 8, 29: 7})
        m.log, self.now, reads = [], 100, []

        def tick(uc, _kind, at, size, _value, _):
            if at & 0x1FFFFFFF == self.COUNT:
                uc.mem_write(self.COUNT, struct.pack(">Q", self.now))
                reads.append(self.now)
                self.now += 1_000_000

        m.uc.hook_add(unicorn.UC_HOOK_MEM_READ, tick)
        m.run("cache_init_mark_deadbeef")
        return m, reads

    def test_tries_one_line_clears_the_first_513_marks_and_waits(self):
        m, reads = self.run_it()

        def one_line(before, after):
            return [(0x0B, BASE, *before), (0x1F, BASE, *after), (0x1F, BASE + 8, *after), (0x07, BASE), (0x1B, BASE), (0x1B, BASE + 8)]

        ones = (M32, M32, M32)
        # the index loads leave the line's own tag and data in the registers, zero in this model
        want = one_line((0, 7, 9), (0, 0, 0)) + one_line(ones, ones)
        for at in range(BASE, BASE + 513 * 128, 128):
            want += ways(0x0B, at, 0, 0, 0)
            for quad in range(0, 128, 16):
                want += ways(0x1F, at + quad, 0, 0, 0)
        # the data loads after a tag load give back what was just stored there
        got = [t for t in m.trace]
        self.assertEqual(len(got), len(want))
        for n, (a, b) in enumerate(zip(got[12:], want[12:])):
            self.assertEqual(a, b, n)
        self.assertEqual([t[:2] for t in got[:12]], [t[:2] for t in want[:12]])
        self.assertEqual([got[0], got[6]], [want[0], want[6]])
        self.assertEqual(m.log, [(self.CPU_NUMBER, 0xDEADBEEFCAFECAFE)])
        self.assertEqual(reads, [100 + 1_000_000 * n for n in range(5)])
        # no stack: the only memory it touches is the two registers
        self.assertEqual({a for _, a, _ in m.memory}, {self.CPU_NUMBER, self.COUNT})


class StoreScacheTags(unittest.TestCase):
    AT = BASE + 0x3000

    def run_it(self, name, *args):
        m = Fault(0, 0, 0, 0)
        m.cp0.update({26: 9, 28: 8, 29: 7})
        m.log = []
        m.run(name, *args)
        self.assertEqual((m.log, m.memory), ([], []))
        return m.trace

    def test_stores_the_two_tag_words_in_the_way_asked_for(self):
        for way, at in ((0, self.AT), (1, self.AT + 1), (5, self.AT + 1)):
            got = self.run_it("store_scache_tag_way", self.AT, 0x11_89ABCDEF, 0x22_76543210, way)
            self.assertEqual(got, [(0x0B, at, 0x89ABCDEF, 0x76543210, 9)], way)

    def test_splits_a_36_bit_tag_and_adds_the_index_base(self):
        got = self.run_it("store_scache_tag_36", 0x3001, 0xF5_89ABCDEF)
        self.assertEqual(got, [(0x0B, self.AT + 1, 0x89ABCDEF, 0x5, 9)])


class ExceptionHandler(unittest.TestCase):
    def test_reports_the_fault_on_the_lamps(self):
        m = Fault(0x00400082, 3 << 2, 0xC00000001FC12340, 0xBAD)
        log = m.take()
        self.assertEqual(m.reports(), [3 << 2, 0xC00000001FC12340, 0xBAD])
        self.assertIn((HUB + LED, 0xC3), log)
        self.assertIn((LAMPS, 0xC3), log)


SYM = symbols()

if __name__ == "__main__":
    unittest.main()
