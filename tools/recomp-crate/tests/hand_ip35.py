"""Run by hand_ip27.rs on the linked IP35 image (ELF, ORDER): the reset entry and the exception handler against their spec."""
import itertools
import struct
import unittest

import unicorn
from unicorn import mips_const as mc

from hand_ip27 import E, Fault, Reset, TlbRoutines, symbols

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


class Ip35Tlb(TlbRoutines, unittest.TestCase):
    SHIFT = 33


class ResetEntry(unittest.TestCase):
    def test_maps_the_flash_and_reaches_main_on_a_stack_in_the_cache(self):
        m = Reset35()
        log = m.boot()
        tlb = [e[1:] for e in log if e[0] == "tlbwi"]
        self.assertEqual(len(tlb), 65)
        self.assertEqual(tlb[-1], (62, 0x1FE000, 0xC00000001FC00001, 0x7F0012, 0x7F4012))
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
