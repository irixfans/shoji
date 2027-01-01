"""Run by hand_ip30.rs on the linked image (ELF): the reset entry against the Octane's reset spec, with a stand-in HEART
and one 512 MiB bank. The model is ours, not the part."""
import os
import subprocess
import unittest

import unicorn
from unicorn import mips_const as mc

ELF = os.environ["ELF"]
HEART, WIDGET, BRIDGE, IOC3, PROBE = 0x0FF00000, 0x18000000, 0x1F000000, 0x1F600000, 0xA0000000
MODE, BANKS, STATUS, ISR, PRID = 0x0, 0x20, 0x80, 0x10030, 0x50000
PROM_RAM, MARK = 0x20F00000, 0x1000
# an address bit neither DIMM decodes: a second chip select and, with row bit 14, the column bit
LACKS = 0x100 | 0x40000000
M64 = 0xFFFFFFFFFFFFFFFF


def symbols():
    out = subprocess.run(["mips-linux-gnu-nm", ELF], check=True, capture_output=True, text=True).stdout
    return {f[2]: int(f[0], 16) for f in (l.split() for l in out.splitlines()) if len(f) == 3}


class Bytes(dict):
    """Big-endian registers or memory; Unicorn may split a doubleword."""

    def get_int(self, at, size):
        return int.from_bytes(bytes(self.get(at + i, 0) for i in range(size)), "big")

    def put_int(self, at, size, value):
        for i, b in enumerate(value.to_bytes(size, "big")):
            self[at + i] = b


class Board:
    def __init__(self, processor=0):
        self.uc = uc = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | unicorn.UC_MODE_BIG_ENDIAN)
        uc.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        self.heart, self.ram, self.io, self.calls, self.bad = Bytes(), Bytes(), [], [], []
        self.waits = 0
        self.processor = processor
        # processors 0 and 1 are present
        self.heart.put_int(STATUS, 8, 0x30)
        self.heart.put_int(PRID, 8, processor)
        self.heart.put_int(MODE, 8, 1 << 17)
        uc.mem_map(0, 0x2000)
        uc.mem_map(PROM_RAM, 0x100000)
        uc.mem_write(PROM_RAM, b"\xa5" * 0x100000)
        uc.mem_map(0x1FC00000, 0x80000)
        uc.mmio_map(HEART, 0x60000, self.heart_read, None, self.heart_write, None)
        uc.mmio_map(WIDGET, 0x1000, lambda uc, off, size, _: 6 << 28 if off == 4 else 0, None, lambda *a: None, None)
        for base, length in ((BRIDGE, 0x30000), (IOC3, 0x90000)):
            uc.mmio_map(base, length, lambda *a: 0, None, self.io_write, base)
        uc.mmio_map(PROBE, 0x80000000, self.probe_read, None, self.probe_write, None)
        with open(ELF, "rb") as f:
            data = f.read()
        u = lambda at, n: int.from_bytes(data[at:at + n], "big")
        for k in range(u(56, 2)):
            head = u(32, 8) + k * u(54, 2)
            if u(head, 4) == 1 and u(head + 32, 8):
                uc.mem_write(u(head + 16, 8) & 0x1FFFFFFF, data[u(head + 8, 8):u(head + 8, 8) + u(head + 32, 8)])
        self.at = symbols()
        for name in ("bring_up_console", "set_up_clock", "main_startup"):
            uc.hook_add(unicorn.UC_HOOK_CODE, lambda uc, pc, size, n: self.calls.append(n), name, self.at[name], self.at[name])
        uc.hook_add(unicorn.UC_HOOK_MEM_INVALID,
                    lambda uc, kind, at, size, value, _: self.bad.append((hex(at), hex(uc.reg_read(mc.UC_MIPS_REG_PC) & M64))) and False)

    def heart_read(self, uc, off, size, _):
        if off & ~7 == ISR:
            self.waits += 1
            # let go on the third look
            return Bytes({ISR + i: b for i, b in enumerate((1 << 46 + self.processor if self.waits > 2 else 0).to_bytes(8, "big"))}).get_int(off, size)
        return self.heart.get_int(off, size)

    def heart_write(self, uc, off, size, value, _):
        self.heart.put_int(off, size, value)

    def io_write(self, uc, off, size, value, base):
        self.io.append((base + off, size, value))

    def cell(self, off):
        """Where the probe window's byte `off` lands in bank 0, the only one fitted."""
        word, pa = self.heart.get_int(BANKS, 4), PROBE + off
        base, length = 0x20000000 + ((word & 0x1FF) << 25), ((word >> 16 & 0x3F) + 1) << 25
        return (pa - base) & ~LACKS if word >> 31 and base <= pa < base + length else None

    def probe_read(self, uc, off, size, _):
        return int.from_bytes(bytes(0 if self.cell(off + i) is None else self.ram.get(self.cell(off + i), 0) for i in range(size)), "big")

    def probe_write(self, uc, off, size, value, _):
        for i, b in enumerate(value.to_bytes(size, "big")):
            if self.cell(off + i) is not None:
                self.ram[self.cell(off + i)] = b

    def run(self):
        # no stack until the reset sets one: a step that spills faults here
        self.uc.reg_write(mc.UC_MIPS_REG_29, 0)
        stop = self.at["main_startup"]
        try:
            self.uc.emu_start(self.at["reset_entry"], stop, count=30_000_000)
        except unicorn.UcError as e:
            raise AssertionError(f"{e}: (address, pc) {self.bad}") from e
        assert self.uc.reg_read(mc.UC_MIPS_REG_PC) & M64 == stop, hex(self.uc.reg_read(mc.UC_MIPS_REG_PC) & M64)
        return self.uc.reg_read(mc.UC_MIPS_REG_29) & M64

    def prom(self, at, size):
        return int.from_bytes(self.uc.mem_read(at, size), "big")


class Reset(unittest.TestCase):
    def test_the_first_processor_brings_memory_up(self):
        b = Board()
        sp = b.run()
        self.assertEqual(b.calls, ["bring_up_console", "set_up_clock"])
        self.assertEqual([b.heart.get_int(BANKS + 4 * n, 4) for n in range(4)], [0x808F0000, 0, 0, 0])
        # processor 1 disabled, the cached PROM and forced writes off, refresh and error checks on
        self.assertEqual(b.heart.get_int(MODE, 8), 1 << 61 | 1 << 11 | 1 << 4)
        self.assertTrue(0x9000000020FF7000 < sp <= 0x9000000020FFF000, hex(sp))
        self.assertEqual(b.prom(0x20F25198, 8), 16 << 25)
        self.assertEqual(b.prom(0x20FB8440, 4), 0x0DEADBED)
        self.assertEqual(b.prom(PROM_RAM, 8), 0)

    def test_a_later_processor_waits_and_touches_no_memory(self):
        b = Board(processor=1)
        sp = b.run()
        self.assertEqual(b.waits > 2, True)
        self.assertEqual((b.calls, b.io), ([], []))
        self.assertEqual(b.heart.get_int(MODE, 8), 1 << 17)
        self.assertTrue(0x9000000020FEF000 < sp <= 0x9000000020FF7000, hex(sp))
        self.assertEqual(b.prom(PROM_RAM, 4), 0xA5A5A5A5)


if __name__ == "__main__":
    unittest.main()
