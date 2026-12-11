"""Runs the little-endian image (ip24prom-le.elf, named by IP24PROM_LE_ELF) from its reset vector in Unicorn against a stand-in
machine: flash with the layer slot (mkflash.py), RAM, an MC whose CPU control and memory configuration words are plain registers, and
an SCC that is always ready. The stand-in is ours, not the model's: it shows the PROM's code does what its host tests say, not how
the MC or the HPC3 answer.
Run: IP24PROM_LE_ELF=... python3 -m unittest test_le_smoke (from this directory). Skipped without the ELF or Unicorn."""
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

ELF = os.environ.get("IP24PROM_LE_ELF")
LAYER = os.environ.get("IP24PROM_LAYER")
RESET = mkflash.RESET_VECTOR
LAYER_VA = 0xa041_1000
MC_PHYS = 0x1fa0_0000
SCC_PHYS = 0x1fbd_9000
LITTLE = 1 << 18
VALID = 1 << 13
DEVICES = 0x7c


def place(halves):
    """chainload::ip22::place in 4 MiB units: packed from 0 in bank order, a window that would cross the devices moved to 0x80."""
    at, out = 0, []
    for h in halves:
        if h & VALID:
            size = (h >> 8 & 0x1f) + 1
            if at < DEVICES and at + size > DEVICES:
                at = 0x80
            h = h & ~0xff | at
            at += size
        out.append(h)
    return out


def words(halves):
    return halves[0] << 16 | halves[1], halves[2] << 16 | halves[3]


def machine(flash, memcfg=(0x7f20_7f40, 0), sticky=False):
    """A Unicorn MIPS32 little-endian machine with the stand-in devices; returns (uc, bytes the SCC sent, the MC's registers)."""
    mu = unicorn.Uc(unicorn.UC_ARCH_MIPS, unicorn.UC_MODE_MIPS32 | unicorn.UC_MODE_LITTLE_ENDIAN)
    mu.mem_map(0, 0x100_0000)
    mu.mem_map(0x1fc0_0000, 0x10_0000)
    mu.mem_write(0x1fc0_0000, flash)
    regs = {0x00: 0x0000_2000, 0xc0: memcfg[0], 0xc8: memcfg[1]}
    log = []

    def mc_read(uc, off, size, data):
        return regs.get(off, 0)

    def mc_write(uc, off, size, value, data):
        log.append((off, value))
        if not (sticky and off in (0xc0, 0xc8)):
            regs[off] = value

    mu.mmio_map(MC_PHYS, 0x1000, mc_read, None, mc_write, None)
    out = bytearray()

    def scc_read(uc, off, size, data):
        return 4 if off == 0x830 else 0

    def scc_write(uc, off, size, value, data):
        if off == 0x834:
            out.append(value & 0xff)

    mu.mmio_map(SCC_PHYS, 0x1000, scc_read, None, scc_write, None)
    regs["log"] = log
    return mu, out, regs


@unittest.skipUnless(unicorn and ELF, "needs unicorn and IP24PROM_LE_ELF")
class Smoke(unittest.TestCase):
    layer = bytes((i * 7 + 3) & 0xff for i in range(70_000))

    def image(self):
        with open(ELF, "rb") as f:
            return mkflash.image(f.read(), self.layer)

    @staticmethod
    def range(rec, i):
        """(kind, first page, pages) of the record's i-th range, with no registers before it."""
        return (rec[28 + 12 * i], *struct.unpack(">II", rec[32 + 12 * i:40 + 12 * i]))

    def ram_u32(self, mu, phys, n=1):
        return struct.unpack(f"<{n}I", bytes(mu.mem_read(phys, 4 * n)))

    def test_the_banks_move_to_zero_and_the_layer_is_staged_and_entered(self):
        mu, out, regs = machine(self.image())
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_4), 0xa041_0000)
        self.assertEqual((regs[0xc0], regs[0xc8]), words(place([0x7f20, 0x7f40, 0, 0])))
        self.assertEqual(regs[0xc0], 0x7f00_7f20, "bank 0 is at 0 and bank 1 follows its 128 MiB")
        self.assertTrue(regs[0] & LITTLE, "the MC is in its little-endian view before the console is used")
        self.assertEqual(bytes(mu.mem_read(0x41_1000, len(self.layer))), self.layer)
        rec = bytes(mu.mem_read(0x41_0000, 0x100))
        self.assertEqual(rec[:6], b"NTCL\x01\x16")
        self.assertEqual((rec[6], rec[7]), (0, 2))
        entry, stack, at, length, total = struct.unpack(">5I", rec[8:28])
        self.assertEqual((entry, stack, at, length, total), (0xa041_1000, 0xa006_0000, 0x41_1000, len(self.layer), sum(self.layer)))
        self.assertEqual(self.range(rec, 0), (7, 0, 0x8000))
        self.assertEqual(self.range(rec, 1), (7, 0x8000, 0x8000))
        self.assertEqual(sum(rec[:54]) & 0xff, 0)
        self.assertIn(b"handing over", bytes(out))

    def test_a_bank_that_would_cross_the_devices_goes_to_the_second_run(self):
        mu, out, regs = machine(self.image(), memcfg=(0x7f00_7f20, 0x7f40_7f60))
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual((regs[0xc0], regs[0xc8]), words(place([0x7f00, 0x7f20, 0x7f40, 0x7f60])))
        self.assertEqual(place([0x7f00, 0x7f20, 0x7f40, 0x7f60])[3] & 0xff, 0x80)
        rec = bytes(mu.mem_read(0x41_0000, 0x100))
        self.assertEqual(rec[7], 4)
        self.assertEqual(self.range(rec, 3), (7, 0x2000_0000 >> 12, 0x8000))

    def test_an_unconfigured_controller_is_refused_with_nothing_written(self):
        mu, out, regs = machine(self.image(), memcfg=(0, 0))
        mu.emu_start(RESET, 0, count=200_000)
        self.assertIn(b"holds no RAM bank", bytes(out))
        self.assertEqual([w for w in regs["log"] if w[0] in (0xc0, 0xc8)], [])
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16), "nothing was staged")

    def test_a_controller_that_keeps_the_old_bases_is_refused(self):
        mu, out, regs = machine(self.image(), sticky=True)
        mu.emu_start(RESET, 0, count=200_000)
        self.assertIn(b"kept its bank bases", bytes(out))
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16))

    def test_a_flash_with_no_layer_stays_in_the_prom_and_says_so(self):
        flash = bytearray(self.image())
        flash[mkflash.TABLE_FLASH:mkflash.TABLE_FLASH + layerslot.TABLE_BYTES] = b"\xff" * layerslot.TABLE_BYTES
        mu, out, regs = machine(bytes(flash))
        mu.emu_start(RESET, 0, count=2_000_000)
        self.assertIn(b"no ARC layer", bytes(out))
        self.assertEqual(bytes(mu.mem_read(0x41_1000, 16)), bytes(16))

    def test_a_layer_damaged_in_flash_is_not_entered(self):
        flash = bytearray(self.image())
        flash[mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + 100] ^= 1
        mu, out, regs = machine(bytes(flash))
        mu.emu_start(RESET, 0, count=20_000_000)
        self.assertNotEqual(mu.reg_read(mc.UC_MIPS_REG_PC), LAYER_VA)
        self.assertIn(b"does not match its record", bytes(out))

    def test_a_first_entry_clears_the_seed_and_express_pages_and_sets_the_marker(self):
        mu, out, regs = machine(self.image())
        mu.mem_write(0x6_2000, b"\xa5" * 0x1c00)
        mu.mem_write(0x6_4000, b"\xa5" * 20)
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual(self.ram_u32(mu, 0x6_0000, 9), (0x1e11_f00d, 0, 0, 0, 0, 0, 0, 0, 0))
        self.assertEqual(bytes(mu.mem_read(0x6_2000, 0x1c00)), bytes(0x1c00))
        self.assertEqual(self.ram_u32(mu, 0x6_4000, 5), (0,) * 5)

    def test_a_restart_keeps_the_layers_own_pages(self):
        mu, out, regs = machine(self.image())
        mu.mem_write(0x6_0000, struct.pack("<9I", 0x1e11_f00d, 0xa002_0000, 0, 0, 0, 0xa006_0000, 0x2000_0000, 0, 7))
        mu.mem_write(0x6_1000, b"NV-BLOCK")
        mu.mem_write(0x6_2000, b"A=1\n")
        mu.emu_start(RESET, LAYER_VA, count=20_000_000)
        self.assertEqual(self.ram_u32(mu, 0x6_0000, 9)[8], 7, "the SCSI host id the layer recorded stays")
        self.assertEqual(bytes(mu.mem_read(0x6_1000, 8)), b"NV-BLOCK")
        self.assertEqual(bytes(mu.mem_read(0x6_2000, 4)), b"A=1\n")


@unittest.skipUnless(unicorn and ELF and LAYER, "needs unicorn, IP24PROM_LE_ELF and IP24PROM_LAYER (devarc's ip22chain layer-ip22.bin)")
class WithTheLayer(unittest.TestCase):
    def test_the_real_layer_reads_the_proms_record_and_its_ram(self):
        """The layer's own parse of the record the PROM wrote: board, layer length and the RAM from physical 0 of the two banks."""
        with open(ELF, "rb") as f, open(LAYER, "rb") as g:
            layer = g.read()
            flash = mkflash.image(f.read(), layer)
        mu, out, regs = machine(flash)

        def stop(uc, access, address, size, value, data):
            if b"from its banks" in bytes(out):
                uc.emu_stop()

        mu.hook_add(unicorn.UC_HOOK_MEM_WRITE, stop, begin=SCC_PHYS + 0x834, end=SCC_PHYS + 0x834)
        mu.emu_start(RESET, 0, count=60_000_000)
        self.assertIn(f"entered from the PROM: layer {len(layer)} bytes, RAM 256 MiB from its banks".encode(), bytes(out))


if __name__ == "__main__":
    unittest.main()
