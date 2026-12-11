"""Runs the little-endian image (ip30prom-le.elf, named by IP30PROM_LE_ELF) from its reset vector in Unicorn against a stand-in
machine: flash with the layer slot (mkflash.py), RAM, HEART's bank words and processor ID, a Bridge whose UART is always ready.
The stand-in is ours, not the model's: it shows the PROM's code does what its host tests say, not how HEART or the Bridge answer.
Run: IP30PROM_LE_ELF=... python3 -m unittest test_le_smoke (from this directory). Skipped without the ELF or Unicorn."""
import os
import struct
import unittest

import mkflash
import layerslot

try:
    import unicorn
    from unicorn import mips_const as mc
except ImportError:  # pragma: no cover
    unicorn = None

ELF = os.environ.get("IP30PROM_LE_ELF")
RESET = mkflash.RESET_VECTOR
UART_THR = 0x1f00_0000 + 0x60_0000 + 0x2_0178 + 3
UART_LSR = 0x1f00_0000 + 0x60_0000 + 0x2_0178 + 6
LAYER_VA = 0xffff_ffff_a041_1000
HEART = 0x0ff0_0000


def machine(flash, banks=(0x8147_0000, 0, 0, 0), cpu=0):
    """A Unicorn MIPS64 little-endian machine with the stand-in devices; returns (uc, bytes the UART sent)."""
    mu = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS64 | unicorn.UC_MODE_LITTLE_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(0, 0x100_0000)
    mu.mem_map(HEART, 0x10_0000)
    for i, b in enumerate(banks):
        mu.mem_write(HEART + 0x20 + 4 * i, struct.pack(">I", b))
    mu.mem_write(HEART + 0x50000, struct.pack(">Q", cpu))
    mu.mem_map(0x1f00_0000, 0x80_0000)
    mu.mem_write(UART_LSR & ~0xfff, b"\x20" * 0x1000)
    mu.mem_map(0x1fc0_0000, 0x10_0000)
    mu.mem_write(0x1fc0_0000, flash)
    out = bytearray()
    mu.hook_add(unicorn.UC_HOOK_MEM_WRITE, lambda uc, access, address, size, value, data: out.append(value & 0xff), begin=UART_THR, end=UART_THR)
    return mu, out


@unittest.skipUnless(unicorn and ELF, "needs unicorn and IP30PROM_LE_ELF")
class Smoke(unittest.TestCase):
    layer = bytes((i * 7 + 3) & 0xff for i in range(70_000))

    def image(self):
        with open(ELF, "rb") as f:
            return mkflash.image(f.read(), self.layer)

    def test_the_boot_processor_stages_the_layer_and_enters_it(self):
        mu, out = machine(self.image())
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_4), 0xffff_ffff_a041_0000)
        self.assertEqual(bytes(mu.mem_read(0x41_1000, len(self.layer))), self.layer)
        rec = bytes(mu.mem_read(0x41_0000, 0x100))
        self.assertEqual(rec[:6], b"NTCL\x01\x1e")
        regs, ranges = rec[6], rec[7]
        self.assertEqual((regs, ranges), (0, 1))
        entry, stack, at, length, total = struct.unpack(">5I", rec[8:28])
        self.assertEqual((entry, stack, at, length, total), (0xa041_1000, 0xa006_0000, 0x41_1000, len(self.layer), sum(self.layer)))
        kind, first, pages = rec[28], *struct.unpack(">II", rec[32:40])
        self.assertEqual((kind, first, pages), (7, 0, 0x1_0000), "the wrapped 256 MiB bank starts at page 0")
        self.assertEqual(sum(rec[:42]) & 0xff, 0)
        self.assertIn(b"handing over", bytes(out))
        # the reset path wrapped the bank descriptor: base 0x1f0 added
        self.assertEqual(struct.unpack(">I", bytes(mu.mem_read(HEART + 0x20, 4)))[0], 0x8147_01f0)

    def test_a_flash_with_no_layer_stays_in_the_prom_and_says_so(self):
        flash = bytearray(self.image())
        flash[mkflash.TABLE_FLASH:mkflash.TABLE_FLASH + layerslot.TABLE_BYTES] = b"\xff" * layerslot.TABLE_BYTES
        mu, out = machine(bytes(flash))
        mu.emu_start(RESET, 0, count=2_000_000)
        self.assertIn(b"no ARC layer", bytes(out))
        self.assertLess(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xffff_ffff, 0xbfc0_2000)
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16), "nothing was staged")

    def test_a_layer_damaged_in_flash_is_not_entered(self):
        flash = bytearray(self.image())
        flash[mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + 100] ^= 1
        mu, out = machine(bytes(flash))
        mu.emu_start(RESET, 0, count=20_000_000)
        self.assertNotEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertIn(b"does not match its record", bytes(out))

    def test_no_ram_where_the_descriptors_point_refuses_before_staging(self):
        mu, out = machine(self.image(), banks=(0, 0, 0, 0))
        mu.emu_start(RESET, 0, count=2_000_000)
        self.assertIn(b"no RAM under the staging area", bytes(out))
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16))

    def test_the_second_processor_parks_and_touches_nothing(self):
        mu, out = machine(self.image(), cpu=1)
        mu.emu_start(RESET, 0, count=5_000)
        self.assertEqual(bytes(out), b"")
        self.assertEqual(struct.unpack(">I", bytes(mu.mem_read(HEART + 0x20, 4)))[0], 0x8147_0000)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_24), 1)


if __name__ == "__main__":
    unittest.main()
